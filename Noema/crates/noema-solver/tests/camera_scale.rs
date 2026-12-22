use noema_ir::{camera_at, eval, ResolvedScene, Shape};
use std::collections::BTreeMap;

fn compile(source: &str) -> ResolvedScene {
    noema_solver::solve(&noema_dsl::parse(source).unwrap(), &BTreeMap::new()).unwrap()
}

fn scale(ir: &ResolvedScene, time: f64) -> f64 {
    libm::exp(camera_at(&ir.camera_track, time)[2])
}

const PHRASES: &str = r#"dsl_version="0.2" scene "phrases" {
  world {
    point o=[0,0]
    curve medium=circle(center:o,radius:2)
    curve slightly_smaller=circle(center:o,radius:1.8)
    curve broad=circle(center:o,radius:8)
    curve detail=circle(center:o,radius:0.4)
    grid lattice=grid_2d()
    vec background_vector=[3,2] @role(ambient)
  }
  beat establish (phrasing: Setup) { slot.canvas:[medium] cue observe {} }
  beat concentrate (phrasing: Reveal) { slot.canvas:[detail] cue look { focus(@detail) } }
  beat compare (phrasing: Settle) {
    slot.canvas:[medium]
    cue compare_views {}
  }
  beat slightly_different (phrasing: Settle) {
    slot.canvas:[slightly_smaller]
    cue check {}
  }
  beat larger (phrasing: Settle) { slot.canvas:[broad] cue inspect {} }
}"#;

#[test]
fn focus_keeps_the_phrase_scale_and_settle_ends_its_influence() {
    let ir = compile(PHRASES);
    let baseline = scale(&ir, 0.);
    let settle = ir.beats[2].end;
    for sample in 0..=60 {
        let time = settle * f64::from(sample) / 60.;
        assert_eq!(scale(&ir, time), baseline, "camera scale at {time}");
    }
    let next = ir.beats[3].end;
    assert_eq!(
        scale(&ir, next),
        baseline,
        "small change uses prior fitted scale"
    );
    let after = next + 0.01;
    assert!(scale(&ir, after) < 0.4 * baseline);
    assert_eq!(scale(&ir, after), scale(&ir, ir.duration));

    let changed = compile(&PHRASES.replace("radius:8", "radius:12"));
    let prefix = |ir: &ResolvedScene| {
        ir.camera_track
            .iter()
            .filter(|key| key.time <= next)
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(prefix(&ir), prefix(&changed));
    let frame = eval(&ir, ir.duration);
    let geometry = frame
        .draws
        .iter()
        .find(|d| d.id.math_id == "broad")
        .unwrap();
    let Shape::Polyline { points, .. } = &geometry.shape else {
        panic!("expected circle outline")
    };
    assert!(points.iter().all(|p| p[1] > 40. && p[1] < 960.));
}

#[test]
fn each_foreground_panel_uses_its_own_safe_rectangle() {
    let ir = compile(
        r#"dsl_version="0.2" scene "panel fit" {
      world {
        point a=[-4,0] point b=[4,0] point o=[0,0]
        curve wide=segment(a,b)
        curve small=circle(center:o,radius:0.5)
      }
      beat views (template:before_after_dual(75%,25%), phrasing:Settle) {
        slot.before:[wide]
        slot.after:[small]
        cue hold {}
      }
    }"#,
    );
    let frame = eval(&ir, ir.duration);
    let shape = &frame
        .draws
        .iter()
        .find(|d| d.id.math_id == "wide")
        .unwrap()
        .shape;
    let Shape::Polyline { points, .. } = shape else {
        panic!("expected segment")
    };
    assert!(points[1][0] - points[0][0] > 900.);
    assert!(points[0][0] > 24. && points[1][0] < 1300.);
}

#[test]
fn an_offscreen_ambient_vector_is_clipped_without_changing_the_fit() {
    let tiny = r#"dsl_version="0.2" scene "ambient frame" {
      world { point o=[0,0] curve detail=circle(center:o,radius:1) vec context=[100,0] @role(ambient) }
      beat views (template:before_after_dual(75%,25%), phrasing:Settle) {
        slot.before:[detail]
        slot.after:[context]
        cue hold {}
      }
    }"#;
    let ir = compile(tiny);
    let baseline = compile(&tiny.replace("slot.after:[context]", "slot.after: eq=(1==1)"));
    assert_eq!(scale(&ir, 0.), scale(&baseline, 0.));
    let frame = eval(&ir, ir.duration);
    let shaft = frame
        .draws
        .iter()
        .find(|d| d.id.math_id == "context" && d.semantic == "vector")
        .unwrap();
    let Shape::Line { a, b, .. } = shaft.shape else {
        panic!("expected vector shaft")
    };
    assert!(a[0] > 1300. && b[0] < ir.viewport[0] - 24.);
    assert!(!frame
        .draws
        .iter()
        .any(|d| d.id.math_id == "context" && d.semantic == "label"));
}

#[test]
fn outgoing_world_draws_keep_their_screen_position_across_a_camera_cut() {
    let ir = compile(
        r#"dsl_version="0.2" scene "crossfade" {
      world { point o=[0,0] vec large=[0,6] curve detail=circle(center:o,radius:0.5) }
      beat overview (phrasing:Settle) { slot.canvas:[large] cue initial {} }
      beat zoomed (phrasing:Settle) { slot.canvas:[detail] cue closeup {} }
    }"#,
    );
    let boundary = ir.beats[0].end;
    let outgoing = |t| {
        eval(&ir, t)
            .draws
            .into_iter()
            .find(|d| d.id.math_id == "large" && d.semantic == "vector")
            .unwrap()
            .shape
    };
    let Shape::Line {
        a: old_a, b: old_b, ..
    } = outgoing(boundary)
    else {
        panic!("expected shaft")
    };
    let Shape::Line { a, b, .. } = outgoing(boundary + 0.01) else {
        panic!("expected outgoing shaft")
    };
    for axis in 0..2 {
        assert!((a[axis] - old_a[axis]).abs() < 1e-8);
        assert!((b[axis] - old_b[axis]).abs() < 1e-8);
    }
}

#[test]
fn ambient_views_and_formula_beats_leave_foreground_framing_unchanged() {
    let plain = compile(PHRASES);
    let with_ambient = compile(&PHRASES.replace(
        "slot.canvas:[medium]",
        "slot.canvas:[medium,lattice,background_vector]",
    ));
    for (a, b) in plain.beats.iter().zip(&with_ambient.beats).take(3) {
        assert_eq!(
            camera_at(&plain.camera_track, a.end),
            camera_at(&with_ambient.camera_track, b.end)
        );
    }
    let formula = compile(&PHRASES.replace(
        "slot.canvas:[medium]\n    cue compare_views",
        "slot.canvas: eq = (1 == 1)\n    cue compare_views",
    ));
    assert_eq!(
        scale(&formula, formula.beats[2].end),
        scale(&plain, plain.beats[2].end)
    );
}

#[test]
fn explicit_zoom_to_can_magnify_visible_detail() {
    let src = r#"dsl_version="0.2" scene "detail" {
      world { point o=[0,0] curve broad=circle(center:o,radius:6) curve detail=circle(center:o,radius:1) }
      beat a (phrasing: Settle) {
        slot.canvas:[broad,detail]
        seq { cue baseline {} cue magnify (duration:range(3s,6s,pref:4s)) { camera: zoom_to([@detail]) } }
      }
    }"#;
    let ir = compile(src);
    let zoom = &ir.cues[1];
    assert!(scale(&ir, zoom.end) > 1.5 * scale(&ir, zoom.start));
    let Shape::Polyline { points, .. } = &eval(&ir, zoom.end)
        .draws
        .into_iter()
        .find(|d| d.id.math_id == "detail")
        .unwrap()
        .shape
    else {
        panic!("expected detail outline")
    };
    assert!(points.iter().all(|p| p[1] > 40. && p[1] < 960.));
}

#[test]
fn term_zoom_macro_requires_an_explicit_opt_in_to_move_the_camera() {
    let src = r#"dsl_version="0.2" scene "term" {
      world {
        scalar m=2
        point o=[0,0]
        curve broad=circle(center:o,radius:6)
        curve detail=circle(center:o,radius:1)
      }
      beat a (template:split_canvas_derivation, phrasing:Settle) {
        slot.canvas:[broad,detail]
        slot.derivation: eq=(@m==@m)
        use macro zoom_into_term(eq:eq, term:@m, target_geo:@detail)
      }
    }"#;
    let ir = compile(src);
    assert_eq!(scale(&ir, 0.), scale(&ir, ir.duration));
    let zoom = compile(&src.replace("target_geo:@detail", "target_geo:@detail, zoom:true"));
    assert!(scale(&zoom, zoom.duration) > 1.1 * scale(&zoom, 0.));
}

#[test]
fn frame_pans_at_the_phrase_scale_and_lock_keeps_the_requested_pose() {
    let ir = compile(
        r#"dsl_version="0.2" scene "framing" {
      world {
        point o=[0,0]
        point right=[2.5,0]
        curve broad=circle(center:o,radius:2)
        curve detail=circle(center:right,radius:0.25)
      }
      beat a (phrasing:Settle) {
        slot.canvas:[broad,detail]
        seq { cue look { camera: frame([@detail]) } cue hold { camera: lock } }
      }
    }"#,
    );
    let start = camera_at(&ir.camera_track, ir.cues[0].start);
    let end = camera_at(&ir.camera_track, ir.cues[0].end);
    assert!(end[0] > start[0] + 0.1);
    assert_eq!(start[2], end[2]);
    assert_eq!(camera_at(&ir.camera_track, ir.cues[1].end), end);
}
