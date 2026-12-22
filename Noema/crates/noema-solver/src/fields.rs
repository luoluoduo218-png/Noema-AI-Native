//! Deterministic, presentation-only field geometry. Tensor identities are handled
//! by the semantic compiler. Images use the field's Euclidean coordinate chart.
use crate::geometry::project;
use noema_ir::{Diagnostic, Point, Rect, Result, SemanticScene, Value};
use noema_math::FieldKernel;
use std::borrow::Cow;
use std::collections::BTreeMap;

pub use noema_ir::VIEW_RADIUS;
use noema_ir::{sample_contours, ContourLevel, ContourProgram};

pub struct Plot {
    kernel: FieldKernel,
    static_contours: Option<Vec<ContourLevel>>,
}

pub fn lower(scene: &SemanticScene) -> Result<BTreeMap<String, Plot>> {
    let mut plots = BTreeMap::new();
    for (id, binding) in &scene.world {
        let Value::Field {
            variables,
            expression,
            parameters,
        } = &binding.value
        else {
            continue;
        };
        if variables.len() != 2 {
            continue;
        }
        let kernel = FieldKernel::new(variables, expression, parameters).map_err(|message| {
            Diagnostic::error("E_FIELD", "Pass1_Math", format!("{id}: {message}"))
        })?;
        let dynamic = parameters.keys().any(|parameter| {
            matches!(
                scene.world.get(parameter).map(|e| &e.value),
                Some(Value::Parameter(_))
            )
        });
        plots.insert(
            id.clone(),
            Plot {
                static_contours: (!dynamic)
                    .then(|| sample_contours::<25>(&kernel, &BTreeMap::new(), None)),
                kernel,
            },
        );
    }
    Ok(plots)
}

pub fn views(
    scene: &SemanticScene,
    plots: &BTreeMap<String, Plot>,
) -> Result<BTreeMap<String, ContourProgram>> {
    let mut views = BTreeMap::new();
    for (id, entity) in &scene.world {
        let Value::ContourView { field, levels, .. } = &entity.value else {
            continue;
        };
        let plot = plots.get(field).ok_or_else(|| {
            Diagnostic::error(
                "E_FIELD_VIEW",
                "Pass1_Math",
                format!("unknown two-coordinate field '{field}'"),
            )
        })?;
        let program = if plot.static_contours.is_some() {
            let contours = sample_contours::<49>(&plot.kernel, &BTreeMap::new(), levels.as_deref());
            ContourProgram::Static { contours }
        } else {
            ContourProgram::Dynamic {
                kernel: plot.kernel.clone(),
                levels: levels.clone(),
            }
        };
        views.insert(id.clone(), program);
    }
    Ok(views)
}

pub fn level_color(scene: &SemanticScene, i: usize) -> noema_ir::Color {
    // A categorical key stays identical across panels when their fixed levels agree.
    const DARK: [[u8; 3]; 8] = [
        [114, 196, 255],
        [255, 175, 106],
        [133, 225, 180],
        [221, 160, 247],
        [251, 222, 111],
        [248, 142, 165],
        [118, 225, 230],
        [192, 196, 250],
    ];
    const LIGHT: [[u8; 3]; 8] = [
        [28, 92, 155],
        [154, 72, 0],
        [0, 109, 74],
        [116, 60, 151],
        [125, 91, 0],
        [166, 50, 90],
        [0, 103, 116],
        [76, 81, 153],
    ];
    let colors = if scene.theme.contains("light") || scene.theme.contains("paper") {
        LIGHT
    } else {
        DARK
    };
    let [r, g, b] = colors[i];
    [r, g, b, 255]
}

pub struct Warp<'a> {
    pub field: &'a str,
    pub strength: f64,
    pub ghost: bool,
}

pub fn warp(id: &str) -> Option<Warp<'_>> {
    let body = id.strip_prefix("grid_2d(warped_by:")?.strip_suffix(')')?;
    let (spec, ghost) = body.split_once(";ghost:")?;
    let (strength, field) = spec.split_once('*')?;
    Some(Warp {
        field,
        strength: strength.parse().ok()?,
        ghost: ghost == "true",
    })
}

impl Plot {
    pub fn contours(&self, parameters: &BTreeMap<String, f64>) -> Cow<'_, [ContourLevel]> {
        match &self.static_contours {
            Some(paths) => Cow::Borrowed(paths),
            None => Cow::Owned(sample_contours::<25>(&self.kernel, parameters, None)),
        }
    }

    pub fn warped_line(
        &self,
        a: Point,
        b: Point,
        strength: f64,
        parameters: &BTreeMap<String, f64>,
    ) -> Vec<Vec<Point>> {
        let mut output = Vec::new();
        let mut path = Vec::new();
        for step in 0..=24 {
            let u = step as f64 / 24.;
            let p: Point = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * u);
            let Ok(g) = self.kernel.gradient_with(&p, parameters) else {
                if path.len() > 1 {
                    output.push(std::mem::take(&mut path));
                } else {
                    path.clear();
                }
                continue;
            };
            let amount = -0.42 * strength / (1. + libm::hypot(g[0], g[1]));
            path.push(std::array::from_fn(|i| p[i] + amount * g[i]));
        }
        if path.len() > 1 {
            output.push(path);
        }
        output
    }
}

pub use noema_ir::clip_polygon;

pub fn screen_paths(
    points: &[Point],
    origin: Point,
    pose: [f64; 3],
    bounds: Rect,
) -> Vec<Vec<Point>> {
    let projected: Vec<_> = points
        .iter()
        .map(|&point| project(point, origin, pose))
        .collect();
    noema_ir::clip_polyline(&projected, bounds)
}
