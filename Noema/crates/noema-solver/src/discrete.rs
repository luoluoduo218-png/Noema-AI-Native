//! Deterministic panel layouts for discrete recipes.

use crate::{
    assets::Assets, draw, geometry::centre, palette, panels::Panel, parameters::Tracks, Frame,
};
use noema_ir::{
    Color, Diagnostic, DiscreteRecipe, PointerBinding, Rect, Result, SemanticScene, Shape, Value,
};
use std::collections::BTreeMap;

pub(super) fn bindings(
    scene: &SemanticScene,
    parameters: &Tracks,
) -> Result<BTreeMap<String, PointerBinding>> {
    let mut bindings = BTreeMap::new();
    for item in scene
        .beats
        .iter()
        .flat_map(|beat| beat.slots.values().flatten())
    {
        let id = item.strip_prefix("!index_of:").unwrap_or(item);
        if bindings.contains_key(id) {
            continue;
        }
        let Some(Value::Discrete(DiscreteRecipe::Pointer { array, index })) =
            scene.world.get(id).map(|e| &e.value)
        else {
            continue;
        };
        let Some(Value::Discrete(DiscreteRecipe::Array { rows })) =
            scene.world.get(array).map(|e| &e.value)
        else {
            return Err(invalid_index(id, "target is not an array"));
        };
        let binding = PointerBinding {
            index: index.expression.clone(),
            columns: rows.first().map_or(0, Vec::len),
            cells: rows.iter().map(Vec::len).sum(),
        };
        if !binding.valid(parameters) {
            return Err(invalid_index(
                id,
                format!(
                    "index and sweep endpoints must be within 0..{}",
                    binding.cells
                ),
            ));
        }
        bindings.insert(id.to_owned(), binding);
    }
    Ok(bindings)
}

pub(super) fn draw_panel(
    scene: &SemanticScene,
    panel: &Panel,
    assets: &mut Assets,
    frame: &mut Frame,
) -> Result<()> {
    let mut diagrams = Vec::new();
    let mut pointers: BTreeMap<&str, Vec<Pointer<'_>>> = BTreeMap::new();
    for id in &panel.items {
        let Some(entity) = scene.world.get(id) else {
            continue;
        };
        match &entity.value {
            Value::Discrete(DiscreteRecipe::Pointer { array, .. }) => {
                if !panel.items.contains(array) {
                    return Err(Diagnostic::error(
                        "E_DISCRETE_PANEL",
                        "Pass4_SpatialLayout",
                        format!(
                            "pointer '{id}' requires array '{array}' in slot '{}'",
                            panel.name
                        ),
                    ));
                }
                let accent = if entity.role == "primary" {
                    "contrast"
                } else {
                    &entity.role
                };
                pointers.entry(array).or_default().push(Pointer {
                    id,
                    color: palette(scene, accent),
                });
            }
            Value::Discrete(recipe) => diagrams.push((id, recipe, palette(scene, &entity.role))),
            _ => {}
        }
    }
    if diagrams.is_empty() {
        return Ok(());
    }
    let columns = libm::ceil(libm::sqrt(diagrams.len() as f64)) as usize;
    let rows = diagrams.len().div_ceil(columns);
    let [x, y, width, height] = panel.rect;
    let inset = 18.;
    let width = (width - inset) / columns as f64;
    let height = (height - inset) / rows as f64;
    let mut occurrences = BTreeMap::new();
    for (i, (id, recipe, color)) in diagrams.into_iter().enumerate() {
        let repetition = occurrences.entry(id).or_insert(0);
        let area = [
            x + inset + (i % columns) as f64 * width,
            y + inset + (i / columns) as f64 * height,
            width - inset,
            height - inset,
        ];
        if area[2].min(area[3]) < 52. {
            return Err(Diagnostic::error(
                "E_PEDAGOGICAL_OVERLOAD",
                "Pass4_SpatialLayout",
                format!("discrete diagram '{id}' needs a larger slot"),
            ));
        }
        let path = format!("view:{}/{id}/{repetition}", panel.name);
        let mut diagram = Diagram {
            id,
            path,
            area,
            color,
            text: palette(scene, "text"),
            assets,
            frame,
        };
        match recipe {
            DiscreteRecipe::Array { rows } => {
                diagram.array(rows, pointers.get(id.as_str()).map_or(&[], Vec::as_slice))?
            }
            DiscreteRecipe::Graph { nodes, edges } => {
                diagram.graph(nodes, edges, palette(scene, "panel"))?
            }
            DiscreteRecipe::Pointer { .. } => unreachable!(),
        }
        *repetition += 1;
    }
    Ok(())
}

struct Pointer<'a> {
    id: &'a str,
    color: Color,
}

fn invalid_index(id: &str, problem: impl std::fmt::Display) -> Diagnostic {
    Diagnostic::error(
        "E_DISCRETE_INDEX",
        "Pass4_SpatialLayout",
        format!("pointer '{id}': {problem}"),
    )
}

struct Diagram<'a> {
    id: &'a str,
    path: String,
    area: Rect,
    color: Color,
    text: Color,
    assets: &'a mut Assets,
    frame: &'a mut Frame,
}

impl Diagram<'_> {
    fn push(&mut self, suffix: &str, layer: i32, semantic: &str, shape: Shape, color: Color) {
        let d = draw(
            self.id,
            &format!("{}/{suffix}", self.path),
            layer,
            semantic,
            shape,
            color,
            None,
        );
        self.frame.insert(d.id.clone(), d);
    }

    fn label(&mut self, suffix: &str, label: &str, area: Rect) -> Result<()> {
        let (key, size) = self.assets.shape(label, 36., false)?;
        let scale = (area[2] / size[0].max(1.))
            .min(area[3] / size[1].max(1.))
            .min(1.);
        let [cx, cy] = centre(area);
        self.push(
            suffix,
            12,
            "discrete_label",
            Shape::Asset {
                key,
                origin: [cx - size[0] * scale / 2., cy - size[1] * scale / 2.],
                scale,
            },
            self.text,
        );
        Ok(())
    }

    fn array(&mut self, rows: &[Vec<f64>], pointers: &[Pointer<'_>]) -> Result<()> {
        let columns = rows.first().map_or(0, Vec::len);
        if columns == 0 || rows.iter().any(|row| row.len() != columns) {
            return Err(Diagnostic::error(
                "E_DISCRETE_ARRAY",
                "Pass4_SpatialLayout",
                "expected a nonempty rectangular array",
            ));
        }
        let width = (self.area[2] / columns as f64).min(116.);
        let height = (self.area[3] / rows.len() as f64).min(86.);
        let [cx, cy] = centre(self.area);
        let origin = [
            cx - columns as f64 * width / 2.,
            cy - rows.len() as f64 * height / 2.,
        ];
        for (index, &number) in rows.iter().flatten().enumerate() {
            let x = origin[0] + (index % columns) as f64 * width;
            let y = origin[1] + (index / columns) as f64 * height;
            let cell = format!("cell:{index}");
            let rect = [x + 2., y + 2., width - 4., height - 4.];
            if rect[2].min(rect[3]) < 11. {
                return Err(Diagnostic::error(
                    "E_PEDAGOGICAL_OVERLOAD",
                    "Pass4_SpatialLayout",
                    format!("array '{}' needs a larger slot for its cells", self.id),
                ));
            }
            self.push(&cell, 8, "array_cell", outline(rect, 2.), self.color);
            let regular = number.to_string();
            let scientific = format!("{number:e}");
            let label = if regular.len() <= scientific.len() {
                &regular
            } else {
                &scientific
            };
            self.label(
                &format!("{cell}/label"),
                label,
                [x + 5., y + height * 0.24, width - 10., height * 0.60],
            )?;
        }
        for pointer in pointers {
            let d = draw(
                pointer.id,
                &format!("{}/pointer:{}", self.path, pointer.id),
                10,
                "index_pointer",
                Shape::Rect {
                    rect: [origin[0], origin[1], width, height],
                    radius: 0.,
                },
                pointer.color,
                None,
            );
            self.frame.insert(d.id.clone(), d);
        }
        Ok(())
    }

    fn graph(&mut self, nodes: &[String], edges: &[[usize; 2]], background: Color) -> Result<()> {
        let c = centre(self.area);
        let count = nodes.len();
        let clearance = self.area[2].min(self.area[3]) / 2.;
        let orbit = clearance * 0.73;
        let separation = 2. * orbit * libm::sin(std::f64::consts::PI / count.max(2) as f64);
        let available = if count == 1 {
            clearance
        } else {
            (clearance - orbit).min(separation * 0.45)
        };
        let radius = available.min(if count < 6 { 70. } else { 48. });
        let phase = if count == 2 {
            std::f64::consts::PI
        } else {
            -std::f64::consts::FRAC_PI_2
        };
        let points: Vec<_> = (0..count)
            .map(|i| {
                if count == 1 {
                    return c;
                }
                let a = phase + i as f64 * std::f64::consts::TAU / count as f64;
                [c[0] + orbit * libm::cos(a), c[1] + orbit * libm::sin(a)]
            })
            .collect();
        for &[i, j] in edges {
            let (Some(&a), Some(&b)) = (points.get(i), points.get(j)) else {
                return Err(Diagnostic::error(
                    "E_DISCRETE_GRAPH",
                    "Pass4_SpatialLayout",
                    "edge references an unknown node",
                ));
            };
            let length = libm::hypot(b[0] - a[0], b[1] - a[1]);
            if length <= 2. * radius {
                continue;
            }
            let trim = (radius + 0.5) / length;
            let a_trim = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * trim);
            let b_trim = std::array::from_fn(|k| b[k] - (b[k] - a[k]) * trim);
            self.push(
                &format!("edge:{i}-{j}"),
                6,
                "graph_edge",
                Shape::Line {
                    a: a_trim,
                    b: b_trim,
                    width: 2.5,
                },
                self.color,
            );
        }
        for (i, (&p, label)) in points.iter().zip(nodes).enumerate() {
            let key = format!("node:{i}");
            self.push(
                &key,
                8,
                "graph_node",
                Shape::Circle { center: p, radius },
                self.color,
            );
            self.push(
                &format!("{key}/face"),
                9,
                "graph_node",
                Shape::Circle {
                    center: p,
                    radius: radius - 2.,
                },
                background,
            );
            let half = radius * 0.62;
            self.label(
                &format!("{key}/label"),
                label,
                [p[0] - half, p[1] - half, 2. * half, 2. * half],
            )?;
        }
        Ok(())
    }
}

fn outline([x, y, width, height]: Rect, stroke: f64) -> Shape {
    Shape::Polyline {
        points: vec![
            [x, y],
            [x + width, y],
            [x + width, y + height],
            [x, y + height],
        ],
        width: stroke,
        closed: true,
        fill: false,
    }
}
