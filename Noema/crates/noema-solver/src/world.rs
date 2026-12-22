use crate::assets::Assets;
use crate::geometry::{CameraView, Extent};
use crate::panels::Panel;
use noema_ir::{Action, Beat, CueTime, Diagnostic, Point, Result, SemanticScene, Value};

pub use noema_math::Matrix2 as Matrix;
pub fn matrix(scene: &SemanticScene, id: &str) -> Result<Matrix> {
    let name = id.trim().trim_start_matches('@');
    if let Some(Value::Matrix(a)) = scene.world.get(name).map(|e| &e.value) {
        if a.len() == 2 && a.iter().all(|v| v.len() == 2) {
            return Ok(Matrix([[a[0][0], a[0][1]], [a[1][0], a[1][1]]]));
        }
    }
    Err(Diagnostic::error(
        "E_TRANSFORM_MATRIX",
        "Pass3_Camera",
        format!("Transform requires a 2×2 matrix named '{name}'."),
    ))
}
pub fn grid(item: &str) -> bool {
    item == "grid_2d" || item.starts_with("grid_2d(")
}
pub fn geometry(scene: &SemanticScene, item: &str) -> bool {
    grid(item)
        || matches!(
            scene.world.get(item).map(|e| &e.value),
            Some(
                Value::Vector(_)
                    | Value::Polyline(_)
                    | Value::Mesh { .. }
                    | Value::SurfaceCurve(_)
                    | Value::Procedural { .. }
                    | Value::Field { .. }
                    | Value::ContourView { .. }
                    | Value::Geometry(_)
                    | Value::CurveBundle(_)
                    | Value::Region { .. }
                    | Value::Symbolic { rank: [0, 1], .. }
            )
        )
}
pub fn project3(v: &[f64]) -> Point {
    if v.len() >= 3 {
        [
            (v[0] - v[2]) * 0.8660254037844386,
            v[1] + (v[0] + v[2]) * 0.35,
        ]
    } else {
        [
            v.first().copied().unwrap_or(0.),
            v.get(1).copied().unwrap_or(0.),
        ]
    }
}
pub fn points(value: &Value) -> Vec<Point> {
    match value {
        Value::Vector(v) => vec![[0.; 2], project3(v)],
        Value::Polyline(p) => p.clone(),
        Value::Mesh { vertices, .. } => vertices.iter().map(|p| project3(p)).collect(),
        Value::SurfaceCurve(vertices) => vertices.iter().map(|p| project3(p)).collect(),
        Value::ContourView { .. } | Value::Field { .. } => {
            if matches!(value, Value::Field { variables, .. } if variables.len() != 2) {
                return vec![];
            }
            let r = crate::fields::VIEW_RADIUS;
            vec![[-r, -r], [r, r]]
        }
        Value::CurveBundle(paths) => paths.iter().flatten().copied().collect(),
        Value::Region { center, extent, .. } => vec![
            [center[0] - extent, center[1] - extent],
            [center[0] + extent, center[1] + extent],
        ],
        Value::Procedural { envelope: r, .. } => vec![
            [r[0], r[1]],
            [r[0] + r[2], r[1]],
            [r[0], r[1] + r[3]],
            [r[0] + r[2], r[1] + r[3]],
        ],
        _ => vec![],
    }
}
pub fn amount(time: f64, window: &CueTime) -> f64 {
    noema_ir::cue_progress(time, window.start, window.end)
}
pub fn matches(a: &Action, item: &str) -> bool {
    a.targets.iter().any(|s| s == item || grid(item) && grid(s))
}
pub fn transform(
    scene: &SemanticScene,
    beat: &Beat,
    times: &[CueTime],
    t: f64,
    item: &str,
) -> Result<Matrix> {
    let mut current = Matrix::I;
    if let Some(id) = item.strip_prefix("grid_2d(transformed:") {
        current = matrix(scene, id.trim_end_matches(')'))?;
    }
    for (cue, w) in beat.cues.iter().zip(times) {
        for a in &cue.actions {
            if a.kind == "transform" && matches(a, item) {
                let by = a.by.as_ref().ok_or_else(|| {
                    Diagnostic::error(
                        "E_TRANSFORM_MATRIX",
                        "Pass3_Camera",
                        "Missing transform matrix.",
                    )
                })?;
                current = matrix(scene, by)?
                    .from_identity(amount(t, w))
                    .multiply(current);
            }
        }
    }
    Ok(current)
}
pub fn panel_transform(
    scene: &SemanticScene,
    beat: &Beat,
    times: &[CueTime],
    t: f64,
    item: &str,
    panel: &Panel,
) -> Result<Matrix> {
    if matches!(
        scene.world.get(item).map(|e| &e.value),
        Some(Value::Vector(_))
    ) && !beat
        .cues
        .iter()
        .flat_map(|c| &c.actions)
        .any(|a| a.kind == "transform" && matches(a, item))
    {
        if let Some(lattice) = panel.items.iter().find(|s| grid(s)) {
            return transform(scene, beat, times, t, lattice);
        }
    }
    transform(scene, beat, times, t, item)
}
/// Generate clipped lattice lines. Infinite lines are represented parametrically
/// so shearing never allows a grid segment to leak into the derivation column.
pub fn lattice(center: Point, half: Point, m: Matrix) -> Vec<(String, Point, Point, bool, f64)> {
    let step = libm::pow(
        10.,
        libm::floor(libm::log10((half[0].max(half[1]) / 3.).max(1e-12))),
    );
    let units = half[0].max(half[1]) / step;
    let step = step
        * if units > 9. {
            5.
        } else if units > 5. {
            2.
        } else {
            1.
        };
    let [[a, b], [c, d]] = m.0;
    let det = a * d - b * c;
    let mut out = Vec::new();
    // Choose lattice indices from the inverse projections of all viewport corners.
    let inv = if det.abs() > 1e-12 {
        Some(Matrix([[d / det, -b / det], [-c / det, a / det]]))
    } else {
        None
    };
    for axis in 0..2 {
        let mut low = -8.;
        let mut high = 8.;
        if let Some(inverse) = inv {
            low = f64::INFINITY;
            high = f64::NEG_INFINITY;
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    let p = inverse.apply([center[0] + half[0] * x, center[1] + half[1] * y]);
                    low = low.min(p[axis] / step);
                    high = high.max(p[axis] / step);
                }
            }
        }
        // Very fine compressed lattice lines are decimated deterministically.
        let stride = ((high - low) / 40.).ceil().max(1.) as i64;
        let start = (low.floor() as i64).div_euclid(stride);
        let stop = (high.ceil() as i64).div_euclid(stride);
        for k in start..=stop.min(start.saturating_add(44)) {
            let index = k.saturating_mul(stride);
            let mut p = [0.; 2];
            p[axis] = index as f64 * step;
            let p = m.apply(p);
            let mut unit = [0.; 2];
            unit[1 - axis] = 1.;
            let tangent = m.apply(unit);
            let mut lo = f64::NEG_INFINITY;
            let mut hi = f64::INFINITY;
            for j in 0..2 {
                if tangent[j].abs() < 1e-12 {
                    if (p[j] - center[j]).abs() > half[j] {
                        lo = 1.;
                        hi = 0.;
                        break;
                    }
                } else {
                    let t = (center[j] - half[j] - p[j]) / tangent[j];
                    let s = (center[j] + half[j] - p[j]) / tangent[j];
                    lo = lo.max(t.min(s));
                    hi = hi.min(t.max(s));
                }
            }
            if lo <= hi && lo.is_finite() && hi.is_finite() {
                out.push((
                    format!("{axis}/{index}"),
                    [p[0] + lo * tangent[0], p[1] + lo * tangent[1]],
                    [p[0] + hi * tangent[0], p[1] + hi * tangent[1]],
                    index == 0,
                    1.,
                ));
            }
        }
    }
    out
}
#[derive(Clone, Copy)]
struct Bounds {
    lo: Point,
    hi: Point,
}

impl Bounds {
    fn empty() -> Self {
        Self {
            lo: [f64::INFINITY; 2],
            hi: [f64::NEG_INFINITY; 2],
        }
    }

    fn include(&mut self, point: Point) {
        for (axis, coordinate) in point.into_iter().enumerate() {
            self.lo[axis] = self.lo[axis].min(coordinate);
            self.hi[axis] = self.hi[axis].max(coordinate);
        }
    }

    fn valid(self) -> bool {
        self.lo[0].is_finite() && self.lo[1].is_finite()
    }

    fn padded(self) -> (Point, Point) {
        let longest = (self.hi[0] - self.lo[0])
            .max(self.hi[1] - self.lo[1])
            .max(0.125);
        (
            std::array::from_fn(|axis| (self.lo[axis] + self.hi[axis]) * 0.5),
            std::array::from_fn(|axis| {
                ((self.hi[axis] - self.lo[axis]) * 0.5).max(longest * 0.16) * 1.22
            }),
        )
    }

    fn view(self, mut extents: Vec<Extent>, available: Point) -> CameraView {
        let (center, half) = self.padded();
        extents.extend([-1., 1.].map(|sign| {
            Extent::point(
                std::array::from_fn(|axis| center[axis] + sign * half[axis]),
                5.,
            )
        }));
        CameraView { extents, available }
    }
}

const DEFAULT_BOUNDS: Bounds = Bounds {
    lo: [-1.; 2],
    hi: [1.; 2],
};

#[derive(Clone)]
pub struct Domain {
    pub foreground: Vec<CameraView>,
    pub fallback: Vec<CameraView>,
    pub center: Point,
    pub half: Point,
}

pub fn ambient(entity: &noema_ir::Entity) -> bool {
    matches!(entity.role.as_str(), "ambient" | "background")
}

pub fn domain(
    scene: &SemanticScene,
    beat: &Beat,
    panels: &[Panel],
    times: &[CueTime],
    samples: &[f64],
    sampler: &crate::primitives::Sampler,
    parameters: &crate::parameters::Tracks,
    assets: &mut Assets,
    targets: Option<&[String]>,
) -> Result<Domain> {
    let mut foreground = Vec::new();
    let mut fallback = Vec::new();
    let mut overall = [Bounds::empty(); 2];
    let actions = || beat.cues.iter().flat_map(|cue| &cue.actions);
    let has_sweep = actions().any(|action| matches!(action.kind.as_str(), "sweep" | "sweep_log"));
    for panel in panels {
        let available = std::array::from_fn(|axis| (panel.rect[axis + 2] - 76.).max(0.));
        let mut boxes = [Bounds::empty(); 2];
        let mut labels = [Vec::new(), Vec::new()];
        let mut has_grid = false;
        for id in &panel.items {
            if targets.is_some_and(|targets| !targets.contains(id)) {
                continue;
            }
            if grid(id) {
                has_grid = true;
                continue;
            }
            let Some(entity) = scene.world.get(id) else {
                continue;
            };
            // Infinite reference spans are drawn against the viewport.
            if id.starts_with("span_line(") {
                continue;
            }
            let group = usize::from(targets.is_none() && ambient(entity));
            let static_points = points(&entity.value);
            let vector = matches!(entity.value, Value::Vector(_));
            let changing = has_sweep && matches!(entity.value, Value::Geometry(_))
                || actions().any(|action| {
                    action.kind == "transform"
                        && (matches(action, id)
                            || vector
                                && panel
                                    .items
                                    .iter()
                                    .any(|item| grid(item) && matches(action, item)))
                });
            let mut tips = Bounds::empty();
            for &t in if changing { samples } else { &samples[..1] } {
                let matrix = panel_transform(scene, beat, times, t, id, panel)?;
                let generated;
                let points = if let Value::Geometry(recipe) = &entity.value {
                    generated = sampler
                        .sample(recipe, parameters, t)?
                        .into_iter()
                        .flat_map(|stroke| stroke.points)
                        .collect::<Vec<_>>();
                    &generated
                } else {
                    &static_points
                };
                for &point in points {
                    boxes[group].include(matrix.apply(point));
                }
                if vector {
                    tips.include(matrix.apply(points[1]));
                }
            }
            if tips.valid() {
                let (_, size) = assets.shape(id, 30., true)?;
                labels[group].push((tips, size));
            }
        }
        for (group, bounds) in boxes.into_iter().enumerate() {
            if !bounds.valid() {
                continue;
            }
            overall[group].include(bounds.lo);
            overall[group].include(bounds.hi);
            let (center, _) = bounds.padded();
            let mut extents = Vec::new();
            for (tips, size) in &labels[group] {
                let mut lo = Extent::point(tips.lo, 5.);
                let mut hi = Extent::point(tips.hi, 5.);
                for axis in 0..2 {
                    if tips.lo[axis] < center[axis] {
                        lo.minus[axis] = size[axis] + 12.;
                    }
                    if tips.hi[axis] >= center[axis] {
                        hi.plus[axis] = size[axis] + 12.;
                    }
                }
                extents.extend([lo, hi]);
            }
            let view = bounds.view(extents, available);
            if group == 0 {
                foreground.push(view);
            } else {
                fallback.push(view);
            }
        }
        if has_grid && boxes.iter().all(|bounds| !bounds.valid()) && targets.is_none() {
            fallback.push(DEFAULT_BOUNDS.view(Vec::new(), available));
        }
    }
    let bounds = overall
        .into_iter()
        .find(|bounds| bounds.valid())
        .unwrap_or(DEFAULT_BOUNDS);
    let (center, half) = bounds.padded();
    Ok(Domain {
        foreground,
        fallback,
        center,
        half,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotation_midpoint_invertible() {
        let m = Matrix([[-1., 0.], [0., -1.]]).from_identity(0.5);
        let p = m.apply([1., 0.]);
        assert!(p[0].abs() < 1e-10 && p[1].abs() > 0.99);
    }
    #[test]
    fn sheared_grid_in_bounds() {
        for (_, a, b, _, _) in lattice([0., 0.], [2., 1.], Matrix([[4., 1.], [2., 3.]])) {
            for p in [a, b] {
                assert!(p[0].abs() < 2.000001 && p[1].abs() < 1.000001);
            }
        }
    }
}
