//! A static tessellation with an analytic moving section. Values come straight
//! from the equations, never from the chords of a polygonal approximation.
use super::*;
use noema_render::Sampling;

mod planner;
mod redistribute;
pub(super) const DRIFT: &str =
    "section departs from the sampled surface. Increase grid or narrow the parameter range";
#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Auto,
}
#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(untagged)]
enum Camera {
    Poses([Vec3; 2]),
    Mode(Mode),
}

type Vec3 = [f64; 3];

#[derive(Deserialize, Serialize, Clone, Copy, Default)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    #[default]
    U,
    V,
}

#[derive(Deserialize, Serialize, Clone, Copy, Default)]
#[serde(rename_all = "lowercase")]
pub enum Reading {
    X,
    Y,
    #[default]
    Z,
    Rho,
    Value,
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    xyz: [String; 3],
    u: [f64; 2],
    v: [f64; 2],
    grid: Option<usize>,
    #[serde(default)]
    wireframe: bool,
    #[serde(default)]
    scan: Axis,
    sweep: Option<[f64; 2]>,
    probe: Option<f64>,
    camera: Option<Camera>,
    #[serde(default)]
    reading: Reading,
    pub equation: Option<String>,
    scalar: Option<String>,
    pub symbol: Option<String>,
    pub(in crate::project) travel: Option<f64>,
}

pub(super) struct Projection {
    depth: std::sync::Arc<Vec<noema_ir::Draw>>,
    scale: f64,
}
pub struct Stage {
    n: usize,
    columns: Vec<f64>,
    limit: f64,
    points: Vec<Vec3>,
    tints: Vec<f64>,
    travel: f64,
    center: Vec3,
    radius: f64,
    camera: [Vec3; 2],
    decision: Option<planner::Decision>,
    sweep: [f64; 2],
    equations: Equations,
    other: [f64; 2],
    domain: [f64; 2],
    probe: f64,
    scan: Axis,
    reading: Reading,
    wireframe: bool,
    scale: f64,
}

fn mix(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn coord([a, b]: [f64; 2], t: f64) -> f64 {
    if t == 1. {
        b
    } else {
        a + (b - a) * t
    }
}

fn fraction([a, b]: [f64; 2], x: f64) -> f64 {
    (x - a) / (b - a)
}

// The backdrop is independent of the mesh, palette and camera. Measurement
// and camera planning need no pixels. Renderers share the same immutable image.
fn backdrop() -> R<&'static Image> {
    static IMAGE: std::sync::OnceLock<R<Image>> = std::sync::OnceLock::new();
    IMAGE
        .get_or_init(|| {
            let mut colors = Vec::with_capacity(400 * 225);
            for i in 0..400 * 225 {
                let x = (i % 400) as f64 * 4. - 1020.;
                let y = (i / 400) as f64 * 4. - 420.;
                let glow = libm::exp(-((x / 610.).powi(2) + ((y + 85.) / 480.).powi(2)));
                let floor = libm::exp(-((x / 530.).powi(2) + ((y - 315.) / 84.).powi(2)));
                let shadow = libm::exp(-((x / 345.).powi(2) + ((y - 309.) / 27.).powi(2)));
                let t = (glow + floor * 0.35) * (1. - shadow * 0.95);
                colors.push([
                    (6. + 15. * t) as u8,
                    (12. + 31. * t) as u8,
                    (27. + 46. * t) as u8,
                    255,
                ]);
            }
            Image::rgba([400, 225], colors)
        })
        .as_ref()
        .map_err(Clone::clone)
}

struct Equations {
    functions: Vec<noema_math::Expr>,
    scan: Axis,
}
impl Equations {
    fn evaluator(&self) -> impl FnMut(f64, f64) -> R<(Vec3, f64)> + '_ {
        let mut vars = BTreeMap::from([
            ("u".to_string(), 0.),
            ("v".to_string(), 0.),
            ("pi".to_string(), PI),
        ]);
        move |s, t| {
            let (u, v) = match self.scan {
                Axis::U => (s, t),
                Axis::V => (t, s),
            };
            *vars.get_mut("u").unwrap() = u;
            *vars.get_mut("v").unwrap() = v;
            let mut point = [0.; 4];
            for (k, f) in self.functions.iter().enumerate() {
                let a = f
                    .eval(&vars)
                    .map_err(|e| format!("expression {k} at ({u},{v}): {e}"))?;
                if !a.is_finite() || a.abs() > 1e12 {
                    return Err("parametric coordinate out of range".into());
                }
                point[k] = a;
            }
            let [x, y, z, value] = point;
            Ok(([x, y, z], value))
        }
    }
}

impl Stage {
    pub fn new(p: &Patch) -> R<Self> {
        Self::build(p, vec![])
    }
    fn build(p: &Patch, columns: Vec<f64>) -> R<Self> {
        let n = p.grid.unwrap_or(97);
        let (domain, other) = match p.scan {
            Axis::U => (p.u, p.v),
            Axis::V => (p.v, p.u),
        };
        let sweep = p.sweep.unwrap_or(domain);
        let probe = fraction(other, p.probe.unwrap_or_else(|| coord(other, 0.5)));
        let camera = match p.camera {
            Some(Camera::Poses(poses)) => poses,
            _ => [[-34., 25., 0.88], [28., 38., 1.]],
        };
        if !(9..=257).contains(&n)
            || [p.u, p.v]
                .iter()
                .any(|[a, b]| a == b || !(b - a).is_finite() || a.abs().max(b.abs()) > 1e9)
            || !(0. ..=1.).contains(&probe)
            || sweep
                .iter()
                .any(|&x| !(0. ..=1.).contains(&fraction(domain, x)))
            || camera
                .iter()
                .any(|[az, el, z]| az.abs() > 1440. || el.abs() > 90. || !(0.4..=1.).contains(z))
        {
            return Err("parametric needs grid 9..257, finite nonempty domains, in-range sweep/probe and [azimuth°,elevation°,zoom 0.4..1] camera endpoints".into());
        }
        let travel = p.travel.unwrap_or(1.);
        if !(0.1..=1.).contains(&travel)
            || (matches!(p.reading, Reading::Value) && p.scalar.is_none())
        {
            return Err("use travel in [0.1,1] and provide scalar for reading=value".into());
        }
        let equations = p
            .xyz
            .iter()
            .chain(p.scalar.iter())
            .map(|s| super::super::sketch::expression(s).map_err(|e| e.message))
            .collect::<R<Vec<_>>>()?;
        let equations = Equations {
            functions: equations,
            scan: p.scan,
        };
        let mut eval = equations.evaluator();
        let mut points = Vec::with_capacity(n * n);
        let mut tints = vec![];
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for row in 0..n {
            for col in 0..n {
                let s = coord(
                    domain,
                    columns
                        .get(col)
                        .copied()
                        .unwrap_or_else(|| col as f64 / (n - 1) as f64),
                );
                let t = coord(other, row as f64 / (n - 1) as f64);
                let (point, value) = eval(s, t)?;
                if p.scalar.is_some() {
                    tints.push(value);
                }
                for (k, &a) in point.iter().enumerate() {
                    lo[k] = lo[k].min(a);
                    hi[k] = hi[k].max(a);
                }
                points.push(point);
            }
        }
        let center = mix(lo, hi, 0.5);
        let radius = points
            .iter()
            .map(|v| {
                libm::sqrt(
                    (v[0] - center[0]).powi(2)
                        + (v[1] - center[1]).powi(2)
                        + (v[2] - center[2]).powi(2),
                )
            })
            .fold(0., f64::max);
        if radius <= 1e-12 {
            return Err("parametric patch has zero extent".into());
        }
        let range = tints.iter().fold(f64::MIN_POSITIVE, |m, v| m.max(v.abs()));
        for v in &mut tints {
            *v /= range;
        }
        drop(eval);
        let mut stage = Self {
            columns,
            limit: radius * 0.015,
            other,
            equations,
            n,
            points,
            tints,
            travel,
            center,
            radius,
            camera,
            decision: None,
            sweep,
            domain,
            probe,
            scan: p.scan,
            reading: p.reading,
            wireframe: p.wireframe,
            scale: 1.,
        };
        if matches!(p.camera, Some(Camera::Mode(Mode::Auto))) {
            let decision = planner::choose(&stage);
            stage.camera = decision.poses;
            stage.decision = Some(decision);
        }
        // A common framing across the shot avoids zoom pumping. Clamp to the
        // exact extents again on every frame for fast or extreme camera paths.
        let steps = if stage.camera[0] == stage.camera[1] {
            0
        } else {
            32
        };
        stage.scale = (0..=steps)
            .map(|i| {
                let project = stage.camera(i as f64 / 32.);
                Self::fit(
                    stage
                        .points
                        .iter()
                        .step_by((n * n / 3500).max(1))
                        .map(|&p| project(p)),
                )
            })
            .fold(470., f64::min)
            * 0.985;
        Ok(stage)
    }
    pub(super) fn verify_sample(&self, q: f64) -> R<()> {
        self.section(&self.measure(q)?, |_| {})
    }
    pub fn scratch(&self) -> usize {
        self.n * self.n * 256
    }
    fn camera(&self, q: f64) -> impl Fn(Vec3) -> Vec3 + '_ {
        self.projector(self.camera, q)
    }
    pub fn camera_plan(&self) -> Option<serde_json::Value> {
        self.decision.as_ref().map(|d|{
            let mut info=serde_json::json!(d);
            if let Some((q,[x,y],why))=d.worst_occlusion{
                info["occlusion"]=serde_json::json!({"q":q,"point":[1020.+x*self.scale,422.+y*self.scale],"target":why});
                info.as_object_mut().unwrap().remove("worst_occlusion");
            }
            info
        })
    }
    fn projector(&self, poses: [Vec3; 2], q: f64) -> impl Fn(Vec3) -> Vec3 + '_ {
        let [a, e, z] = mix(poses[0], poses[1], q * q * q * (10. + q * (6. * q - 15.)));
        let (sa, ca) = libm::sincos(a.to_radians());
        let (se, ce) = libm::sincos(e.to_radians());
        move |p| {
            let [x, y, h]: Vec3 = std::array::from_fn(|i| (p[i] - self.center[i]) / self.radius);
            let horizontal = ca * x - sa * y;
            let away = sa * x + ca * y;
            let depth = ce * away - se * h;
            let perspective = 4.8 / (4.8 + depth);
            [
                z * horizontal * perspective,
                -z * (se * away + ce * h) * perspective,
                depth * perspective,
            ]
        }
    }
    fn fit(points: impl Iterator<Item = Vec3>) -> f64 {
        points.fold(470., |s, [x, y, _]| {
            s.min(476. / x.abs()).min(330. / y.abs())
        })
    }
    fn column(&self, s: f64) -> (usize, f64) {
        let s = s.clamp(0., 1.);
        if self.columns.is_empty() {
            let f = s * (self.n - 1) as f64;
            let x = (f as usize).min(self.n - 2);
            return (x, f - x as f64);
        }
        let x = self
            .columns
            .partition_point(|&a| a <= s)
            .saturating_sub(1)
            .min(self.n - 2);
        (
            x,
            (s - self.columns[x]) / (self.columns[x + 1] - self.columns[x]),
        )
    }
    fn sample(&self, s: f64, t: f64) -> Vec3 {
        self.sample_column(self.column(s), t)
    }
    fn sample_column(&self, (x, dx): (usize, f64), t: f64) -> Vec3 {
        let f = t.clamp(0., 1.) * (self.n - 1) as f64;
        let y = (f as usize).min(self.n - 2);
        let dy = f - y as f64;
        let i = y * self.n + x;
        let (corner, u, v) = if dx + dy <= 1. {
            (i, dx, dy)
        } else {
            (i + self.n + 1, 1. - dy, 1. - dx)
        };
        std::array::from_fn(|j| {
            let base = self.points[corner][j];
            base + u * (self.points[i + 1][j] - base) + v * (self.points[i + self.n][j] - base)
        })
    }
    fn key(&self) -> &'static str {
        match self.scan {
            Axis::U => "u",
            Axis::V => "v",
        }
    }
    pub(super) fn readouts(&self) -> [&'static str; 2] {
        let reading = match self.reading {
            Reading::X => "x",
            Reading::Y => "y",
            Reading::Z => "z",
            Reading::Rho => "rho",
            Reading::Value => "value",
        };
        [self.key(), reading]
    }
    pub fn measure(&self, q: f64) -> R<BTreeMap<String, f64>> {
        let at = coord(self.sweep, (q / self.travel).min(1.));
        self.measure_at(at)
    }
    fn measure_at(&self, at: f64) -> R<BTreeMap<String, f64>> {
        let ([x, y, z], value) = self.equations.evaluator()(at, coord(self.other, self.probe))?;
        let mut values = BTreeMap::from([
            (self.key().into(), at),
            ("x".into(), x),
            ("y".into(), y),
            ("z".into(), z),
            ("rho".into(), x.hypot(y)),
        ]);
        if !self.tints.is_empty() {
            values.insert("value".into(), value);
        }
        Ok(values)
    }
    fn projection(&self, model: &Native, project: impl Fn(Vec3) -> Vec3) -> R<Projection> {
        let mut projected: Vec<_> = self.points.iter().map(|&p| project(p)).collect();
        let scale = self.scale.min(Self::fit(projected.iter().copied()));
        let place = |[x, y, z]: Vec3| [1020. + x * scale, 422. + y * scale, z * scale];
        for p in &mut projected {
            *p = place(*p);
        }
        let n = self.n;
        let mut shape = Shape::lit_grid([n, n], projected, vec![])?;
        if let Shape::Grid {
            normals,
            vertex_colors,
            ..
        } = &mut shape
        {
            for (i, (p, normal)) in self.points.iter().zip(normals).enumerate() {
                if normal[2] > 0. {
                    *normal = normal.map(|x| -x);
                }
                let rim = (1. - normal[2].abs()).powi(3);
                let base = if let Some(&v) = self.tints.get(i) {
                    let hue = if v < 0. {
                        [65., 105., 250.]
                    } else {
                        [252., 117., 68.]
                    };
                    mix([175., 226., 231.], hue, libm::sqrt(v.abs()))
                } else {
                    let height = ((p[2] - self.center[2]) / self.radius + 0.55).clamp(0., 1.);
                    mix(
                        [52., 75., 180.],
                        std::array::from_fn(|i| f64::from(model.accent[i])),
                        height,
                    )
                };
                vertex_colors
                    .push(mix(base, [183., 241., 255.], rim * 0.85).map(|x| x.round() as u8));
            }
        }
        // Parameter lines never change the surface tessellation.
        let mut depth = Vec::with_capacity(if self.wireframe { 21 } else { 1 });
        if self.wireframe {
            let Shape::Grid { vertices, .. } = &shape else {
                unreachable!()
            };
            let mut stroke = |points| {
                depth.push(super::draw(
                    Shape::SurfaceCurve {
                        points,
                        width: 1.05,
                        depth_bias: 0.85,
                    },
                    [200, 235, 250, 94],
                ))
            };
            for k in 0..=12 {
                let j = (n - 1) * k / 12;
                stroke(vertices[j * n..(j + 1) * n].to_vec());
                if k % 2 == 0 {
                    stroke(vertices.chunks_exact(n).map(|row| row[j]).collect());
                }
            }
        }
        depth.insert(0, super::draw(shape, INK));
        Ok(Projection {
            depth: depth.into(),
            scale,
        })
    }
    // Use exactly the same analytic section and mesh tolerance in both paths.
    fn section(&self, values: &BTreeMap<String, f64>, mut emit: impl FnMut(Vec3)) -> R<()> {
        let n = self.n;
        let mut eval = self.equations.evaluator();
        let at = values[self.key()];
        let s = fraction(self.domain, values[self.key()]).clamp(0., 1.);
        let column = self.column(s);
        let mut marker_pending = true;
        let value = [values["x"], values["y"], values["z"]];
        let mut append = |t, p: Vec3| {
            let chord = self.sample_column(column, t);
            if (0..3).any(|k| (chord[k] - p[k]).abs() > self.limit) {
                return Err(DRIFT.to_string());
            }
            emit(p);
            Ok(())
        };
        for k in 0..n {
            let t = k as f64 / (n - 1) as f64;
            if marker_pending && self.probe <= t {
                append(self.probe, value)?;
                marker_pending = false;
                if self.probe == t {
                    continue;
                }
            }
            append(t, eval(at, coord(self.other, t))?.0)?;
        }
        Ok(())
    }

    /// Probe one real export frame near the middle of a mesh cell per
    /// quarter of the sweep. No new image, mesh, projection or depth pass.
    pub(super) fn check_sweep(
        &self,
        clock: noema_ir::FrameClock,
        seconds: f64,
        shown: &[usize],
    ) -> Result<(), (usize, String)> {
        if self.sweep[0] == self.sweep[1] {
            return Ok(());
        }
        let end = clock.first_at_or_after(seconds * self.travel);
        let mut checked = Vec::with_capacity(4);
        let mut extra = None;
        let mut peak = 0.;
        for part in 0..4 {
            let lo = end * part / 4;
            let hi = end * (part + 1) / 4;
            if hi <= lo {
                continue;
            }
            let mut candidate = None;
            let mut best = -1.;
            for i in 0..8 {
                let frame = lo + ((2 * i + 1) * (hi - lo)) / 16;
                if shown.contains(&frame) {
                    continue;
                }
                let q = clock.time(frame).unwrap() / seconds;
                let at = coord(self.sweep, (q / self.travel).min(1.));
                let (col, cell) = self.column(fraction(self.domain, at));
                let risk = (cell - cell.round()).abs();
                // Keep all four original probes. Add at most one analytic
                // section in the most curved sampled cell near the marker.
                if self.n >= 3 && risk > 0. {
                    let x = col.clamp(1, self.n - 2);
                    let y = (self.probe.clamp(0., 1.) * (self.n - 1) as f64).round() as usize;
                    let center = y * self.n + x;
                    let bend = (0..3)
                        .map(|k| {
                            (self.points[center - 1][k] - 2. * self.points[center][k]
                                + self.points[center + 1][k])
                                .abs()
                        })
                        .sum::<f64>()
                        * risk;
                    if bend > peak {
                        peak = bend;
                        extra = Some((frame, q));
                    }
                }
                if risk > best {
                    best = risk;
                    candidate = Some((frame, q));
                }
            }
            if let Some((frame, q)) = candidate {
                checked.push(frame);
                self.measure(q)
                    .and_then(|values| self.section(&values, |_| {}))
                    .map_err(|reason| (frame, reason))?;
            }
        }
        if let Some((frame, q)) = extra.filter(|(f, _)| !checked.contains(f)) {
            self.measure(q)
                .and_then(|v| self.section(&v, |_| {}))
                .map_err(|e| (frame, e))?;
        }
        Ok(())
    }

    pub fn render<const AUDIT: bool>(
        &self,
        model: &Native,
        q: f64,
        w: u32,
        h: u32,
        buf: &mut [u8],
        values: &BTreeMap<String, f64>,
    ) -> R<()> {
        let mut f = FrameScene {
            draws: vec![],
            viewport: [1600., 900.],
            background: [6, 12, 27, 255],
            camera: [0.; 3],
        };
        let project = self.camera(q);
        // Share only the immutable surface geometry. Section, marker, depth
        // testing and antialiasing still run together on the final canvas.
        let moving;
        let fixed = self.camera[0] == self.camera[1];
        let projection = if fixed {
            model
                .projection
                .get_or_init(|| self.projection(model, &project).map(Box::new))
                .as_deref()
                .map_err(Clone::clone)?
        } else {
            moving = self.projection(model, &project)?;
            &moving
        };
        let scale = projection.scale;
        let place = |[x, y, z]: Vec3| [1020. + x * scale, 422. + y * scale, z * scale];
        let mut stroke = |points, width, depth_bias, color| {
            add(
                &mut f,
                Shape::SurfaceCurve {
                    points,
                    width,
                    depth_bias,
                },
                color,
            )
        };
        let mut section = Vec::with_capacity(self.n + 1);
        let marker = place(project([values["x"], values["y"], values["z"]]));
        self.section(values, |p| section.push(place(project(p))))?;
        stroke(section.clone(), 10., 1.8, [255, 181, 72, 76]);
        stroke(section, 3.8, 2.4, GOLD);
        let mut tip = marker;
        tip[0] += 0.01;
        stroke(vec![marker, tip], 18., 3.2, [255, 197, 81, 160]);
        stroke(vec![marker, tip], 10., 4.0, [255, 252, 235, 255]);
        self.titles(model, &mut f, q, values);
        if AUDIT {
            model.audit_draws(&f, q)?;
        }
        model.cpu().render_layers(
            &f,
            &[
                Layer::image(0, [0., 0., 1600., 900.], backdrop()?, Sampling::Bilinear),
                if fixed {
                    Layer::fixed_depth(0, &projection.depth)
                } else {
                    Layer::depth(0, &projection.depth)
                },
            ],
            w,
            h,
            buf,
        )
    }

    fn titles(&self, model: &Native, f: &mut FrameScene, q: f64, values: &BTreeMap<String, f64>) {
        let asset = |f: &mut FrameScene, key: &str, x: f64, y: f64, color: Color| {
            if let Some(a) = model.assets.get(key) {
                let scale = text_scale(key, a.width, true);
                add(
                    f,
                    Shape::Asset {
                        key: key.into(),
                        origin: [x, y - a.height * scale / 2.],
                        scale,
                    },
                    color,
                );
            }
        };
        line(f, [82., 215.], [141., 215.], GOLD, 4.);
        asset(f, "label", 158., 215., GOLD);
        asset(f, "title", 80., 288., INK);
        asset(f, "equation", 82., 392., model.text_accent);
        for (i, key) in self.readouts().iter().enumerate() {
            let v = values[*key];
            let c = if i == 0 { GOLD } else { INK };
            let y = 516. + i as f64 * 56.;
            let text = if v.abs() >= 1e4 {
                format!("{v:+.3e}")
            } else {
                format!("{:+.4}", if v.abs() < 0.00005 { 0. } else { v })
            };
            asset(f, key, 83., y, c);
            for (j, ch) in text.chars().enumerate() {
                asset(f, &ch.to_string(), 165. + j as f64 * 20., y, c);
            }
        }
        line(f, [82., 774.], [1518., 774.], [52, 71, 98, 255], 1.);
        line(f, [82., 774.], [82. + 1436. * q, 774.], model.accent, 2.);
        asset(f, "caption", 82., 830., INK);
    }
}

// Cache only immutable tessellation, sampling and camera data. Text, evidence
// and colors stay local to each shot. Never keep a lock across construction.
pub(super) fn cached(
    p: &Patch,
    base: Option<&Stage>,
    replay: Option<&serde_json::Value>,
) -> R<std::sync::Arc<Stage>> {
    use std::sync::{Arc, Mutex, OnceLock};
    type Recent = std::collections::VecDeque<(blake3::Hash, Arc<Stage>)>;
    static CACHE: OnceLock<Mutex<Recent>> = OnceLock::new();
    let mut geometry = p.clone();
    geometry.equation = None;
    geometry.symbol = None;
    let key = blake3::hash(
        &serde_json::to_vec(&(geometry, base.is_some(), replay)).map_err(|e| e.to_string())?,
    );
    let cache = CACHE.get_or_init(Default::default);
    if let Ok(entries) = cache.lock() {
        if let Some((_, s)) = entries.iter().find(|(k, _)| *k == key) {
            return Ok(s.clone());
        }
    }
    let stage = Arc::new(match (base, replay) {
        (Some(stage), None) => stage.redistribute(p)?,
        (None, Some(plan)) => Stage::replay(p, plan)?,
        (None, None) => Stage::new(p)?,
        _ => return Err("multiple mesh plans".into()),
    });
    if let Ok(mut entries) = cache.lock() {
        if let Some((_, s)) = entries.iter().find(|(k, _)| *k == key) {
            return Ok(s.clone());
        }
        entries.push_front((key, stage.clone()));
        entries.truncate(2);
    }
    Ok(stage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn patch() -> Patch {
        serde_json::from_value(json!({
            "xyz":["(2+0.7*cos(v))*cos(u)", "(2+0.7*cos(v))*sin(u)", "0.7*sin(v)"],
            "u":[0,TAU], "v":[0,TAU], "probe":0, "grid":65
        }))
        .unwrap()
    }

    #[test]
    fn wireframe_only_adds_strokes() {
        let mut spec = patch();
        assert!(!spec.wireframe);
        let build = |p: Patch| {
            Native::new(
                &Component::Parametric(Box::new(p)),
                "",
                "",
                "",
                GOLD,
                false,
                &serde_json::Value::Null,
            )
            .unwrap()
        };
        let clean = build(spec.clone());
        spec.wireframe = true;
        let lined = build(spec);
        assert!(clean.assets.contains_key("u") && clean.assets.contains_key("z"));
        assert!(!clean.assets.contains_key("rho") && !clean.assets.contains_key("rms"));
        for q in [0., 0.43, 1.] {
            let projection = |m: &Native| {
                let Data::Parametric(s) = &m.data else {
                    unreachable!()
                };
                s.projection(m, s.camera(q)).unwrap()
            };
            let (a, b) = (projection(&clean), projection(&lined));
            assert_eq!((a.depth.len(), b.depth.len()), (1, 21));
            assert_eq!(a.depth[0], b.depth[0]);
            assert_eq!(a.scale, b.scale);
            assert_eq!(clean.measure(q).unwrap(), lined.measure(q).unwrap());
        }
    }

    #[test]
    fn analytic_radius_survives_between_samples() {
        let model = Stage::new(&patch()).unwrap();
        for q in [0.0, 0.31, 0.503, 0.996, 1.] {
            assert!((model.measure(q).unwrap()["rho"] - 2.7).abs() < 1e-12);
        }
    }

    #[test]
    fn reversed_section_holds_and_tracks_a_signed_scalar() {
        let mut p = patch();
        p.scan = Axis::V;
        p.sweep = Some([PI, 0.]);
        p.scalar = Some("cos(v)".into());
        p.reading = Reading::Value;
        p.travel = Some(0.8);
        let model = Stage::new(&p).unwrap();
        for (t, y) in [(0., -1.), (0.4, 0.), (0.8, 1.), (0.95, 1.)] {
            let v = model.measure(t).unwrap();
            assert!((v["value"] - y).abs() < 1e-12);
            assert!((v["x"] - 2. - 0.7 * y).abs() < 1e-12);
        }
    }

    #[test]
    fn auto_plan_is_stable_and_leaves_values_and_explicit_poses_alone() {
        let mut p = patch();
        let reference = Stage::new(&p).unwrap();
        assert!(reference.camera_plan().is_none());
        p.camera = Some(serde_json::from_str(r#""auto""#).unwrap());
        let stage = Stage::new(&p).unwrap();
        let plan = stage.camera_plan().unwrap();
        assert_eq!(plan, Stage::new(&p).unwrap().camera_plan().unwrap());
        assert_eq!(plan["samples"], 9);
        for t in [0., 0.23, 0.77, 1.] {
            assert_eq!(stage.measure(t).unwrap(), reference.measure(t).unwrap());
        }
        let fixed = [[27., 42., 0.9]; 2];
        p.camera = Some(Camera::Poses(fixed));
        let manual = Stage::new(&p).unwrap();
        assert!(manual.camera_plan().is_none());
        assert_eq!(manual.camera, fixed);
    }

    #[test]
    fn sweep_checks_between_mesh_columns_and_only_at_real_export_times() {
        let p: Patch = serde_json::from_value(json!({
            "xyz":["u","v","sin(8*pi*u)"],"u":[0,1],"v":[0,1],"travel":0.75,"grid":9
        }))
        .unwrap();
        let stage = Stage::new(&p).unwrap();
        let clock = noema_ir::FrameClock::new(2., 16).unwrap();
        let shown = [0, 12, 31];
        for k in shown {
            let values = stage.measure(clock.time(k).unwrap() / 2.).unwrap();
            stage.section(&values, |_| {}).unwrap();
        }
        let (frame, reason) = stage.check_sweep(clock, 2., &shown).unwrap_err();
        assert!(!shown.contains(&frame) && clock.time(frame).is_some());
        assert!(reason.contains("departs"));
    }

    #[test]
    fn invalid_domains_and_unsafe_views_fail_before_export() {
        for k in 0..7 {
            let mut p = patch();
            match k {
                0 => p.xyz[0] = "1/(u-u)".into(),
                1 => p.u = [1., 1.],
                2 => p.probe = Some(10.),
                3 => p.camera = Some(Camera::Poses([[0., 20., 0.5], [40., 110., 0.8]])),
                4 => p.reading = Reading::Value,
                5 => p.travel = Some(0.),
                _ => p.xyz = ["0".into(), "0".into(), "0".into()],
            }
            assert!(Stage::new(&p).is_err(), "{k}");
        }
    }
}
