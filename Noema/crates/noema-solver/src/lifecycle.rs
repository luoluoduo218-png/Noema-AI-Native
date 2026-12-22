use crate::{geometry, panels::Panel, world, Frame};
use noema_ir::{Beat, CanvasCarryover, Diagnostic, Draw, Point, SemanticScene, Shape, Value};
use serde_json::json;
use std::collections::BTreeSet;

pub fn data_geometry(draw: &Draw) -> bool {
    matches!(
        draw.semantic.as_str(),
        "vector"
            | "arrowhead"
            | "mesh"
            | "curve"
            | "point"
            | "contour_basis"
            | "field"
            | "trace"
            | "array_cell"
            | "index_pointer"
            | "graph_edge"
            | "graph_node"
    )
}

pub fn transient(draw: &Draw) -> bool {
    draw.id.instance_path.contains("/annotation/")
}

pub fn view_name(draw: &Draw) -> Option<&str> {
    draw.id
        .instance_path
        .strip_prefix("view:")?
        .split_once('/')
        .map(|(view, _)| view)
}

fn foreground(draw: &Draw) -> Option<&str> {
    if transient(draw) {
        return None;
    }
    if data_geometry(draw) || draw.id.instance_path.ends_with("/symbolic") {
        return Some(&draw.id.math_id);
    }
    if draw.semantic == "formula" {
        return draw
            .id
            .instance_path
            .split_once("/eq:")?
            .1
            .rsplit_once("/glyph:")
            .map(|(id, _)| id);
    }
    None
}

fn visible(draw: &Draw) -> bool {
    draw.opacity > 0. && draw.color[3] > 0
}

pub fn mass_exit(
    previous: &Beat,
    next: &Beat,
    last: &Frame,
    current: &Frame,
) -> Option<Diagnostic> {
    if next.canvas_carryover.is_some()
        || previous.phrasing.eq_ignore_ascii_case("settle")
        || next.phrasing.eq_ignore_ascii_case("settle")
    {
        return None;
    }
    let before: BTreeSet<_> = last
        .values()
        .filter(|d| visible(d))
        .filter_map(foreground)
        .collect();
    let after: BTreeSet<_> = current.values().filter_map(foreground).collect();
    let exits: Vec<_> = before.difference(&after).copied().collect();
    if exits.len() < 2 || exits.len() <= before.len() / 2 {
        return None;
    }
    let mut warning = Diagnostic::error(
        "W_IMPLICIT_MASS_EXIT",
        "Pass4_SpatialLayout",
        format!(
            "{} of {} foreground entities exit between '{}' and '{}'.",
            exits.len(),
            before.len(),
            previous.id,
            next.id
        ),
    );
    warning.severity = "Warning".into();
    warning.beat_id = Some(next.id.clone());
    warning
        .metrics
        .insert("previous_beat".into(), json!(previous.id));
    warning
        .metrics
        .insert("foreground_count".into(), json!(before.len()));
    warning
        .metrics
        .insert("exit_count".into(), json!(exits.len()));
    warning.metrics.insert("exiting_ids".into(), json!(exits));
    warning.suggestions.push(
        "Carry shared geometry into the next stage or declare canvas_carryover for the transition."
            .into(),
    );
    Some(warning)
}

fn points(shape: &mut Shape, mut visit: impl FnMut(&mut Point)) {
    match shape {
        Shape::Line { a, b, .. } => {
            visit(a);
            visit(b);
        }
        Shape::Polyline { points, .. } => points.iter_mut().for_each(visit),
        Shape::Mesh { vertices, .. }
        | Shape::Grid { vertices, .. }
        | Shape::LitMesh { vertices, .. }
        | Shape::SurfaceCurve {
            points: vertices, ..
        } => {
            for vertex in vertices {
                let mut p = [vertex[0], vertex[1]];
                visit(&mut p);
                vertex[..2].copy_from_slice(&p);
            }
        }
        Shape::Circle { center, .. } => visit(center),
        _ => {}
    }
}

pub fn backdrop(
    scene: &SemanticScene,
    beat: &Beat,
    panels: &[Panel],
    last: &Frame,
    pose: [f64; 3],
    motion: &noema_ir::MotionPlan,
    parameters: &crate::parameters::Tracks,
    time: f64,
) -> Frame {
    if beat.canvas_carryover != Some(CanvasCarryover::BackdropDim)
        || panels.iter().flat_map(|p| &p.items).any(|id| {
            match scene.world.get(id).map(|e| &e.value) {
                Some(Value::Symbolic { .. }) => false,
                Some(Value::Discrete(_)) => true,
                _ => world::geometry(scene, id),
            }
        })
    {
        return Frame::new();
    }
    let Some(panel) = panels
        .iter()
        .max_by(|a, b| (a.rect[2] * a.rect[3]).total_cmp(&(b.rect[2] * b.rect[3])))
    else {
        return Frame::new();
    };
    let mut draws: Vec<_> = last
        .values()
        .filter(|d| {
            visible(d)
                && (data_geometry(d) || matches!(d.semantic.as_str(), "backdrop" | "panel"))
                && !transient(d)
        })
        .cloned()
        .collect();
    noema_ir::arrange_pointers(&mut draws, &motion.pointers, parameters, time);
    for draw in &mut draws {
        let origin = draw.camera_origin.take();
        let offset = std::mem::take(&mut draw.screen_offset);
        points(&mut draw.shape, |p| {
            if let Some(origin) = origin {
                *p = geometry::project(*p, origin, pose);
            }
            for axis in 0..2 {
                p[axis] += offset[axis];
            }
        });
    }
    noema_ir::expand_contours(
        &mut draws,
        &motion.contours,
        parameters,
        time,
        &Default::default(),
    );
    draws.retain(|d| d.semantic != "panel");
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for draw in &mut draws {
        points(&mut draw.shape, |p| {
            for axis in 0..2 {
                lo[axis] = lo[axis].min(p[axis]);
                hi[axis] = hi[axis].max(p[axis]);
            }
        });
    }
    if !lo.iter().chain(&hi).all(|v| v.is_finite()) {
        return Frame::new();
    }
    let center = geometry::centre(panel.rect);
    let original: Point = std::array::from_fn(|axis| (lo[axis] + hi[axis]) / 2.);
    let scale = (0..2)
        .map(|axis| 0.60 * panel.rect[axis + 2] / (hi[axis] - lo[axis]).max(24.))
        .fold(1., f64::min);
    draws
        .into_iter()
        .map(|mut draw| {
            points(&mut draw.shape, |p| {
                *p = std::array::from_fn(|axis| center[axis] + (p[axis] - original[axis]) * scale);
            });
            match &mut draw.shape {
                Shape::Line { width, .. }
                | Shape::Polyline { width, .. }
                | Shape::SurfaceCurve { width, .. } => *width *= scale,
                Shape::Circle { radius, .. } => *radius *= scale,
                _ => {}
            }
            if draw.semantic != "backdrop" {
                draw.id.instance_path = format!("backdrop/{}", draw.id.instance_path);
            }
            draw.semantic = "backdrop".into();
            draw.layer = -4;
            draw.opacity = draw.opacity.min(0.14);
            (draw.id.clone(), draw)
        })
        .collect()
}
