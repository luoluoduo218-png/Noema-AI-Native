//! Native project components. One immutable model provides pixels and numeric probes.
use noema_ir::{Asset, Color, Draw, FrameScene, Point, Shape, VisualInstanceId};
use noema_math::{spectral::*, Complex as C};
use noema_render::{CpuRenderer, Image, Layer};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    f64::consts::{PI, TAU},
};
type R<T> = Result<T, String>;
const BLUE: Color = [88, 166, 255, 255];
const GOLD: Color = [255, 209, 102, 255];

const INK: Color = [232, 237, 245, 255];
const GRID: Color = [53, 72, 104, 255];
#[derive(Deserialize, Serialize, Clone)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Component {
    Rotation {
        turns: Option<f64>,
        phase: Option<f64>,
    },
    Signal {
        terms: Vec<[f64; 3]>,
    },
    Epicycles {
        svg: String,
        samples: Option<usize>,
        counts: Vec<usize>,
        zoom: Option<f64>,
        full: Option<bool>,
    },
    Image {
        grid: usize,
        pixels: GridData,
        radius: [f64; 2],
        high_pass: Option<bool>,
    },
    Heat {
        grid: Option<usize>,
        modes: Vec<[f64; 3]>,
        alpha: f64,
        until: f64,
    },
    Surface {
        grid: usize,
        heights: GridData,
    },
}
/// Explicit samples remain valid. Expressions run once at the requested
/// resolution, never in the frame loop. Store the compact formula in the job.
#[derive(Deserialize, Serialize, Clone)]
#[serde(untagged, deny_unknown_fields)]
pub enum GridData {
    Values(Vec<f64>),
    Formula {
        expr: String,
        x: Option<[f64; 2]>,
        y: Option<[f64; 2]>,
    },
}
impl GridData {
    fn samples(&self, n: usize) -> R<std::borrow::Cow<'_, [f64]>> {
        use std::borrow::Cow;
        match self {
            Self::Values(v) => Ok(Cow::Borrowed(v)),
            Self::Formula { expr, x, y } => {
                let f = super::sketch::expression(expr).map_err(|e| e.message)?;
                let axis = |span: Option<[f64; 2]>| -> R<Vec<f64>> {
                    let [lo, hi] = span.unwrap_or([-1., 1.]);
                    if lo == hi || !(hi - lo).is_finite() {
                        return Err("expected distinct finite axis endpoints".into());
                    }
                    Ok((0..n)
                        .map(|i| {
                            if i == n - 1 {
                                hi
                            } else {
                                lo + (hi - lo) * (i as f64 / (n - 1) as f64)
                            }
                        })
                        .collect())
                };
                let xs = axis(*x)?;
                let ys = axis(*y)?;
                let mut values = Vec::with_capacity(n * n);
                let mut vars = BTreeMap::from([
                    ("x".to_owned(), 0.),
                    ("y".to_owned(), 0.),
                    ("pi".to_owned(), PI),
                ]);
                for (row, y) in ys.into_iter().enumerate() {
                    *vars.get_mut("y").unwrap() = y;
                    for (col, &x) in xs.iter().enumerate() {
                        *vars.get_mut("x").unwrap() = x;
                        values.push(
                            f.eval(&vars)
                                .map_err(|e| format!("grid [{col},{row}]: {e}"))?,
                        );
                    }
                }
                Ok(Cow::Owned(values))
            }
        }
    }
}

struct HeatMode {
    m: u32,
    k: u32,
    amplitude: f64,
    x: Vec<f64>,
    y: Vec<f64>,
}
impl HeatMode {
    fn new([m, k, amplitude]: [f64; 3], n: usize) -> Self {
        let basis = |j: f64| {
            (0..n)
                .map(|i| {
                    if i == 0 || i == n - 1 {
                        0.
                    } else {
                        libm::sin(j * PI * i as f64 / (n - 1) as f64)
                    }
                })
                .collect()
        };
        Self {
            m: m as u32,
            k: k as u32,
            amplitude,
            x: basis(m),
            y: basis(k),
        }
    }
}
struct SpectrumSample {
    radius: f64,
    power: f64,
    gray: u8,
}
enum Data {
    Orbit(Vec<[f64; 3]>, bool, Vec<C>),
    Chain {
        outline: Vec<C>,
        coeff: Vec<(i64, C)>,
        traces: BTreeMap<usize, Vec<C>>,
        counts: Vec<usize>,
        zoom: f64,
        full: bool,
    },
    Image {
        n: usize,
        spectrum: Vec<C>,
        table: Vec<SpectrumSample>,
        inverse: Box<Fft2Plan>,
        range: [f64; 2],
        high: bool,
    },
    Field {
        n: usize,
        base: Vec<f64>,
        modes: Vec<HeatMode>,
        rate: f64,
    },
}
pub struct Native {
    data: Data,
    assets: BTreeMap<String, Asset>,
    cpu: CpuRenderer,
    accent: Color,
}
fn path(d: &str, n: usize) -> R<Vec<C>> {
    use svgtypes::{SimplePathSegment::*, SimplifyingPathParser as Parser};
    let mut points = vec![];
    let mut at = C::cis(0.);
    let mut closed = false;
    for item in Parser::from(d) {
        if closed || points.len() > 262144 {
            return Err("one bounded SVG subpath required".into());
        }
        let (b, c, to) = match item.map_err(|e| e.to_string())? {
            MoveTo { x, y } if points.is_empty() => {
                at = C { re: x, im: -y };
                points.push(at);
                continue;
            }
            MoveTo { .. } => return Err("multiple SVG contours".into()),
            LineTo { x, y } => {
                at = C { re: x, im: -y };
                points.push(at);
                continue;
            }
            ClosePath => {
                closed = true;
                continue;
            }
            CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => (
                C { re: x1, im: -y1 },
                C { re: x2, im: -y2 },
                C { re: x, im: -y },
            ),
            Quadratic { x1, y1, x, y } => {
                let p = C { re: x1, im: -y1 };
                let q = C { re: x, im: -y };
                (
                    (at + p.scale(2.)).scale(1. / 3.),
                    (q + p.scale(2.)).scale(1. / 3.),
                    q,
                )
            }
        };
        for k in 1..=256 {
            let t = k as f64 / 256.;
            let u = 1. - t;
            points.push(
                at.scale(u * u * u)
                    + b.scale(3. * u * u * t)
                    + c.scale(3. * u * t * t)
                    + to.scale(t * t * t),
            )
        }
        at = to
    }
    if !closed || points.len() < 3 {
        return Err("expected a closed SVG d attribute ending in Z".into());
    }
    points.push(points[0]);
    let mut z = arclength(&points, n)?;
    let center = z
        .iter()
        .copied()
        .reduce(|a, b| a + b)
        .unwrap()
        .scale(1. / n as f64);
    let scale = z
        .iter()
        .map(|a| (*a + center.scale(-1.)).magnitude())
        .fold(0., f64::max);
    if !scale.is_finite() || scale <= 1e-12 {
        return Err("degenerate curve".into());
    }
    for v in &mut z {
        *v = (*v + center.scale(-1.)).scale(1. / scale)
    }
    Ok(z)
}
fn field_size(n: usize) -> R<()> {
    if !(2..=512).contains(&n) {
        return Err("grid must be in 2..512".into());
    }
    Ok(())
}
fn trace(coeff: &[(i64, C)], samples: usize) -> R<Vec<C>> {
    let mut points = vec![C { re: 0., im: 0. }; samples];
    for &(i, a) in coeff {
        points[i.rem_euclid(samples as i64) as usize] = a.scale(samples as f64);
    }
    fft(&mut points, true)?;
    Ok(points)
}
fn orbit(terms: Vec<[f64; 3]>, unit: bool) -> Data {
    let samples =
        (terms.iter().map(|t| t[1].abs()).fold(0., f64::max) * 20.).clamp(600., 40960.) as usize;
    let curve = (0..=samples)
        .map(|i| signal(&terms, i as f64 / samples as f64))
        .collect();
    Data::Orbit(terms, unit, curve)
}
fn signal(terms: &[[f64; 3]], t: f64) -> C {
    terms
        .iter()
        .map(|[a, k, p]| C::cis(TAU * k * t + p).scale(*a))
        .reduce(|a, b| a + b)
        .unwrap()
}
impl Native {
    pub fn new(c: &Component, title: &str, caption: &str, label: &str, accent: Color) -> R<Self> {
        let data = match c {
            Component::Rotation { turns, phase } => {
                let t = turns.unwrap_or(1.);
                let p = phase.unwrap_or(0.);
                if t.abs() > 64. || p.abs() > 1e6 {
                    return Err("invalid rotation".into());
                }
                orbit(vec![[1., t, p]], true)
            }
            Component::Signal { terms } => {
                if terms.is_empty()
                    || terms.len() > 128
                    || terms
                        .iter()
                        .any(|[a, f, p]| a.abs() > 1e6 || f.abs() > 2048. || p.abs() > 1e6)
                {
                    return Err("expected up to 128 [amplitude,cycles,phase] terms".into());
                }
                orbit(terms.clone(), false)
            }
            Component::Epicycles {
                svg,
                samples,
                counts,
                zoom,
                full,
            } => {
                let n = samples.unwrap_or(16384);
                let zoom = zoom.unwrap_or(1.);
                if !(16..=65536).contains(&n)
                    || !n.is_power_of_two()
                    || counts.is_empty()
                    || counts.len() > 128
                    || counts.iter().any(|&x| x == 0 || x >= n || x > 8192)
                    || !(1.0..=512.).contains(&zoom)
                {
                    return Err("invalid sample size, count or zoom".into());
                }
                let outline = path(svg, n)?;
                let coeff = harmonics(outline.clone())?;
                // Only the prefix and camera change within a Fourier stage.
                // Cache up to 8 MiB of exact inverse transforms per chapter.
                let mut traces = BTreeMap::new();
                for &count in counts {
                    if traces.len() >= (8 * 1024 * 1024) / (n * size_of::<C>()) {
                        break;
                    }
                    if let std::collections::btree_map::Entry::Vacant(entry) = traces.entry(count) {
                        entry.insert(trace(&coeff[..=count], n)?);
                    }
                }
                Data::Chain {
                    outline,
                    coeff,
                    traces,
                    counts: counts.clone(),
                    zoom,
                    full: full.unwrap_or(false),
                }
            }
            Component::Image {
                grid: n,
                pixels,
                radius,
                high_pass,
            } => {
                if !(2..=1024).contains(n) || !n.is_power_of_two() {
                    return Err("image grid must be a power of two in 2..1024".into());
                }
                let pixels = pixels.samples(*n)?;
                if pixels.len() != n * n
                    || pixels.iter().any(|x| !(0.0..=1.).contains(x))
                    || radius.iter().any(|x| !(0.0..=2048.).contains(x))
                {
                    return Err("expected n² grayscale values in [0,1], power-of-two grid and nonnegative radius".into());
                }
                let mut spectrum = pixels
                    .iter()
                    .map(|x| C { re: *x, im: 0. })
                    .collect::<Vec<_>>();
                fft2(&mut spectrum, *n, false)?;
                let max = spectrum
                    .iter()
                    .map(|z| z.magnitude().ln_1p())
                    .fold(1., f64::max);
                let table = spectrum
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        let x = frequency(i % n, *n) as f64;
                        let y = frequency(i / n, *n) as f64;
                        let mag = c.magnitude();
                        SpectrumSample {
                            radius: x.hypot(y),
                            power: mag.powi(2),
                            gray: (mag.ln_1p() / max * 255.).round() as u8,
                        }
                    })
                    .collect();
                Data::Image {
                    n: *n,
                    spectrum,
                    table,
                    inverse: Box::new(Fft2Plan::new([*n, *n], true)?),
                    range: *radius,
                    high: high_pass.unwrap_or(false),
                }
            }
            Component::Surface { grid, heights } => {
                field_size(*grid)?;
                let heights = heights.samples(*grid)?;
                if heights.len() != grid * grid || heights.iter().any(|h| h.abs() > 1.) {
                    return Err("surface requires grid² heights in [-1,1]".into());
                }
                Data::Field {
                    n: *grid,
                    base: heights.into_owned(),
                    modes: vec![],
                    rate: 0.,
                }
            }
            Component::Heat {
                grid,
                modes,
                alpha,
                until,
            } => {
                let n = grid.unwrap_or(128);
                field_size(n)?;
                if *alpha <= 0.
                    || *until < 0.
                    || !(alpha * until).is_finite()
                    || modes.is_empty()
                    || modes.len() > 128
                    || modes.iter().any(|[m, k, a]| {
                        [m, k]
                            .iter()
                            .any(|i| i.fract() != 0. || **i < 1. || **i >= (n - 1) as f64)
                            || a.abs() > 1e6
                    })
                {
                    return Err("heat requires positive diffusivity, nonnegative time and resolved integer modes".into());
                }
                Data::Field {
                    n,
                    base: vec![0.; n * n],
                    modes: modes.iter().map(|&m| HeatMode::new(m, n)).collect(),
                    rate: alpha * until,
                }
            }
        };
        let mut assets = BTreeMap::new();
        for (k, text, size) in [
            ("title", title, 43.),
            ("caption", caption, 35.),
            ("label", label, 28.),
        ] {
            if text.is_empty() {
                continue;
            }
            if text.chars().count() > 512 || text.contains('\n') {
                return Err(format!("shorten {k}"));
            }
            let a = noema_math_layout::layout_text(text, size)?;
            if a.width > if k == "label" { 300. } else { 2100. } || a.height > 84. {
                return Err(format!("{k} too large for safe area"));
            }
            assets.insert(k.to_string(), a);
        }
        // Share the fixed digit cells and metric labels across all chapters.
        static CELLS: std::sync::OnceLock<R<BTreeMap<String, Asset>>> = std::sync::OnceLock::new();
        let cells = CELLS
            .get_or_init(|| {
                let mut assets = BTreeMap::new();
                // Fixed cells avoid layout jitter when a sign or digit changes.
                for ch in "0123456789+-.e".chars() {
                    let key = ch.to_string();
                    assets.insert(key.clone(), noema_math_layout::layout_text(&key, 25.)?);
                }
                for (k, text) in [
                    ("components", "Circles"),
                    ("re", "Real"),
                    ("im", "Imag"),
                    ("max", "Peak"),
                    ("rms", "RMS error"),
                    ("radius", "Radius"),
                ] {
                    assets.insert(k.to_string(), noema_math_layout::layout_text(text, 25.)?);
                }
                Ok(assets)
            })
            .as_ref()
            .map_err(Clone::clone)?;
        assets.extend(cells.clone());
        let cpu = CpuRenderer::from_assets(&assets);
        Ok(Self {
            data,
            assets,
            cpu,
            accent,
        })
    }
    /// Per-worker allowance for the dynamic model and raster workspace.
    /// Project assets, codec and allocator high-water marks are separate.
    pub fn scratch_bytes(&self, h: u32) -> usize {
        match &self.data {
            Data::Field { n, .. } => n * n * 192,
            Data::Image { n, .. } => {
                n * n * size_of::<C>() + 8 * (h as usize * 16 / 25).pow(2) + 8 * n * size_of::<C>()
            }
            Data::Chain { outline, .. } => outline.len() * size_of::<C>() * 3,
            Data::Orbit(..) => 0,
        }
    }
    pub fn render(&self, q: f64, w: u32, h: u32, buf: &mut [u8]) -> R<BTreeMap<String, f64>> {
        if w == 0
            || h == 0
            || w < h * 4 / 3
            || buf.len() != w as usize * h as usize * 4
            || !(0.0..=1.).contains(&q)
        {
            return Err("invalid component viewport or time".into());
        }
        let mut f = FrameScene {
            draws: vec![],
            background: [11, 16, 32, 255],
            viewport: [1600., 900.],
            camera: [0.; 3],
        };
        let mut values = BTreeMap::new();
        let mut focus = None;
        let mut picture = None;
        let accent = self.accent;
        match &self.data {
            Data::Orbit(terms, unit, curve) => {
                let amp = terms.iter().map(|t| t[0].abs()).sum::<f64>().max(1e-12);
                let z = signal(terms, q);
                values.insert("re".into(), z.re);
                values.insert("im".into(), z.im);
                let origin = [355., 446.];
                let r = 237. / amp;
                for i in -4..=4 {
                    let d = i as f64 * 60.;
                    line(&mut f, [115. + 240. + d, 206.], [355. + d, 686.], GRID, 1.);
                    line(&mut f, [115., 446. + d], [595., 446. + d], GRID, 1.)
                }
                if *unit {
                    ring(&mut f, origin, 237., BLUE)
                }
                let mut p = origin;
                for [a, k, phase] in terms {
                    let v = C::cis(TAU * k * q + phase).scale(r * a);
                    let next = [p[0] + v.re, p[1] - v.im];
                    if !unit {
                        ring(&mut f, p, (r * a).abs(), GRID)
                    }
                    line(&mut f, p, next, GOLD, 3.5);
                    p = next
                }
                focus = Some(p);
                let samples = curve.len() - 1;
                for (imag, y, c) in [(false, 286., BLUE), (true, 604., accent)] {
                    let v = |z: C| if imag { z.im } else { z.re };
                    let b = if imag { [355., p[1]] } else { [p[0], 446.] };
                    line(&mut f, p, b, c, 1.5);
                    dot(&mut f, b, 6., c);
                    line(&mut f, [712., y], [1512., y], GRID, 2.);
                    let pos = |t: f64, v: f64| [712. + 800. * t, y - 116. * v / amp];
                    poly(
                        &mut f,
                        curve
                            .iter()
                            .enumerate()
                            .map(|(i, z)| pos(i as f64 / samples as f64, v(*z)))
                            .collect(),
                        c,
                        3.,
                    );
                    let a = pos(q, v(z));
                    line(&mut f, [a[0], y], a, c, 1.5);
                    dot(&mut f, a, 7., c)
                }
            }
            Data::Chain {
                outline,
                coeff,
                traces,
                counts,
                zoom,
                full,
            } => {
                let index = ((q * counts.len() as f64) as usize).min(counts.len() - 1);
                let n = counts[index];
                let t = q * counts.len() as f64 - index as f64;
                let z = chain(&coeff[..=n], t);
                let k = 1. + (zoom - 1.) * libm::sin(PI * t).powi(6);
                let pos = |v: C| {
                    let b = v.scale(k) + z[n].scale(1. - k);
                    [800. + 327. * b.re, 450. - 327. * b.im]
                };
                values.insert("components".into(), n as f64);
                values.insert(
                    "rms".into(),
                    libm::sqrt(
                        coeff[n + 1..]
                            .iter()
                            .map(|v| v.1.magnitude().powi(2))
                            .sum::<f64>(),
                    ),
                );
                values.insert("re".into(), z[n].re);
                values.insert("im".into(), z[n].im);
                poly(
                    &mut f,
                    outline.iter().copied().map(pos).collect(),
                    GRID,
                    1.6,
                );
                for (i, a) in z.windows(2).enumerate() {
                    let r = 327. * k * coeff[i + 1].1.magnitude();
                    if *full || r > 0.45 {
                        ring(&mut f, pos(a[0]), r, [88, 166, 255, 110]);
                        line(&mut f, pos(a[0]), pos(a[1]), GOLD, 1.7)
                    }
                }
                let uncached;
                let tr = if let Some(points) = traces.get(&n) {
                    points
                } else {
                    uncached = trace(&coeff[..=n], outline.len())?;
                    &uncached
                };
                let end = (t * tr.len() as f64) as usize;
                let mut points: Vec<_> = tr.iter().take(end + 1).copied().map(pos).collect();
                points.push(pos(z[n]));
                poly(&mut f, points, accent, 3.7);
                focus = Some(pos(z[n]));
            }
            Data::Image {
                n,
                spectrum,
                table,
                inverse,
                range,
                high,
            } => {
                let r = range[0] + q * (range[1] - range[0]);
                let mut v = spectrum.clone();
                let mut error = 0.;
                for (c, sample) in v.iter_mut().zip(table) {
                    if (sample.radius <= r) == *high {
                        error += sample.power;
                        *c = c.scale(0.);
                    }
                }
                inverse.apply(&mut v)?;
                values.insert("rms".into(), libm::sqrt(error) / v.len() as f64);
                values.insert("radius".into(), r);
                picture = Some((*n, table, v, r, *high));
            }
            Data::Field {
                n,
                base,
                modes,
                rate,
            } => {
                let mut heights = std::borrow::Cow::Borrowed(base.as_slice());
                for mode in modes {
                    let power = mode.amplitude * heat_decay(mode.m, mode.k, *rate, q);
                    for (row, b) in heights.to_mut().chunks_exact_mut(*n).zip(&mode.y) {
                        for (v, z) in row.iter_mut().zip(&mode.x) {
                            *v += power * b * z
                        }
                    }
                }
                let (idx, peak) = heights
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.total_cmp(b.1))
                    .unwrap();
                values.insert("max".into(), *peak);
                values.insert("center".into(), heights[(n / 2) * n + n / 2]);
                let scale = modes.iter().map(|v| v.amplitude.abs()).sum::<f64>().max(1.);
                let (sn, cs) = libm::sincos(0.42 + q * 1.6);
                let mut vertices = Vec::with_capacity(n * n);
                let mut colors = Vec::with_capacity(n * n);
                for (i, z) in heights.iter().enumerate() {
                    let x = (i % n) as f64 / (n - 1) as f64 - 0.5;
                    let y = (i / n) as f64 / (n - 1) as f64 - 0.5;
                    let v = x * sn + y * cs;
                    let a = z / scale;
                    vertices.push([
                        800. + 870. * (x * cs - y * sn),
                        450. + 230. * v - 184. * a,
                        -870. * v - 49. * a,
                    ]);
                    let t = if modes.is_empty() {
                        (a + 1.) / 2.
                    } else {
                        a.clamp(0., 1.)
                    };
                    let (lo, hi, u) = if t < 0.5 {
                        (BLUE, GOLD, 2. * t)
                    } else {
                        (GOLD, [255, 80, 80, 255], 2. * t - 1.)
                    };
                    colors.push(std::array::from_fn(|j| {
                        (lo[j] as f64 * (1. - u) + hi[j] as f64 * u) as u8
                    }));
                }
                focus = Some([vertices[idx][0], vertices[idx][1]]);
                add(&mut f, Shape::lit_grid([*n, *n], vertices, colors)?, INK)
            }
        }
        // Fixed title / caption lanes remain opaque during camera moves.
        for y in [0., 800.] {
            let bg = f.background;
            add(
                &mut f,
                Shape::Rect {
                    rect: [0., y, 1600., 100.],
                    radius: 0.,
                },
                bg,
            )
        }
        for (k, y, c) in [("title", 50., INK), ("caption", 850., INK)] {
            if let Some(a) = self.assets.get(k) {
                let scale = (1490. / a.width).min(1.);
                add(
                    &mut f,
                    Shape::Asset {
                        key: k.into(),
                        origin: [800. - a.width * scale / 2., y - a.height * scale / 2.],
                        scale,
                    },
                    c,
                )
            }
        }
        if let Some(p) = focus {
            if let Some(a) = self.assets.get("label") {
                let g = (q.min(1. - q) * 12.).clamp(0., 1.);
                let e = g * g * (3. - 2. * g);
                let x = 60.;
                let b = [x + a.width + 10., 148.];
                let mid = [b[0] + 42., b[1]];
                let interp = |a: Point, b: Point, k: f64| {
                    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]
                };
                line(&mut f, p, interp(p, mid, (e * 1.3).min(1.)), GOLD, 1.6);
                if e > 1. / 1.3 {
                    line(&mut f, mid, interp(mid, b, (e * 1.3 - 1.) / 0.3), GOLD, 1.6);
                    add(
                        &mut f,
                        Shape::Asset {
                            key: "label".into(),
                            origin: [x, 148. - a.height / 2.],
                            scale: 1.,
                        },
                        GOLD,
                    )
                }
            }
            dot(&mut f, p, 12., [255, 209, 102, 55]);
            dot(&mut f, p, 6., GOLD)
        }
        let readings: &[(&str, Color)] = match &self.data {
            Data::Chain { .. } => &[("components", GOLD), ("rms", accent)],
            Data::Orbit(..) => &[("re", BLUE), ("im", accent)],
            Data::Field { .. } => &[("max", GOLD)],
            Data::Image { .. } => &[("radius", GOLD), ("rms", accent)],
        };
        // Isolate text from the data viewport and from the opposite leader lane.
        for (i, &(key, c)) in readings.iter().enumerate() {
            let x = if i == 0 { 1200. } else { 800. };
            let y = if matches!(self.data, Data::Image { .. }) {
                114.
            } else {
                110.
            };
            let value = if values[key].abs() < 0.000005 {
                0.
            } else {
                values[key]
            };
            let text = if key == "components" {
                format!("{value:.0}")
            } else if value.abs() >= 100.0 {
                format!("{value:.2e}")
            } else {
                format!("{value:+.5}")
            };
            add(
                &mut f,
                Shape::Rect {
                    rect: [x - 8., y - 4., 350., 38.],
                    radius: 6.,
                },
                [11, 16, 32, 240],
            );
            add(
                &mut f,
                Shape::Asset {
                    key: key.into(),
                    origin: [x, y],
                    scale: 1.,
                },
                c,
            );
            for (j, ch) in text.chars().enumerate() {
                add(
                    &mut f,
                    Shape::Asset {
                        key: ch.to_string(),
                        origin: [x + 142. + j as f64 * 17., y],
                        scale: 1.,
                    },
                    INK,
                )
            }
        }
        if let Some((n, table, v, r, high)) = picture {
            let side = (h as usize * 16 / 25).max(1);
            let mut magnitude = Vec::with_capacity(side * side);
            let mut filtered = Vec::with_capacity(side * side);
            let gray = |l| [l, l, l, 255];
            let radius = r * side as f64 / n as f64;
            for y in 0..side {
                for x in 0..side {
                    let (i, j) = (x * n / side, y * n / side);
                    let a = table[((j + n / 2) % n) * n + (i + n / 2) % n].gray;
                    let b = v[j * n + i].re + if high { 0.5 } else { 0. };
                    let circle = ((x as f64 - side as f64 / 2.).hypot(y as f64 - side as f64 / 2.)
                        - radius)
                        .abs()
                        < 1.;
                    magnitude.push(if circle { GOLD } else { gray(a) });
                    filtered.push(gray((b.clamp(0., 1.) * 255.).round() as u8));
                }
            }
            let a = Image::rgba([side, side], magnitude)?;
            let b = Image::rgba([side, side], filtered)?;
            let at = |x: u32| {
                [
                    (x as i32) - (side / 2) as i32,
                    (h / 2) as i32 - (side / 2) as i32,
                ]
            };
            self.cpu.render_layers(
                &f,
                &[
                    Layer::pixels(f.draws.len(), at(w / 4), &a),
                    Layer::pixels(f.draws.len(), at(w * 3 / 4), &b),
                ],
                w,
                h,
                buf,
            )?;
        } else {
            self.cpu.render_layers(&f, &[], w, h, buf)?;
        }
        Ok(values)
    }
}
fn add(f: &mut FrameScene, shape: Shape, color: Color) {
    f.draws.push(Draw {
        id: VisualInstanceId {
            math_id: String::new(),
            instance_path: String::new(),
        },
        layer: 0,
        shape,
        color,
        opacity: 1.,
        semantic: String::new(),
        screen_offset: [0.; 2],
        camera_origin: None,
    })
}
fn line(f: &mut FrameScene, a: Point, b: Point, c: Color, width: f64) {
    add(f, Shape::Line { a, b, width }, c)
}
fn poly(f: &mut FrameScene, points: Vec<Point>, c: Color, width: f64) {
    add(
        f,
        Shape::Polyline {
            points,
            width,
            closed: false,
            fill: false,
        },
        c,
    )
}
fn dot(f: &mut FrameScene, center: Point, radius: f64, c: Color) {
    add(f, Shape::Circle { center, radius }, c)
}
fn ring(f: &mut FrameScene, [x, y]: Point, r: f64, c: Color) {
    let n = (PI * libm::sqrt(r / 0.4)).ceil().clamp(12., 2048.) as usize;
    poly(
        f,
        (0..=n)
            .map(|i| {
                let (s, b) = libm::sincos(i as f64 * TAU / n as f64);
                [x + b * r, y + s * r]
            })
            .collect(),
        c,
        1.8,
    )
}
