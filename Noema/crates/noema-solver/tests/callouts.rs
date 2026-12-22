use noema_ir::{
    callout::distance, draw_bounds, eval, Draw, FrameScene, Point, Rect, ResolvedScene, Shape,
};
use noema_solver::geometry::{capsule_sdf, inside, intersects};
use std::collections::BTreeMap;

fn compile(source: &str) -> noema_ir::Result<ResolvedScene> {
    noema_solver::solve(&noema_dsl::parse(source)?, &BTreeMap::new())
}
const EXAMPLE: &str = include_str!("../../../examples/callout.noema");

fn lines(frame: &FrameScene) -> Vec<(&Draw, &[Point])> {
    frame
        .draws
        .iter()
        .filter_map(|d| match &d.shape {
            Shape::Polyline { points, .. } if d.semantic == "callout_leader" => {
                Some((d, points.as_slice()))
            }
            _ => None,
        })
        .collect()
}
fn text(frame: &FrameScene) -> Vec<&Draw> {
    frame
        .draws
        .iter()
        .filter(|d| d.semantic == "callout_text")
        .collect()
}

#[test]
fn reveal_motion_hide_and_random_access_share_the_arrow_tip() {
    let source = EXAMPLE.replace(
        "      }\n    }\n  }",
        "      }\n      cue disappear { hide(@v) }\n    }\n  }",
    );
    let ir = compile(&source).unwrap();
    let reveal = ir.cues[0].end;
    assert!(lines(&eval(&ir, 0.)).is_empty());
    let early = eval(&ir, reveal * 0.2);
    let partial = lines(&early)[0].1;
    assert_eq!(partial[1], partial[2]);
    assert!(distance(partial[0], partial[1]) > 0.);
    assert!(text(&early).is_empty());
    let fading = eval(&ir, reveal * 0.8);
    assert!((0.0..1.0).contains(&text(&fading)[0].opacity));
    let hide = ir.cues[2].start;
    let times = [
        0.37 * reveal,
        (ir.cues[1].end + reveal) * 0.5,
        ir.cues[1].end - 0.013,
        (hide + ir.duration) / 2.,
    ];
    let forward: Vec<_> = times.iter().map(|&t| eval(&ir, t)).collect();
    for (&time, frame) in times.iter().zip(&forward).rev() {
        assert_eq!(frame.draws, eval(&ir, time).draws);
        let points = lines(frame)[0].1;
        let arrow = frame.draws.iter().find(|d| d.semantic == "vector").unwrap();
        let Shape::Line { b, .. } = arrow.shape else {
            panic!()
        };
        assert!(distance(b, points[0]) < 1e-8);
        if time > reveal {
            assert_eq!(points[1][1], points[2][1]);
            assert!((distance(points[1], points[2]) - 18.).abs() < 1e-7);
        }
        if time > hide {
            assert!((arrow.opacity - text(frame)[0].opacity).abs() < 1e-8);
        }
    }
    assert!(lines(&eval(&ir, ir.duration)).is_empty());
}

fn common(world: &str, slots: &str, action: &str) -> String {
    format!(
        r#"dsl_version="0.2" scene "callouts" {{
       world {{ {world} }}
       beat labels (template: before_after_dual) {{
         {slots}
         cue explain {{ {action} }}
       }}
    }}"#
    )
}

#[test]
fn view_selection_parser_and_mesh_diagnostics_identify_the_source() {
    let source = common(
        "point p = [0,0]",
        "slot.before: [p] slot.after: [p]",
        r#"callout(@p,text:"target")"#,
    );
    assert_eq!(compile(&source).unwrap_err().code, "E_CALLOUT_VIEW");
    let selected = source.replace(r#"text:"target""#, r#"text:"target",view:after"#);
    let ir = compile(&selected).unwrap();
    assert_eq!(ir.motion.callouts.values().next().unwrap().view, "after");
    let frame = eval(&ir, ir.duration);
    assert!(lines(&frame)[0]
        .0
        .id
        .instance_path
        .starts_with("view:after/"));
    for bad in [
        "side:back",
        "align:top",
        "side:left,side:right",
        "unknown:field",
        r#"text:"other""#,
    ] {
        assert!(noema_dsl::parse(
            &source.replace(r#"text:"target""#, &format!(r#"text:"target",{bad}"#))
        )
        .is_err());
    }
    let mesh = common(
        "mesh m = triangle_mesh([[0,0,0],[1,0,0],[0,1,0]], [[0,1,2]])",
        "slot.before:[m]",
        r#"callout(@m,text:"face")"#,
    );
    let d = compile(&mesh).unwrap_err();
    assert_eq!(d.code, "E_CALLOUT_TARGET");
    assert_eq!(d.metrics["target"], "m");
    assert_eq!(d.metrics["view"], "before");
}

#[test]
fn four_sides_align_wrapped_rows_and_share_only_the_point_attachment() {
    let mut actions = String::new();
    for (side, align) in [
        ("left", "auto"),
        ("right", "auto"),
        ("top", "auto"),
        ("bottom", "right"),
    ] {
        actions += &format!(
            r#"callout(@p, side:{side}, align:{align}, text:"Compare this marker with the original position of the same point") "#
        );
    }
    let ir = compile(&common("point p = [0,0]", "slot.canvas:[p]", &actions)).unwrap();
    let frame = eval(&ir, ir.duration);
    assert_eq!(ir.motion.callouts.len(), 4);
    assert_eq!(lines(&frame).len(), 4);
    let point = frame.draws.iter().find(|d| d.semantic == "point").unwrap();
    let Shape::Circle { center, radius } = point.shape else {
        panic!()
    };
    let mut all: Vec<Rect> = vec![];
    let mut paths = Vec::new();
    for (id, s) in &ir.motion.callouts {
        let (leader, points) = lines(&frame)
            .into_iter()
            .find(|(d, _)| d.id.instance_path.starts_with(id))
            .unwrap();
        assert!((distance(center, points[0]) - radius).abs() < 1e-8);
        assert!((points[1][1] - points[2][1]).abs() < 1e-8);
        assert!((distance(points[1], points[2]) - 18.).abs() < 1e-8);
        let rows: Vec<_> = text(&frame)
            .into_iter()
            .filter(|d| d.id.instance_path.starts_with(id))
            .map(|d| draw_bounds(&ir, d))
            .collect();
        assert!(rows.len() > 1);
        for &r in &rows {
            assert!(inside(r, s.clip));
            assert!(all.iter().all(|&o| !intersects(o, r, 0.)));
            all.push(r);
        }
        let alignment = |r: Rect| {
            if leader.id.instance_path.contains("/top/") {
                r[0] + r[2] / 2.
            } else if leader.id.instance_path.contains("/right/") {
                r[0]
            } else {
                r[0] + r[2]
            }
        };
        assert!(rows
            .windows(2)
            .all(|w| (alignment(w[0]) - alignment(w[1])).abs() < 1e-7));
        paths.push(points.to_vec());
    }
    for p in &paths {
        for r in &all {
            assert!(p.windows(2).all(|s| capsule_sdf(*r, s[0], s[1], 1.) > 0.));
        }
    }
    for (i, a) in paths.iter().enumerate() {
        for b in &paths[..i] {
            for x in a.windows(2) {
                for y in b.windows(2) {
                    let cross = |a: Point, b: Point, c: Point| {
                        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
                    };
                    assert!(
                        !(cross(x[0], x[1], y[0]) * cross(x[0], x[1], y[1]) < 0.
                            && cross(y[0], y[1], x[0]) * cross(y[0], y[1], x[1]) < 0.)
                    );
                }
            }
        }
    }
}

#[test]
fn closed_field_levels_attach_to_the_outer_contour_and_not_its_hole() {
    let ir = compile(&common(
        "field F(x,y) = x^2+y^2 curve rings = contours(F, levels:[0.25,1])",
        "slot.canvas:[rings]",
        r#"callout(@rings, text:"Outer ring", side:right)"#,
    ))
    .unwrap();
    let frame = eval(&ir, ir.duration);
    let start = lines(&frame)[0].1[0];
    let distance_to = |level: usize| {
        frame
            .draws
            .iter()
            .filter(|d| {
                d.semantic == "field" && d.id.instance_path.contains(&format!("/contour/{level}/"))
            })
            .flat_map(|d| match &d.shape {
                Shape::Polyline { points, .. } => points.windows(2),
                _ => unreachable!(),
            })
            .map(|s| capsule_sdf([start[0], start[1], 0., 0.], s[0], s[1], 0.))
            .fold(f64::INFINITY, f64::min)
    };
    assert!(distance_to(1) < 1e-7);
    assert!(distance_to(0) > 10.);
}

#[test]
fn unplaceable_fixed_side_reports_target_panel_and_time() {
    let source = common(
        "point p = [0,0]",
        "slot.canvas:[p]",
        r#"callout(@p, text:"A narrow panel", side:right)"#,
    )
    .replace(r#"scene "callouts""#, r#"scene "callouts" (aspect: 1:6)"#);
    let d = compile(&source).unwrap_err();
    assert_eq!(d.code, "E_CALLOUT_LAYOUT", "{d:?}");
    assert_eq!(d.metrics["target"], "p");
    assert_eq!(d.metrics["view"], "canvas");
    assert!(d.metrics["time"].as_f64().is_some());
}
