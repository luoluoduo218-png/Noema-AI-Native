//! Native project components. One immutable model provides pixels and numeric probes.
mod fit;
mod stage;
use noema_ir::{Asset, Color, Draw, FrameScene, Point, Shape, VisualInstanceId};
use noema_math::{spectral::*, Complex as C};
use noema_render::{CpuRenderer, Image, Layer, RendererBackend};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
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
    Parametric(Box<stage::Patch>),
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
    Parametric(std::sync::Arc<stage::Stage>),
    Orbit(Vec<[f64; 3]>, bool, OnceLock<Vec<C>>),
    Chain {
        outline: Vec<C>,
        coeff: Vec<(i64, C)>,
        traces: BTreeMap<usize, OnceLock<R<Vec<C>>>>,
        errors: Vec<OnceLock<f64>>,
        counts: Vec<usize>,
        zoom: f64,
        full: bool,
    },
    Image {
        n: usize,
        spectrum: Vec<C>,
        table: Vec<SpectrumSample>,
        inverse: OnceLock<R<Box<Fft2Plan>>>,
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
impl Data {
    // The same list controls shaping, raster assets and visible readouts.
    fn readouts(&self) -> &'static [(&'static str, &'static str)] {
        match self {
            Data::Parametric(_) => &[],
            Data::Chain { .. } => &[("components", "圆数"), ("rms", "均方根误差")],
            Data::Orbit(..) => &[("re", "实部"), ("im", "虚部")],
            Data::Field { .. } => &[("max", "峰值")],
            Data::Image { .. } => &[("radius", "半径"), ("rms", "均方根误差")],
        }
    }
}
pub struct Native {
    data: Data,
    assets: BTreeMap<String, Asset>,
    cpu: OnceLock<CpuRenderer>,
    // A projection includes the accent, so its lifetime is exactly one shot.
    projection: std::sync::OnceLock<R<Box<stage::Projection>>>,
    accent: Color,
    text_accent: Color,
    pub(super) repair: serde_json::Value,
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
fn signal(terms: &[[f64; 3]], t: f64) -> C {
    terms
        .iter()
        .map(|[a, k, p]| C::cis(TAU * k * t + p).scale(*a))
        .reduce(|a, b| a + b)
        .unwrap()
}
// Width limits are shared with the painter. Measure fitted glyph height rather
// than guessing readability from a character count or preview resolution.
fn text_scale(key: &str, width: f64, stage: bool) -> f64 {
    let (limit, size): (f64, f64) = match (stage, key) {
        (true, "title") => (450., 1.34),
        (true, "equation") => (436., 1.),
        (true, "caption") => (1436., 1.),
        (true, "label") => (345., 0.93),
        (true, "u" | "v" | "x" | "y" | "z" | "rho" | "value") => (78., 1.),
        (true, _) => (22., 1.12),
        (false, "label") => return 1.,
        _ => (1490., 1.),
    };
    size.min(limit / width)
}

impl Native {
    fn cpu(&self) -> &CpuRenderer {
        self.cpu
            .get_or_init(|| CpuRenderer::from_assets(&self.assets))
    }
    pub fn label_frame(&self, duration: f64, clock: noema_ir::FrameClock) -> R<Option<usize>> {
        if !self.assets.contains_key("label") {
            return Ok(None);
        }
        if matches!(&self.data, Data::Parametric(_) | Data::Image { .. }) {
            return Ok(Some(0));
        }
        let k = ((duration * clock.fps as f64 * 0.5).round() as usize).min(clock.frames - 1);
        if !Self::label_visible(clock.time(k).unwrap() / duration) {
            return Err("label has no visible export frame, extend the chapter".into());
        }
        Ok(Some(k))
    }
    pub fn label_visible(q: f64) -> bool {
        let g = (q.min(1. - q) * 12.).clamp(0., 1.);
        g * g * (3. - 2. * g) > 1. / 1.3
    }
    pub fn review(
        &self,
        seconds: f64,
        clock: noema_ir::FrameClock,
        width: u32,
    ) -> Vec<serde_json::Value> {
        use serde_json::json;
        let mut notes = Vec::new();
        let stage = matches!(&self.data, Data::Parametric(_));
        for field in ["title", "caption", "label", "equation"] {
            if let Some(a) = self.assets.get(field) {
                let height = a.height * text_scale(field, a.width, stage);
                let pixels = height * width as f64 / 1600.;
                if height < 18. || pixels < 9. {
                    notes.push(json!({"code":"small_text","field":field,"height_vu":(height*10.).round()/10.,"output_px":(pixels*10.).round()/10.,"thumbnail_px":(height*2.5).round()/10.}));
                }
            }
        }
        if self.uses_accent_text() {
            let ratio =
                noema_math_layout::color::contrast(self.text_accent, fit::background(stage));
            if ratio < 4.5 {
                notes.push(json!({"code":"low_contrast","field":"accent","estimated_ratio":(ratio*100.).round()/100.}));
            }
        }
        match &self.data {
            Data::Orbit(terms, unit, _) => {
                let rate = terms
                    .iter()
                    .filter(|t| t[0] != 0.)
                    .map(|t| t[1].abs())
                    .fold(0., f64::max);
                let step = rate / (seconds * clock.fps as f64);
                if step >= 0.5 {
                    notes.push(json!({"code":"motion_alias","field":if *unit{"turns"}else{"terms"},"cycles_per_frame":(step*1000.).round()/1000.}));
                }
            }
            Data::Chain { counts, .. } if counts.len() > clock.frames => {
                notes.push(
                    json!({"code":"unseen_stages","stages":counts.len(),"frames":clock.frames}),
                );
            }
            _ => {}
        }
        notes
    }
    pub(super) fn mesh_plan(&self) -> Option<serde_json::Value> {
        if let Data::Parametric(stage) = &self.data {
            stage.mesh_plan()
        } else {
            None
        }
    }
    pub(super) fn repair_section(&mut self, component: &Component, q: f64) -> R<()> {
        if !self.repair["section_mesh"].is_null() {
            return Err(stage::DRIFT.into());
        }
        let (Data::Parametric(base), Component::Parametric(p)) = (&self.data, component) else {
            return Err(stage::DRIFT.into());
        };
        let next = stage::cached(p, Some(base), None)?;
        next.verify_sample(q)?;
        self.data = Data::Parametric(next);
        self.projection.take();
        self.repair["section_mesh"] = serde_json::json!(true);
        Ok(())
    }
    pub(super) fn section_drift(message: &str) -> bool {
        message == stage::DRIFT
    }
    pub fn check_sweep(
        &self,
        clock: noema_ir::FrameClock,
        seconds: f64,
        shown: &[usize],
    ) -> Result<(), (usize, String)> {
        if let Data::Parametric(stage) = &self.data {
            stage.check_sweep(clock, seconds, shown)?;
        }
        Ok(())
    }
    pub fn camera_plan(&self) -> Option<serde_json::Value> {
        match &self.data {
            Data::Parametric(stage) => stage.camera_plan(),
            _ => None,
        }
    }
    fn uses_accent_text(&self) -> bool {
        matches!(
            &self.data,
            Data::Orbit(..) | Data::Image { .. } | Data::Chain { .. }
        ) || self.assets.contains_key("equation")
    }
    pub fn new(
        c: &Component,
        title: &str,
        caption: &str,
        label: &str,
        accent: Color,
        auto: bool,
        report: &serde_json::Value,
    ) -> R<Self> {
        let data = match c {
            Component::Parametric(p) => {
                Data::Parametric(stage::cached(p, None, report.get("mesh_plan"))?)
            }
            Component::Rotation { turns, phase } => {
                let t = turns.unwrap_or(1.);
                let p = phase.unwrap_or(0.);
                if t.abs() > 64. || p.abs() > 1e6 {
                    return Err("invalid rotation".into());
                }
                Data::Orbit(vec![[1., t, p]], true, OnceLock::new())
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
                Data::Orbit(terms.clone(), false, OnceLock::new())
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
                    traces.entry(count).or_default();
                }
                Data::Chain {
                    errors: vec![OnceLock::new(); counts.len()],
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
                    inverse: OnceLock::new(),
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
        let stage = matches!(c, Component::Parametric(_));
        let mut repair = serde_json::Value::Null;
        let mut assets = BTreeMap::new();
        for (k, text, size) in [
            ("title", title, 43.),
            ("caption", caption, 35.),
            ("label", label, 28.),
        ] {
            if text.is_empty() {
                continue;
            }
            assets.insert(
                k.to_string(),
                fit::text(
                    k,
                    text,
                    size,
                    stage,
                    auto,
                    &mut repair,
                    report["repair"]["text_fit"][k]["lines"].as_u64(),
                )?,
            );
        }
        if let Component::Parametric(p) = c {
            if let Some(eq) = &p.equation {
                let eq = fit::equation(eq, auto, &mut repair)?;
                let a = noema_math_layout::layout_math(eq, 36.)?;
                if a.width > 760. || a.height > 112. {
                    return Err("shorten the parametric equation".into());
                }
                assets.insert("equation".to_owned(), a);
            }
            let symbol = p.symbol.as_deref().unwrap_or("f");
            if symbol.len() != 1 || !symbol.as_bytes()[0].is_ascii_alphabetic() {
                return Err("use one letter for the scalar symbol".into());
            }
            let Data::Parametric(surface) = &data else {
                unreachable!()
            };
            for key in surface.readouts() {
                let name = if key == "value" { symbol } else { key };
                assets.insert(
                    key.into(),
                    noema_math_layout::layout_math(&format!("{name} ="), 30.)?,
                );
            }
        }
        for &(key, text) in data.readouts() {
            assets.insert(key.into(), noema_math_layout::layout_text(text, 25.)?);
        }
        // Share the fixed digit cells across all chapters.
        static CELLS: std::sync::OnceLock<R<BTreeMap<String, Asset>>> = std::sync::OnceLock::new();
        let cells = CELLS
            .get_or_init(|| {
                let mut assets = BTreeMap::new();
                // Fixed cells avoid layout jitter when a sign or digit changes.
                for ch in "0123456789+-.e".chars() {
                    let key = ch.to_string();
                    assets.insert(key.clone(), noema_math_layout::layout_text(&key, 25.)?);
                }
                Ok(assets)
            })
            .as_ref()
            .map_err(Clone::clone)?;
        assets.extend(cells.clone());
        let mut model = Self {
            data,
            assets,
            cpu: OnceLock::new(),
            projection: Default::default(),
            accent,
            text_accent: accent,
            repair,
        };
        if auto && model.uses_accent_text() {
            model.text_accent = fit::ink(accent, stage, &mut model.repair);
        }
        Ok(model)
    }
    /// Per-worker allowance for the dynamic model and raster workspace.
    /// Project assets, codec and allocator high-water marks are separate.
    pub fn scratch_bytes(&self, h: u32) -> usize {
        match &self.data {
            Data::Parametric(stage) => stage.scratch(),
            Data::Field { n, .. } => n * n * 192,
            Data::Image { n, .. } => {
                n * n * size_of::<C>()
                    + (h as usize * 16 / 25).max(1) * size_of::<usize>()
                    + 8 * n * size_of::<C>()
            }
            Data::Chain { outline, .. } => outline.len() * size_of::<C>() * 3,
            Data::Orbit(..) => 0,
        }
    }
    pub fn measure(&self, q: f64) -> R<BTreeMap<String, f64>> {
        self.sample::<false>(q, None)
    }
    pub fn render(&self, q: f64, w: u32, h: u32, buf: &mut [u8]) -> R<BTreeMap<String, f64>> {
        self.sample::<false>(q, Some((w, h, buf)))
    }
    pub fn proof(&self, q: f64, w: u32, h: u32, buf: &mut [u8]) -> R<()> {
        self.sample::<true>(q, Some((w, h, buf))).map(|_| ())
    }
    fn audit_draws(&self, f: &FrameScene, q: f64) -> R<()> {
        for name in ["title", "caption", "label", "equation"] {
            let Some(asset) = self.assets.get(name) else {
                continue;
            };
            if name == "label"
                && !matches!(self.data, Data::Image { .. } | Data::Parametric(_))
                && !Self::label_visible(q)
            {
                continue;
            }
            if asset.width <= 0.
                || asset.height <= 0.
                || !asset.parts.iter().any(|part| !part.path.is_empty())
            {
                return Err(format!("declared {name} has no visible glyphs"));
            }
            let present = f.draws.iter().rev().any(|d| {
                if let Shape::Asset {
                    key,
                    origin: [x, y],
                    scale,
                } = &d.shape
                {
                    key == name
                        && *scale > 0.
                        && d.opacity > 0.
                        && d.color[3] > 0
                        && *x >= -1e-6
                        && *y >= -1e-6
                        && x + scale * asset.width <= 1600.000001
                        && y + scale * asset.height <= 900.000001
                } else {
                    false
                }
            });
            if !present {
                return Err(format!(
                    "declared {name} missing or outside the visible canvas"
                ));
            }
        }
        Ok(())
    }
    // Both paths evaluate the very same model. Only the painter needs a
    // viewport, transformed geometry and inverse image transform.
    fn sample<const AUDIT: bool>(
        &self,
        q: f64,
        output: Option<(u32, u32, &mut [u8])>,
    ) -> R<BTreeMap<String, f64>> {
        if !(0.0..=1.).contains(&q) {
            return Err("invalid component time".into());
        }
        let metrics_only = output.is_none();
        let (w, h, buf) = output.unwrap_or((0, 0, &mut []));
        if !metrics_only
            && (w == 0 || h == 0 || w < h * 4 / 3 || buf.len() != w as usize * h as usize * 4)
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
            Data::Parametric(stage) => {
                let m = stage.measure(q)?;
                if !metrics_only {
                    stage.render::<AUDIT>(self, q, w, h, buf, &m)?;
                }
                return Ok(m);
            }
            Data::Orbit(terms, unit, curve) => {
                let z = signal(terms, q);
                values.insert("re".into(), z.re);
                values.insert("im".into(), z.im);
                if metrics_only {
                    return Ok(values);
                }
                let amp = terms.iter().map(|t| t[0].abs()).sum::<f64>().max(1e-12);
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
                let curve = curve.get_or_init(|| {
                    let samples = (terms.iter().map(|t| t[1].abs()).fold(0., f64::max) * 20.)
                        .clamp(600., 40960.) as usize;
                    (0..=samples)
                        .map(|i| signal(terms, i as f64 / samples as f64))
                        .collect()
                });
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
                errors,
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
                values.insert("components".into(), n as f64);
                // This tail is fixed throughout a pass. Preserve the exact
                // sum order and skip counts not reached by the current probe.
                let error = errors[index].get_or_init(|| {
                    libm::sqrt(
                        coeff[n + 1..]
                            .iter()
                            .map(|v| v.1.magnitude().powi(2))
                            .sum::<f64>(),
                    )
                });
                values.insert("rms".into(), *error);
                values.insert("re".into(), z[n].re);
                values.insert("im".into(), z[n].im);
                if metrics_only {
                    return Ok(values);
                }
                let k = 1. + (zoom - 1.) * libm::sin(PI * t).powi(6);
                let pos = |v: C| {
                    let b = v.scale(k) + z[n].scale(1. - k);
                    [800. + 327. * b.re, 450. - 327. * b.im]
                };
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
                        .get_or_init(|| trace(&coeff[..=n], outline.len()))
                        .as_ref()
                        .map_err(Clone::clone)?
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
                let mut v = (!metrics_only).then(|| spectrum.clone());
                let mut error = 0.;
                for (i, sample) in table.iter().enumerate() {
                    if (sample.radius <= r) == *high {
                        error += sample.power;
                        if let Some(v) = &mut v {
                            v[i] = v[i].scale(0.);
                        }
                    }
                }
                values.insert("rms".into(), libm::sqrt(error) / spectrum.len() as f64);
                values.insert("radius".into(), r);
                let Some(mut v) = v else { return Ok(values) };
                inverse
                    .get_or_init(|| Fft2Plan::new([*n, *n], true).map(Box::new))
                    .as_ref()
                    .map_err(Clone::clone)?
                    .apply(&mut v)?;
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
                if metrics_only {
                    return Ok(values);
                }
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
                let scale = text_scale(k, a.width, false);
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
        // A whole-image label describes the pair. It has no point target.
        // Keep the title band and both pixel planes clear.
        if picture.is_some() {
            if let Some(a) = self.assets.get("label") {
                add(
                    &mut f,
                    Shape::Asset {
                        key: "label".into(),
                        origin: [800. - a.width / 2., 128. - a.height / 2.],
                        scale: 1.,
                    },
                    GOLD,
                );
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
        // Isolate text from the data viewport and from the opposite leader lane.
        for (i, &(key, _)) in self.data.readouts().iter().enumerate() {
            let c = match key {
                "re" => BLUE,
                "im" | "rms" => self.text_accent,
                _ => GOLD,
            };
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
        if AUDIT {
            self.audit_draws(&f, q)?;
        }
        self.cpu().render_frame(&f, w, h, buf)?;
        if let Some((n, table, v, r, high)) = picture {
            // Both panels are the last, fully opaque pixel layers. Write them
            // in place instead of allocating and alpha-scanning two full images.
            let side = (h as usize * 16 / 25).max(1);
            let indices: Vec<_> = (0..side).map(|x| x * n / side).collect();
            let radius = r * side as f64 / n as f64;
            let center = side as f64 * 0.5;
            let bias = if high { 0.5 } else { 0. };
            let top = h as usize / 2 - side / 2;
            let left = w as usize / 4 - side / 2;
            let right = w as usize * 3 / 4 - side / 2;
            let gray = |l| [l, l, l, 255];
            let pixels = buf.as_chunks_mut::<4>().0;
            for (y, &j) in indices.iter().enumerate() {
                let row = (top + y) * w as usize;
                let spectrum = ((j + n / 2) % n) * n;
                let dy = y as f64 - center;
                for (x, &i) in indices.iter().enumerate() {
                    let dx = x as f64 - center;
                    // Exclude pixels far from the ring. At its edges retain
                    // exactly the same hypot and strict one-pixel predicate.
                    let near = (dx * dx + dy * dy - radius * radius).abs() <= 2. * radius + 2.;
                    pixels[row + left + x] = if near && (dx.hypot(dy) - radius).abs() < 1. {
                        GOLD
                    } else {
                        gray(table[spectrum + (i + n / 2) % n].gray)
                    };
                    let b = v[j * n + i].re + bias;
                    pixels[row + right + x] = gray((b.clamp(0., 1.) * 255.).round() as u8);
                }
            }
        }
        Ok(values)
    }
}
fn add(f: &mut FrameScene, shape: Shape, color: Color) {
    f.draws.push(draw(shape, color));
}
fn draw(shape: Shape, color: Color) -> Draw {
    Draw {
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
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn spectrum_rings_and_pixels_match_reference_at_odd_and_even_sizes() {
        for high in [false, true] {
            let spec = json!({"kind":"image","grid":16,"pixels":{"expr":"0.5+0.4*x*y"},"radius":[0,16],"high_pass":high});
            let model = Native::new(
                &serde_json::from_value(spec).unwrap(),
                "",
                "",
                "",
                GOLD,
                false,
                &serde_json::Value::Null,
            )
            .unwrap();
            let Data::Image {
                spectrum, table, ..
            } = &model.data
            else {
                unreachable!()
            };
            for (w, h) in [(320usize, 180usize), (325, 182)] {
                let side = h * 16 / 25;
                for radius in [0., 1., 4., 8., 15.] {
                    let mut dst = vec![0; w * h * 4];
                    model
                        .render(radius / 16., w as u32, h as u32, &mut dst)
                        .unwrap();
                    let mut v = spectrum.clone();
                    for (sample, z) in table.iter().zip(&mut v) {
                        if (sample.radius <= radius) == high {
                            *z = z.scale(0.);
                        }
                    }
                    fft2(&mut v, 16, true).unwrap();
                    let gray = |g| [g, g, g, 255];
                    for y in 0..side {
                        for x in 0..side {
                            let (i, j) = (x * 16 / side, y * 16 / side);
                            let at = |center: usize| {
                                let k = ((h / 2 - side / 2 + y) * w + center - side / 2 + x) * 4;
                                &dst[k..k + 4]
                            };
                            let d =
                                (x as f64 - side as f64 / 2.).hypot(y as f64 - side as f64 / 2.);
                            let a = table[((j + 8) % 16) * 16 + (i + 8) % 16].gray;
                            let b = v[j * 16 + i].re + if high { 0.5 } else { 0. };
                            assert_eq!(
                                at(w / 4),
                                if (d - radius * side as f64 / 16.).abs() < 1. {
                                    GOLD
                                } else {
                                    gray(a)
                                }
                            );
                            assert_eq!(at(w * 3 / 4), gray((b.clamp(0., 1.) * 255.).round() as u8));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn probes_equal_the_rendered_model() {
        for spec in [
            json!({"kind":"parametric","xyz":["u","v","u*v"],"u":[-1,1],"v":[0,2],"grid":17}),
            json!({"kind":"signal","terms":[[1,2,0],[0.4,-3,1]]}),
            json!({"kind":"epicycles","svg":"M 0 0 L 1 0 L 1 1 Z","samples":64,"counts":[1,3]}),
            json!({"kind":"image","grid":16,"pixels":{"expr":"0.4+0.2*x*y"},"radius":[0,7]}),
            json!({"kind":"heat","grid":25,"modes":[[1,2,0.5]],"alpha":0.2,"until":1}),
            json!({"kind":"surface","grid":25,"heights":{"expr":"x*y"}}),
        ] {
            let model = Native::new(
                &serde_json::from_value(spec).unwrap(),
                "",
                "",
                "",
                GOLD,
                false,
                &serde_json::Value::Null,
            )
            .unwrap();
            model.measure(0.36).unwrap();
            assert!(model.cpu.get().is_none() && model.projection.get().is_none());
            match &model.data {
                Data::Chain { traces, .. } => assert!(traces.values().all(|v| v.get().is_none())),
                Data::Image { inverse, .. } => assert!(inverse.get().is_none()),
                Data::Orbit(_, _, curve) => assert!(curve.get().is_none()),
                _ => {}
            }
            let mut pixels = vec![0; 320 * 180 * 4];
            for t in [0., 0.36, 0.81, 1.] {
                assert_eq!(
                    model.measure(t).unwrap(),
                    model.render(t, 320, 180, &mut pixels).unwrap()
                );
            }
        }
    }
}
