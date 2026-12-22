//! Author-requested readability checks on the settled view of a quantitative plot.
use noema_ir::{draw_bounds, eval, Diagnostic, ReadAxis, ResolvedScene, SemanticScene, Shape};
use serde_json::json;

pub fn hints(scene: &SemanticScene, ir: &ResolvedScene) -> Vec<Diagnostic> {
    let mut hints = Vec::new();
    for (beat, timing) in scene.beats.iter().zip(&ir.beats) {
        let Some(subject) = &beat.subject else {
            continue;
        };
        let (axis, name) = match subject.axis {
            ReadAxis::X => (0, "x"),
            ReadAxis::Y => (1, "y"),
        };
        let time = timing.end.next_down();
        let frame = eval(ir, time);
        for panel in &frame.draws {
            let Some(view) = panel.id.instance_path.strip_prefix("panel:") else {
                continue;
            };
            let Shape::Rect { rect, .. } = panel.shape else {
                continue;
            };
            let mut low = f64::INFINITY;
            let mut high = f64::NEG_INFINITY;
            for draw in &frame.draws {
                if draw.id.math_id != subject.entity
                    || draw.opacity <= 0.
                    || draw.color[3] == 0
                    || draw.semantic == "contour_swatch"
                    || crate::lifecycle::view_name(draw) != Some(view)
                    || matches!(draw.shape, Shape::Asset { .. })
                {
                    continue;
                }
                let r = draw_bounds(ir, draw);
                low = low.min(r[axis]);
                high = high.max(r[axis] + r[axis + 2]);
            }
            if low > high {
                continue;
            }
            let fraction = (high.min(rect[axis] + rect[axis + 2]) - low.max(rect[axis])).max(0.)
                / rect[axis + 2];
            if fraction >= 0.12 {
                continue;
            }
            let mut hint = Diagnostic::error("W_SMALL_SUBJECT", "Pass4_SpatialLayout", format!("'{}' spans {:.1}% of panel '{}' along {} at {:.2}s. For a detailed reading, narrow the axes or add a close view. A shared comparison scale can be intentional.", subject.entity, fraction*100.,view,name,time));
            hint.severity = "Warning".into();
            hint.beat_id = Some(beat.id.clone());
            hint.metrics = [
                ("subject".into(), json!(subject.entity)),
                ("panel".into(), json!(view)),
                ("axis".into(), json!(name)),
                ("fraction".into(), json!(fraction)),
                ("sample_time".into(), json!(time)),
            ]
            .into();
            hints.push(hint);
        }
    }
    hints
}
