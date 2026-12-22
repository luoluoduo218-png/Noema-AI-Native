use noema_ir::{eval, Draw, Shape};
use std::collections::BTreeMap;

fn scene(constructor: &str, transform: bool) -> String {
    let action = if transform {
        "transform(@axis, by:@turn)"
    } else {
        ""
    };
    let ty = if constructor.starts_with("axes_2d") {
        "axes"
    } else {
        "number_line"
    };
    format!(
        r#"dsl_version="0.2" scene "Ticks" {{
        world {{ mat turn = [[0,-1],[1,0]] {ty} axis = {constructor} }}
        beat view {{ slot.canvas: [axis] cue show {{ {action} }} }}
    }}"#
    )
}

fn labels(draws: &[Draw]) -> Vec<&Draw> {
    draws
        .iter()
        .filter(|draw| draw.semantic == "axis_tick_label")
        .collect()
}

#[test]
fn numeric_labels_are_opt_in_and_validate_the_option() {
    for constructor in [
        "number_line([-2,2])",
        "axes_2d(x:[-1,1], y:[-1,1], labels:false)",
    ] {
        let parsed = noema_dsl::parse(&scene(constructor, false)).unwrap();
        let ir = noema_solver::solve(&parsed, &BTreeMap::new()).unwrap();
        assert!(labels(&eval(&ir, 0.).draws).is_empty());
    }
    for invalid in ["1", "yes", "true false"] {
        assert!(noema_dsl::parse(&scene(
            &format!("number_line(range:[0,2], labels:{invalid})"),
            false
        ))
        .is_err());
    }
}

#[test]
fn dense_axes_use_legible_labels_inside_the_panel_and_share_the_origin() {
    let parsed = noema_dsl::parse(&scene(
        "axes_2d(x:[-6,6], y:[-4,4], step:0.1, labels:true)",
        false,
    ))
    .unwrap();
    let ir = noema_solver::solve(&parsed, &BTreeMap::new()).unwrap();
    let frame = eval(&ir, 0.);
    let ticks = labels(&frame.draws);
    assert!((5..150).contains(&ticks.len()), "{}", ticks.len());
    assert_eq!(
        ticks
            .iter()
            .filter(|d| d.id.instance_path.ends_with("/0"))
            .count(),
        1
    );
    let bounds = frame
        .draws
        .iter()
        .find_map(|d| match d.shape {
            Shape::Rect { rect, .. } if d.semantic == "panel" => Some(rect),
            _ => None,
        })
        .unwrap();
    let mut boxes = Vec::new();
    for d in ticks {
        let Shape::Asset {
            key,
            origin: [x, y],
            scale,
        } = &d.shape
        else {
            panic!()
        };
        let asset = &ir.assets[key];
        let rect = [*x, *y, asset.width * scale, asset.height * scale];
        assert!(noema_solver::geometry::inside(rect, bounds));
        assert!(boxes
            .iter()
            .all(|other| !noema_solver::geometry::intersects(*other, rect, 2.)));
        boxes.push(rect);
    }
}

#[test]
fn number_line_labels_follow_rotated_ticks_and_keep_text_upright() {
    let parsed =
        noema_dsl::parse(&scene("number_line([-2,2], step:1, labels:true)", true)).unwrap();
    let ir = noema_solver::solve(&parsed, &BTreeMap::new()).unwrap();
    for fraction in [0., 0.317, 1.] {
        let frame = eval(&ir, ir.duration * fraction);
        let ticks = labels(&frame.draws);
        for v in [-1, 1] {
            let suffix = format!("/x/{v}");
            let tick = ticks
                .iter()
                .find(|d| d.id.instance_path.ends_with(&suffix))
                .unwrap();
            let Shape::Asset { key, origin, scale } = &tick.shape else {
                panic!()
            };
            let asset = &ir.assets[key];
            let stroke_suffix = format!("/stroke/{}/0", v + 3);
            let points = frame
                .draws
                .iter()
                .find_map(|d| match &d.shape {
                    Shape::Polyline { points, .. }
                        if d.id.instance_path.ends_with(&stroke_suffix) =>
                    {
                        Some(points)
                    }
                    _ => None,
                })
                .unwrap();
            let label = [
                origin[0] + asset.width * scale / 2.,
                origin[1] + asset.height * scale / 2.,
            ];
            let mark = [
                (points[0][0] + points[1][0]) / 2.,
                (points[0][1] + points[1][1]) / 2.,
            ];
            let dist = (label[0] - mark[0]).hypot(label[1] - mark[1]);
            assert!((6. ..38.).contains(&dist), "{fraction}: {v}: {dist}");
        }
    }
}
