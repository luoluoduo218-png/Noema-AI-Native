//! Optional, resolution-independent drawing helpers for local callbacks.
//! Geometry is in Cartesian world units. Stroke widths and labels stay in
//! logical viewport units independent of camera movement and export size.
use super::Frame;
use noema_ir::{Asset, Color, Draw, FrameScene, Point, Rect, Shape, VisualInstanceId};
use noema_render::{CpuRenderer, Image, Layer, PointBatch, Sampling};
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Clone, Copy)]
pub struct View {
    pub(super) center: Point,
    pub(super) scale: f64,
}
impl View {
    /// Input axes increase rightwards and upwards. Reserve a margin in 1600×900 units.
    pub fn fit(x: [f64; 2], y: [f64; 2], margin: f64) -> Result<Self, String> {
        if !x.into_iter().chain(y).all(f64::is_finite)
            || x[0] >= x[1]
            || y[0] >= y[1]
            || !(0.0..450.).contains(&margin)
        {
            return Err("fit needs ordered finite ranges and margin in [0,450)".into());
        }
        let scale =
            ((1600. - 2. * margin) / (x[1] - x[0])).min((900. - 2. * margin) / (y[1] - y[0]));
        if !scale.is_finite() || scale <= 0. {
            return Err("invalid camera scale".into());
        }
        Ok(Self {
            center: [x[0].midpoint(x[1]), y[0].midpoint(y[1])],
            scale,
        })
    }
    /// Track a target while keeping the given reference points within the margin.
    pub fn follow(self, target: Point, keep: &[Point], margin: f64) -> Result<Self, String> {
        if !(0.0..450.).contains(&margin)
            || !target
                .iter()
                .chain(keep.iter().flatten())
                .all(|v| v.is_finite())
        {
            return Err("invalid camera target".into());
        }
        let mut scale = self.scale;
        for p in keep {
            for i in 0..2 {
                let r = (p[i] - target[i]).abs();
                if r > 0. {
                    scale = scale.min(([800., 450.][i] - margin) / r);
                }
            }
        }
        if scale <= 0. {
            return Err("invalid camera extent".into());
        }
        Ok(Self {
            center: target,
            scale,
        })
    }
    pub fn blend(self, to: Self, progress: f64) -> Self {
        let u = progress.clamp(0., 1.);
        let s = u * u * u * (10. + u * (6. * u - 15.));
        Self {
            center: std::array::from_fn(|i| self.center[i] * (1. - s) + to.center[i] * s),
            scale: self.scale * libm::pow(to.scale / self.scale, s),
        }
    }
    pub fn project(self, p: Point) -> Point {
        [
            800. + (p[0] - self.center[0]) * self.scale,
            450. - (p[1] - self.center[1]) * self.scale,
        ]
    }
}

/// Construct once in a OnceLock or store per scene. Glyph outlines are shared across frames.
pub struct Labels {
    assets: BTreeMap<String, Asset>,
    cpu: OnceLock<CpuRenderer>,
    numbers: BTreeMap<String, Readout>,
}
impl Labels {
    /// Use the exact geometry already shaped for this chapter.
    pub fn size(&self, key: &str) -> Result<Point, String> {
        self.assets
            .get(key)
            .map(|a| [a.width, a.height])
            .ok_or_else(|| format!("unknown label {key}"))
    }
    pub fn new(text: &[(&str, &str, f64)], math: &[(&str, &str, f64)]) -> Result<Self, String> {
        let mut assets = BTreeMap::new();
        for (items, equation) in [(text, false), (math, true)] {
            for &(id, body, size) in items {
                if !size.is_finite()
                    || size <= 0.
                    || size > 512.
                    || id.starts_with('\0')
                    || id.is_empty()
                    || assets.contains_key(id)
                {
                    return Err("use unique label IDs and valid sizes".into());
                }
                let a = if equation {
                    noema_math_layout::layout_math(body, size)?
                } else {
                    noema_math_layout::layout_text(body, size)?
                };
                assets.insert(id.into(), a);
            }
        }
        Ok(Self {
            cpu: OnceLock::new(),
            numbers: BTreeMap::new(),
            assets,
        })
    }
}
// Avoid repeating Typst work for each chapter and each readout. Static
// cells are bounded by size count. Unit text remains local to the chapter.
fn cells(size: f64) -> Result<std::sync::Arc<Vec<(char, Asset)>>, String> {
    use std::sync::{Arc, Mutex};
    type Digits = Arc<Vec<(char, Asset)>>;
    static CACHE: OnceLock<Mutex<BTreeMap<u64, Digits>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let key = size.to_bits();
    if let Some(hit) = cache.lock().unwrap().get(&key).cloned() {
        return Ok(hit);
    }
    let digits: Digits = Arc::new(
        "0123456789.-+"
            .chars()
            .map(|ch| noema_math_layout::layout_text(&ch.to_string(), size).map(|a| (ch, a)))
            .collect::<Result<_, _>>()?,
    );
    let mut entries = cache.lock().unwrap();
    if entries.len() < 8 {
        entries.insert(key, digits.clone());
    }
    Ok(digits)
}
struct Readout {
    decimals: usize,
    signed: bool,
    advance: f64,
    height: f64,
    glyphs: BTreeMap<char, String>,
    unit: Option<String>,
}
impl Labels {
    /// Shape signs, digits, separator and unit once, before any worker renders.
    pub fn with_number(
        mut self,
        key: &str,
        size: f64,
        decimals: usize,
        signed: bool,
        unit: &str,
    ) -> Result<Self, String> {
        if key.is_empty()
            || self.numbers.contains_key(key)
            || !(0.0 < size && size <= 512.)
            || decimals > 15
        {
            return Err("use a unique readout, size (0,512] and 0..15 decimals".into());
        }
        let mut spec = Readout {
            decimals,
            signed,
            advance: 0.,
            height: 0.,
            glyphs: BTreeMap::new(),
            unit: None,
        };
        for (ch, a) in cells(size)?.iter() {
            let name = format!("\0{}:{ch}", size.to_bits());
            spec.advance = spec.advance.max(a.width);
            spec.height = spec.height.max(a.height);
            self.assets.entry(name.clone()).or_insert_with(|| a.clone());
            spec.glyphs.insert(*ch, name);
        }
        if !unit.trim().is_empty() {
            let name = format!("\0unit:{key}");
            let a = noema_math_layout::layout_text(unit, size)?;
            spec.height = spec.height.max(a.height);
            spec.unit = Some(name.clone());
            self.assets.insert(name, a);
        }
        self.numbers.insert(key.into(), spec);
        self.cpu.take();
        Ok(self)
    }
}
impl Canvas<'_> {
    /// Fixed logical anchor at the decimal separator (integer right edge if
    /// precision is zero). Formatting never changes the measured quantity.
    pub fn number(
        &mut self,
        key: &str,
        value: f64,
        [x, y]: Point,
        color: Color,
    ) -> Result<(), String> {
        let spec = self
            .labels
            .numbers
            .get(key)
            .ok_or_else(|| format!("unknown readout {key}"))?;
        if !value.is_finite() {
            return Err(format!("nonfinite readout {key}"));
        }
        let digits = format!("{:.*}", spec.decimals, value.abs());
        let neg = value.is_sign_negative() && digits.bytes().any(|b| matches!(b, b'1'..=b'9'));
        let sign = if neg {
            Some('-')
        } else if spec.signed {
            Some('+')
        } else {
            None
        };
        let step = spec.advance;
        let left = x - step
            * (digits.find('.').unwrap_or(digits.len()) + usize::from(sign.is_some())) as f64;
        let right = x + if spec.decimals == 0 {
            0.
        } else {
            (spec.decimals as f64 + 0.5) * step
        };
        let unit_x = right + step * 0.5;
        let end = spec
            .unit
            .as_ref()
            .map_or(right, |id| unit_x + self.labels.assets[id].width);
        if !(left >= 0. && y >= 0. && end <= 1600. && y + spec.height <= 900.) {
            return Err(format!(
                "readout {key} outside viewport, move the decimal anchor"
            ));
        }
        self.occupied.push([left, y, end - left, spec.height]);
        let mut px = left;
        for ch in sign.into_iter().chain(digits.chars()) {
            let id = &spec.glyphs[&ch];
            let w = if ch == '.' { step * 0.5 } else { step };
            let origin = [px + (w - self.labels.assets[id].width) * 0.5, y];
            self.shape(
                Shape::Asset {
                    key: id.clone(),
                    origin,
                    scale: 1.,
                },
                color,
            );
            px += w;
        }
        if let Some(id) = &spec.unit {
            self.shape(
                Shape::Asset {
                    key: id.clone(),
                    origin: [unit_x, y],
                    scale: 1.,
                },
                color,
            );
        }
        Ok(())
    }
}
fn draw(shape: Shape, color: Color) -> Draw {
    Draw {
        id: VisualInstanceId {
            math_id: String::new(),
            instance_path: String::new(),
        },
        shape,
        color,
        opacity: 1.,
        layer: 0,
        semantic: String::new(),
        screen_offset: [0.; 2],
        camera_origin: None,
    }
}
fn surface_grid(
    size: [usize; 2],
    point: impl Fn(usize, usize) -> [f64; 3],
) -> Result<Shape, String> {
    let [nx, ny] = size;
    let count = nx
        .checked_mul(ny)
        .filter(|&n| nx >= 2 && ny >= 2 && n <= u32::MAX as usize)
        .ok_or("invalid surface size")?;
    let mut vertices = Vec::new();
    vertices
        .try_reserve_exact(count)
        .map_err(|e| e.to_string())?;
    for j in 0..ny {
        for i in 0..nx {
            vertices.push(point(i, j));
        }
    }

    Shape::lit_grid(size, vertices, vec![])
}
/// An immutable, projected lit grid, built once inside Frame::resources.
pub struct Surface(std::sync::Arc<Vec<Draw>>);
impl Surface {
    pub fn new(
        size: [usize; 2],
        point: impl Fn(usize, usize) -> [f64; 3],
        color: Color,
    ) -> Result<Self, String> {
        Ok(Self(std::sync::Arc::new(vec![draw(
            surface_grid(size, point)?,
            color,
        )])))
    }
}

pub struct Canvas<'a> {
    view: View,
    scene: FrameScene,
    layers: Vec<Layer<'a>>,
    depth_end: Option<(usize, usize)>,
    interleaved: bool,
    labels: &'a Labels,
    occupied: Vec<Rect>,
}
impl<'a> Canvas<'a> {
    pub fn new(view: View) -> Self {
        static EMPTY: OnceLock<Labels> = OnceLock::new();
        Self::with_labels(view, EMPTY.get_or_init(|| Labels::new(&[], &[]).unwrap()))
    }
}
impl<'a> Canvas<'a> {
    pub fn with_labels(view: View, labels: &'a Labels) -> Self {
        Self {
            view,
            labels,
            occupied: vec![],
            layers: vec![],
            depth_end: None,
            interleaved: false,
            scene: FrameScene {
                draws: vec![],
                camera: [0.; 3],
                background: [11, 16, 32, 255],
                viewport: [1600., 900.],
            },
        }
    }
    pub fn background(&mut self, color: Color) {
        self.scene.background = color;
    }
    pub fn shape(&mut self, shape: Shape, color: Color) {
        if shape.is_depth_tested() {
            let i = self.scene.draws.len();
            self.interleaved |= self
                .depth_end
                .is_some_and(|end| end != (i, self.layers.len()));
            self.depth_end = Some((i + 1, self.layers.len()));
        }
        self.scene.draws.push(draw(shape, color));
    }
    pub fn line(&mut self, a: Point, b: Point, color: Color, width: f64) {
        self.shape(
            Shape::Line {
                a: self.view.project(a),
                b: self.view.project(b),
                width,
            },
            color,
        );
    }
    pub fn axes(&mut self, color: Color, width: f64) {
        let [x, y] = self.view.project([0., 0.]);
        if (0. ..=900.).contains(&y) {
            self.shape(
                Shape::Line {
                    a: [0., y],
                    b: [1600., y],
                    width,
                },
                color,
            );
        }
        if (0. ..=1600.).contains(&x) {
            self.shape(
                Shape::Line {
                    a: [x, 0.],
                    b: [x, 900.],
                    width,
                },
                color,
            );
        }
    }
    pub fn point(&mut self, p: Point, radius: f64, color: Color) {
        let center = self.view.project(p);
        self.occupied.push([
            center[0] - radius,
            center[1] - radius,
            2. * radius,
            2. * radius,
        ]);
        self.shape(Shape::Circle { center, radius }, color);
    }
    pub fn tangent(&mut self, p: Point, slope: f64, half_length: f64, color: Color, width: f64) {
        let dx = half_length / 1_f64.hypot(slope);
        self.line(
            [p[0] - dx, p[1] - dx * slope],
            [p[0] + dx, p[1] + dx * slope],
            color,
            width,
        );
    }
    pub fn trace(&mut self, path: &[Point], fraction: f64, color: Color, width: f64) {
        if path.len() < 2 {
            return;
        }
        let pos = fraction.clamp(0., 1.) * (path.len() - 1) as f64;
        let idx = pos.floor() as usize;
        let mut points = path[..=idx]
            .iter()
            .map(|&p| self.view.project(p))
            .collect::<Vec<_>>();
        if pos.fract() > 0. && idx + 1 < path.len() {
            points.push(self.view.project(std::array::from_fn(|i| {
                path[idx][i] + pos.fract() * (path[idx + 1][i] - path[idx][i])
            })));
        }
        if points.len() >= 2 {
            self.shape(
                Shape::Polyline {
                    points,
                    width,
                    closed: false,
                    fill: false,
                },
                color,
            );
        }
    }
    pub fn curve(
        &mut self,
        domain: [f64; 2],
        segments: usize,
        f: impl Fn(f64) -> Point,
        color: Color,
        width: f64,
    ) -> Result<(), String> {
        if !(1..=65536).contains(&segments) {
            return Err("curve expects 1..65536 segments".into());
        }
        let mut points = Vec::with_capacity(segments + 1);
        for i in 0..=segments {
            let p = self.view.project(f(
                domain[0] + (domain[1] - domain[0]) * i as f64 / segments as f64
            ));
            if !p.iter().all(|v| v.is_finite()) {
                return Err("nonfinite curve, split the domain".into());
            }
            points.push(p);
        }
        self.shape(
            Shape::Polyline {
                points,
                width,
                closed: false,
                fill: false,
            },
            color,
        );
        Ok(())
    }
    /// Place a text or math asset using a fractional anchor in its screen box.
    /// The returned rectangle can be used to align subsequent assets.
    pub fn text_at(
        &mut self,
        key: &str,
        at: Point,
        anchor: Point,
        scale: f64,
        color: Color,
    ) -> Result<Rect, String> {
        let [w, h] = self.labels.size(key)?.map(|d| d * scale);
        let origin = [at[0] - w * anchor[0], at[1] - h * anchor[1]];
        let rect = [origin[0], origin[1], w, h];
        if !anchor.iter().all(|v| (0.0..=1.0).contains(v))
            || !scale.is_finite()
            || scale <= 0.
            || !rect.iter().all(|v| v.is_finite())
        {
            return Err(format!("invalid anchor, position or scale for {key}"));
        }
        self.reserve(rect);
        self.shape(
            Shape::Asset {
                key: key.into(),
                origin,
                scale,
            },
            color,
        );
        Ok(rect)
    }
    /// Reserve a logical screen rectangle such as a subtitle lane.
    pub fn reserve(&mut self, r: Rect) {
        self.occupied.push(r);
    }
    pub fn label(&mut self, key: &str, at: Point, color: Color) -> Result<(), String> {
        let [w, h] = self.labels.size(key)?;
        let [x, y] = self.view.project(at);
        for gap in [16., 32., 64., 96.] {
            for [l, t] in [
                [x + gap, y - h - gap],
                [x + gap, y + gap],
                [x - w - gap, y - h - gap],
                [x - w - gap, y + gap],
                [x - w / 2., y - h - gap],
                [x - w / 2., y + gap],
            ] {
                if !fits([l, t, w, h], &self.occupied) {
                    continue;
                }
                self.occupied.push([l, t, w, h]);
                self.shape(
                    Shape::Asset {
                        key: key.into(),
                        origin: [l, t],
                        scale: 1.,
                    },
                    color,
                );
                return Ok(());
            }
        }
        Err(format!("no free placement for {key}"))
    }
    fn layer(&mut self, layer: Layer<'a>) {
        self.layers.push(layer);
    }
    /// Logical screen coordinates. Borrow immutable buffers through render().
    pub fn image(&mut self, rect: Rect, image: &'a Image, sampling: Sampling) {
        self.layer(Layer::image(self.scene.draws.len(), rect, image, sampling));
    }
    pub fn pixels(&mut self, origin: [i32; 2], image: &'a Image) {
        self.layer(Layer::pixels(self.scene.draws.len(), origin, image));
    }
    pub fn points(&mut self, batch: &'a PointBatch) {
        self.layer(Layer::points(self.scene.draws.len(), batch));
    }
    /// Generate a row-major lit surface. Grid topology stays implicit.
    pub fn surface(
        &mut self,
        size: [usize; 2],
        point: impl Fn(usize, usize) -> [f64; 3],
        color: Color,
    ) -> Result<(), String> {
        self.shape(surface_grid(size, point)?, color);
        Ok(())
    }
    /// Place one cached grid before any moving depth geometry.
    pub fn fixed_surface(&mut self, surface: &'a Surface) -> Result<(), String> {
        if self.depth_end.is_some() {
            return Err("place fixed_surface first in the shared depth pass".into());
        }
        let i = self.scene.draws.len();
        self.layer(Layer::fixed_depth(i, &surface.0));
        self.depth_end = Some((i, self.layers.len()));
        Ok(())
    }
    pub fn render(&self, frame: &Frame<'_>, buf: &mut [u8]) -> Result<(), String> {
        if self.interleaved {
            return Err(
                "keep 3D shapes together in one shared depth pass between backdrop and foreground"
                    .into(),
            );
        }
        self.labels
            .cpu
            .get_or_init(|| CpuRenderer::from_assets(&self.labels.assets))
            .render_layers(&self.scene, &self.layers, frame.width, frame.height, buf)
    }
}
impl Frame<'_> {
    pub fn progress(&self, start: f64, end: f64) -> Result<f64, String> {
        if !(0. <= start && start < end && end <= self.seconds) {
            return Err("invalid chapter interval".into());
        }
        if let Some(intervals) = self.intervals {
            let mut seen = intervals.lock().map_err(|_| "invalid progress intervals")?;
            if seen.len() < 12 && !seen.contains(&[start, end]) {
                seen.push([start, end]);
            }
        }
        Ok(((self.time - start) / (end - start)).clamp(0., 1.))
    }
}

/// Plan once in logical screen coordinates, outside the per-frame callback.
/// Bounds are the union of possible anchor positions, not a sampled trajectory.
pub struct LabelPlan(BTreeMap<String, Slot>);
struct Slot {
    key: String,
    anchor: Rect,
    offset: Point,
    side: bool,
    size: Point,
}
fn fits([l, t, w, h]: Rect, occupied: &[Rect]) -> bool {
    l >= 16.
        && t >= 16.
        && l + w <= 1584.
        && t + h <= 884.
        && !occupied.iter().any(|&[x, y, a, b]| {
            l < x + a + 4. && x < l + w + 4. && t < y + b + 4. && y < t + h + 4.
        })
}
impl Labels {
    pub fn plan(
        &self,
        items: &[(&str, &str, Rect)],
        reserved: &[Rect],
    ) -> Result<LabelPlan, String> {
        let mut occupied = reserved.to_vec();
        let mut slots = BTreeMap::new();
        let mut sorted = items.to_vec();
        sorted.sort_by_key(|v| v.0);
        for (id, key, anchor) in sorted {
            let [x, y, dx, dy] = anchor;
            if id.is_empty()
                || slots.contains_key(id)
                || !anchor.iter().all(|n| n.is_finite())
                || dx < 0.
                || dy < 0.
            {
                return Err(format!("invalid label or anchor {id}"));
            }
            let a = self
                .assets
                .get(key)
                .ok_or_else(|| format!("unknown label {key}"))?;
            let (w, h) = (a.width, a.height);
            let mut candidates = vec![];
            for g in [16., 32., 64., 96.] {
                for [u, v] in [
                    [g, -g - h],
                    [g, g],
                    [-w - g, -g - h],
                    [-w - g, g],
                    [-w / 2., -g - h],
                    [-w / 2., g],
                ] {
                    candidates.push(([x + u, y + v, w + dx, h + dy], [u, v], false));
                }
            }
            for j in 0..=108 {
                let top = 16. + j as f64 * 8.;
                for left in [1584. - w, 16.] {
                    candidates.push(([left, top, w, h], [left, top], true));
                }
            }
            let (rect, offset, side) = candidates
                .into_iter()
                .find(|(r, _, _)| fits(*r, &occupied))
                .ok_or_else(|| format!("no stable placement for {id}"))?;
            occupied.push(rect);
            slots.insert(
                id.to_string(),
                Slot {
                    key: key.into(),
                    anchor,
                    offset,
                    side,
                    size: [w, h],
                },
            );
        }
        Ok(LabelPlan(slots))
    }
}
impl Canvas<'_> {
    pub fn planned_label(
        &mut self,
        plan: &LabelPlan,
        id: &str,
        at: Point,
        color: Color,
    ) -> Result<(), String> {
        let slot = plan
            .0
            .get(id)
            .ok_or_else(|| format!("unplanned label {id}"))?;
        let a = self
            .labels
            .assets
            .get(&slot.key)
            .ok_or_else(|| format!("missing label {id}"))?;
        let [x, y] = self.view.project(at);
        let [u, v, dx, dy] = slot.anchor;
        if !(u..=u + dx).contains(&x)
            || !(v..=v + dy).contains(&y)
            || [a.width, a.height] != slot.size
        {
            return Err(format!("label {id} left its plan"));
        }
        let [l, t] = if slot.side {
            slot.offset
        } else {
            [x + slot.offset[0], y + slot.offset[1]]
        };
        let rect = [l, t, a.width, a.height];
        if !fits(rect, &self.occupied) {
            return Err(format!("label {id} intersects reserved area"));
        }
        self.reserve(rect);
        self.shape(
            Shape::Asset {
                key: slot.key.clone(),
                origin: [l, t],
                scale: 1.,
            },
            color,
        );
        Ok(())
    }
}

#[test]
fn placed_text_uses_existing_asset_and_reserves_scaled_bounds() {
    let labels = Labels::new(&[("t", "Label", 28.)], &[("m", "x^2", 34.)]).unwrap();
    let mut c = Canvas::with_labels(View::fit([-1., 1.], [-1., 1.], 0.).unwrap(), &labels);
    for k in ["t", "m"] {
        let [w, h] = labels.size(k).unwrap();
        let rect = c
            .text_at(k, [400., 300.], [0.5, 1.], 0.5, [255; 4])
            .unwrap();
        assert_eq!(rect, [400. - w / 4., 300. - h / 2., w / 2., h / 2.]);
        assert_eq!(c.occupied.last(), Some(&rect));
    }
    assert!(c.text_at("t", [0.; 2], [2., 1.], 1., [255; 4]).is_err());
    assert!(labels.size("missing").is_err());
}
