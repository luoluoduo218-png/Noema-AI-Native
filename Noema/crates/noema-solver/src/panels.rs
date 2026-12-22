use noema_ir::{Beat, Diagnostic, Point, Rect, Result, SemanticScene, Value};
#[cfg(test)]
use std::collections::BTreeMap;
use taffy::prelude::{length, AvailableSpace, FlexDirection, NodeId, Size, Style, TaffyTree};

#[derive(Clone, Debug)]
pub struct Panel {
    pub name: String,
    pub items: Vec<String>,
    pub rect: Rect,
}

pub fn split_discrete(scene: &SemanticScene, panels: Vec<Panel>) -> Vec<Panel> {
    let mut result = Vec::new();
    for mut panel in panels {
        let (diagrams, other): (Vec<_>, Vec<_>) = panel.items.into_iter().partition(|id| {
            matches!(
                scene.world.get(id).map(|entity| &entity.value),
                Some(Value::Discrete(_))
            )
        });
        if diagrams.is_empty() || other.is_empty() {
            panel.items = if diagrams.is_empty() { other } else { diagrams };
            result.push(panel);
            continue;
        }
        let [x, y, width, height] = panel.rect;
        let gap = 18.;
        let upper = (height - gap) * 0.55;
        let lower = Panel {
            name: format!("{}.discrete", panel.name),
            items: diagrams,
            rect: [x, y + upper + gap, width, height - upper - gap],
        };
        panel.items = other;
        panel.rect[3] = upper;
        result.extend([panel, lower]);
    }
    result
}
fn layout_error(msg: impl ToString) -> Diagnostic {
    Diagnostic::error("E_TEMPLATE", "Pass4_SpatialLayout", msg.to_string())
}
fn group(
    tree: &mut TaffyTree,
    children: &[NodeId],
    weights: &[f64],
    vertical: bool,
    gap: f32,
) -> Result<NodeId> {
    for (i, &node) in children.iter().enumerate() {
        let mut style = tree.style(node).map_err(layout_error)?.clone();
        style.flex_grow = weights.get(i).copied().unwrap_or(1.) as f32;
        style.flex_basis = length(0_f32);
        tree.set_style(node, style).map_err(layout_error)?;
    }
    tree.new_with_children(
        Style {
            flex_direction: if vertical {
                FlexDirection::Column
            } else {
                FlexDirection::Row
            },
            gap: Size {
                width: length(gap),
                height: length(gap),
            },
            ..Default::default()
        },
        children,
    )
    .map_err(layout_error)
}
fn priority(template: &str, name: &str) -> usize {
    let order: &[&str] = match template {
        "split_canvas_derivation" => &["canvas", "visual", "geometry", "derivation", "formula"],
        "before_after_dual" => &["before", "after"],
        "top_formula_bottom_visual" => &[
            "theorem", "formula", "banner", "top", "visual", "canvas", "bottom",
        ],
        "side_by_side_matrix_geo" => &["matrix", "algebra", "geometry", "geo", "canvas"],
        "zoom_inspector" => &["main", "canvas", "inspector", "detail"],
        "proof_ladder" => &["proof", "steps", "derivation", "notes", "margin"],
        "input_machine_output" => &["input", "machine", "operator", "output"],
        "title_thesis_card" => &["title", "thesis"],
        _ => &["canvas", "gallery"],
    };
    order.iter().position(|s| *s == name).unwrap_or(32)
}
pub fn layout(beat: &Beat, viewport: Point) -> Result<Vec<Panel>> {
    let (vertical, defaults): (bool, &[f64]) = match beat.template.as_str() {
        "full_canvas_stage" => (true, &[1.]),
        "split_canvas_derivation" => (false, &[0.65, 0.35]),
        "before_after_dual" => (false, &[1., 1.]),
        "top_formula_bottom_visual" => (true, &[0.27, 0.73]),
        "side_by_side_matrix_geo" => (false, &[0.42, 0.58]),
        "zoom_inspector" => (false, &[0.7, 0.3]),
        "proof_ladder" => (false, &[0.72, 0.28]),
        "input_machine_output" => (false, &[1., 0.8, 1.]),
        "grid_gallery" => (false, &[1., 1., 1., 1.]),
        "title_thesis_card" => (true, &[0.40, 0.60]),
        other => return Err(layout_error(format!("Unknown layout template '{other}'."))),
    };
    let mut slots = beat.slots.clone();
    if beat.template == "grid_gallery" && slots.len() == 1 {
        let (name, items) = slots.pop_first().unwrap();
        if (2..=4).contains(&items.len()) {
            slots = items
                .into_iter()
                .enumerate()
                .map(|(i, s)| (format!("cell{}", i + 1), vec![s]))
                .collect();
        } else {
            slots.insert(name, items);
        }
    }
    if slots.is_empty() {
        slots.insert("stage".into(), Vec::new());
    }
    let mut names: Vec<_> = slots.keys().cloned().collect();
    names.sort_by_key(|k| priority(&beat.template, k));
    if beat
        .weights
        .iter()
        .any(|w| !w.is_finite() || *w <= 0. || *w > f32::MAX as f64)
    {
        return Err(layout_error("Panel weights must be finite and positive."));
    }
    let weights = if beat.weights.is_empty() {
        defaults
    } else {
        &beat.weights
    };
    let mut tree: TaffyTree = TaffyTree::new();
    tree.disable_rounding();
    let mut nodes = Vec::new();
    for _ in &names {
        nodes.push(tree.new_leaf(Style::default()).map_err(layout_error)?);
    }
    let gap = 18.;
    let margin = 24.;
    let has_claim = beat
        .cues
        .iter()
        .flat_map(|cue| &cue.actions)
        .any(|action| action.kind == "claim_caption");
    let caption = if beat.caption.is_empty() && !has_claim {
        0.
    } else {
        110.
    };
    let width = viewport[0] - 2. * margin;
    let height = viewport[1] - 2. * margin - caption;
    if width < 24. || height < 24. {
        return Err(layout_error(
            "Viewport is too small for the template's safe margin.",
        ));
    }
    let root = if beat.template == "grid_gallery" && names.len() >= 4 {
        let mut rows = Vec::new();
        for pair in nodes.chunks(2) {
            rows.push(group(&mut tree, pair, weights, false, gap)?);
        }
        group(&mut tree, &rows, &[], true, gap)?
    } else {
        group(&mut tree, &nodes, weights, vertical, gap)?
    };
    let mut root_style = tree.style(root).map_err(layout_error)?.clone();
    root_style.size = Size {
        width: length(width as f32),
        height: length(height as f32),
    };
    tree.set_style(root, root_style).map_err(layout_error)?;
    tree.compute_layout(
        root,
        Size {
            width: AvailableSpace::Definite(width as f32),
            height: AvailableSpace::Definite(height as f32),
        },
    )
    .map_err(layout_error)?;
    let mut output = Vec::new();
    for (name, node) in names.into_iter().zip(nodes) {
        let l = *tree.layout(node).map_err(layout_error)?;
        let mut rect = [
            margin + l.location.x as f64,
            margin + l.location.y as f64,
            l.size.width as f64,
            l.size.height as f64,
        ];
        let mut parent = tree.parent(node);
        while let Some(p) = parent {
            if p == root {
                break;
            }
            let l = tree.layout(p).map_err(layout_error)?;
            rect[0] += l.location.x as f64;
            rect[1] += l.location.y as f64;
            parent = tree.parent(p);
        }
        output.push(Panel {
            items: slots.remove(&name).unwrap(),
            name,
            rect,
        });
    }
    if beat.template == "zoom_inspector" && output.len() == 2 {
        // Inset viewport occupies the top-right of the stage. The main content's
        // reserved region remains disjoint from the inset and its connector.
        let r = &mut output[1].rect;
        r[1] += 12.;
        r[3] *= 0.46;
    }
    Ok(output)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panels_follow_65_35_and_reserve_caption() {
        let b = Beat {
            id: "b".into(),
            template: "split_canvas_derivation".into(),
            weights: vec![],
            phrasing: "Setup".into(),
            caption: "read".into(),
            slots: BTreeMap::from([("derivation".into(), vec![]), ("canvas".into(), vec![])]),
            cues: vec![],
            transition: None,
            canvas_carryover: None,
            subject: None,
        };
        let p = layout(&b, [1600., 1000.]).unwrap();
        assert!((p[0].rect[2] / p[1].rect[2] - 65. / 35.).abs() < 1e-5);
        assert!(p[1].rect[1] + p[1].rect[3] < 900.);
    }
}
