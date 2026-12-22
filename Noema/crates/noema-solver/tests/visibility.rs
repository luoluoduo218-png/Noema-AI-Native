use noema_ir::{eval, Draw, ResolvedScene, Shape};
use noema_math_layout::color::{apca, contrast};
use std::collections::BTreeMap;

fn compile(source: &str) -> ResolvedScene {
    let scene = noema_dsl::parse(source).unwrap();
    noema_solver::solve(&scene, &BTreeMap::new()).unwrap()
}

fn oklab([r, g, b, _]: [u8; 4]) -> [f64; 3] {
    let [r, g, b] = [r, g, b].map(|v| {
        let v = f64::from(v) / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

fn composite(draw: &Draw, bg: [u8; 4]) -> [u8; 4] {
    let alpha = f64::from(draw.color[3]) / 255. * draw.opacity;
    std::array::from_fn(|i| {
        (alpha * f64::from(draw.color[i]) + (1. - alpha) * f64::from(bg[i])).round() as u8
    })
}

#[test]
fn repeated_focus_preserves_dimmed_data_and_text_legibility() {
    for theme in ["midnight_oklch", "paper"] {
        let ir = compile(&format!(
            r#"dsl_version = "0.2"
scene "focus" (theme: "{theme}") {{
  world {{
    vec subject = [1, 1]
    vec other = [-1, 1] @role(axis)
    field potential(x, y) = x^2 + y^2 @role(axis)
    curve rays = parallel_geodesics(count: 3, potential: potential) @role(axis)
    region probe = infinitesimal_cell(center: [0, 0], field: potential, extent: 0.35) @role(axis)
    scalar k = 1 @role(invariant)
  }}
  beat one (template: split_canvas_derivation) {{
    slot.canvas: [grid_2d(), subject, other, potential, rays, probe]
    slot.derivation: eq = (@k == 1)
    seq {{
      cue first {{ focus([@subject], backdrop: dim) }}
      cue second {{ focus([@subject], backdrop: dim) }}
    }}
  }}
}}"#
        ));
        let initial = eval(&ir, 0.);
        let focused = eval(&ir, ir.duration);
        let panel = focused
            .draws
            .iter()
            .find(|d| d.semantic == "panel")
            .unwrap()
            .color;
        let background_lightness = oklab(panel)[0];
        for (id, semantic) in [
            ("other", "vector"),
            ("other", "arrowhead"),
            ("potential", "field"),
            ("rays", "curve"),
            ("probe", "curve"),
        ] {
            let ink = focused
                .draws
                .iter()
                .find(|d| d.id.math_id == id && d.semantic == semantic)
                .unwrap();
            let orig = initial.draws.iter().find(|d| d.id == ink.id).unwrap();
            let [lightness, a, b] = oklab(composite(ink, panel));
            let [_, orig_a, orig_b] = oklab(orig.color);
            let delta = (lightness - background_lightness).abs();
            assert!(delta >= 0.14, "{theme} {id}/{semantic}: {delta}");
            assert!(a.hypot(b) >= 0.4 * orig_a.hypot(orig_b), "{theme} {id}");
        }
        let grid = focused.draws.iter().find(|d| d.semantic == "grid").unwrap();
        assert!((oklab(composite(grid, panel))[0] - background_lightness).abs() < 0.14);
        for draw in focused.draws.iter().filter(|d| d.semantic == "formula") {
            let color = composite(draw, panel);
            assert!(contrast(color, panel) >= 4.5, "{theme} WCAG");
            assert!(apca(color, panel).abs() >= 60., "{theme} APCA");
        }
    }
}

#[test]
fn focus_keeps_translucent_trace_readable_after_compositing() {
    let ir = compile(
        r#"dsl_version = "0.2"
scene "trace" (theme: "paper") {
  world {
    vec subject = [1, 1]
    vec other = [-1, 1] @role(axis)
    mat shear = [[1, 1], [0, 1]]
  }
  beat one {
    slot.canvas: [grid_2d(), subject, other]
    cue inspect {
      transform(@other, by: @shear)
      trace(@other)
      focus([@subject], backdrop: dim)
    }
  }
}"#,
    );
    let frame = eval(&ir, ir.duration);
    let panel = frame.draws.iter().find(|d| d.semantic == "panel").unwrap();
    let trace = frame.draws.iter().find(|d| d.semantic == "trace").unwrap();
    assert_eq!(trace.color[3], 140);
    let delta = (oklab(composite(trace, panel.color))[0] - oklab(panel.color)[0]).abs();
    assert!(
        delta >= 0.14,
        "composited trace lightness difference: {delta}"
    );
}

const SOURCE: &str = r#"dsl_version = "0.2"
scene "carryover" {
  world {
    vec kept = [1, 1]
    vec second = [2, -1] @role(invariant)
    vec third = [-2, -1] @role(contrast)
    scalar multiple = 2
  }
  beat chart (template: full_canvas_stage, phrasing: Build) {
    slot.canvas: [grid_2d(), kept, second, third]
    cue mark {
      annotate(@second, text: "Direction", layer_policy: overlay_with_halo)
      measure(@third, ratio: @multiple, style: bracket_pulse)
    }
  }
  NEXT
}"#;

fn proof(option: &str, phrasing: &str) -> String {
    SOURCE.replace(
        "NEXT",
        &format!(
            "beat proof (template: proof_ladder, phrasing: {phrasing}{option}) {{\n\
             slot.derivation: step = (1 == 1)\n}}"
        ),
    )
}

#[test]
fn backdrop_carries_shallow_bounded_geometry_beneath_proof_ink() {
    let ir = compile(&proof(", canvas_carryover: backdrop_dim", "Build"));
    let frame = eval(&ir, ir.duration);
    let backdrop = frame
        .draws
        .iter()
        .filter(|d| d.semantic == "backdrop")
        .collect::<Vec<_>>();
    assert!(backdrop.iter().any(|d| d.id.math_id == "kept"));
    assert!(backdrop.iter().any(|d| d.id.math_id == "second"));
    let proof_ink = frame
        .draws
        .iter()
        .find(|d| d.semantic == "formula")
        .unwrap();
    let panel = frame.draws.iter().find(|d| d.semantic == "panel").unwrap();
    let Shape::Rect { rect, .. } = panel.shape else {
        panic!("expected rectangular proof panel");
    };
    for d in backdrop {
        assert!(d.layer < proof_ink.layer && d.layer > panel.layer);
        assert!(d.opacity > 0. && d.opacity <= 0.16);
        let points: Vec<_> = match &d.shape {
            Shape::Line { a, b, .. } => vec![*a, *b],
            Shape::Polyline { points, .. } => points.clone(),
            _ => panic!("unexpected shape in vector backdrop"),
        };
        for p in points {
            for axis in 0..2 {
                assert!(p[axis] >= rect[axis] + rect[axis + 2] * 0.15);
                assert!(p[axis] <= rect[axis] + rect[axis + 2] * 0.85);
            }
        }
    }
    assert!(!ir
        .diagnostics
        .iter()
        .any(|d| d.code == "W_IMPLICIT_MASS_EXIT"));
}

#[test]
fn a_symbolic_covector_hud_leaves_room_for_a_canvas_backdrop() {
    let source = proof(", canvas_carryover: backdrop_dim", "Build")
        .replace(
            "scalar multiple = 2",
            "scalar multiple = 2\n    tensor g(rank: [0, 2], symmetric: true)\n    tensor Ricci(rank: [0, 2], symmetric: true)\n    scalar R = trace(g, Ricci)\n    vec dR = (1 / 2) * grad(R)",
        )
        .replace("slot.derivation: step = (1 == 1)", "slot.derivation: [step = (1 == 1), dR]");
    let ir = compile(&source);
    let frame = eval(&ir, ir.duration);
    assert!(frame
        .draws
        .iter()
        .any(|d| d.id.math_id == "dR" && matches!(d.shape, Shape::Asset { .. })));
    assert!(frame.draws.iter().any(|d| d.semantic == "backdrop"));
}

#[test]
fn mass_exit_is_reported_at_an_unconfigured_build_boundary() {
    let ir = compile(&proof("", "Build"));
    let warning = ir
        .diagnostics
        .iter()
        .find(|d| d.code == "W_IMPLICIT_MASS_EXIT")
        .expect("the two incoming/outgoing foreground sets share no IDs");
    assert_eq!(warning.beat_id.as_deref(), Some("proof"));
    assert_eq!(warning.severity, "Warning");
    assert_eq!(warning.metrics["foreground_count"], 3);
    assert_eq!(warning.metrics["exit_count"], 3);
    assert!(!eval(&ir, ir.duration)
        .draws
        .iter()
        .any(|d| d.semantic == "vector"));
}

#[test]
fn duplicate_views_do_not_turn_an_exact_half_exit_into_a_mass_exit() {
    let ir = compile(
        r#"dsl_version = "0.2"
scene "half" {
  world {
    vec kept_a = [1, 1]
    vec kept_b = [2, -1]
    vec dropped_a = [-2, -1]
    vec dropped_b = [-1, 1]
  }
  beat compare (template: before_after_dual, phrasing: Build) {
    slot.before: [kept_a, kept_b, dropped_a, dropped_b]
    slot.after: [dropped_a, dropped_b]
  }
  beat next (phrasing: Build) {
    slot.canvas: [kept_a, kept_b]
  }
}"#,
    );
    assert!(!ir
        .diagnostics
        .iter()
        .any(|d| d.code == "W_IMPLICIT_MASS_EXIT"));
}

#[test]
fn explicit_exit_acknowledges_cleanup_before_a_proof() {
    let ir = compile(&proof(", canvas_carryover: exit", "Build"));
    assert!(!ir
        .diagnostics
        .iter()
        .any(|d| d.code == "W_IMPLICIT_MASS_EXIT"));
    let frame = eval(&ir, ir.duration);
    assert!(!frame
        .draws
        .iter()
        .any(|d| matches!(d.semantic.as_str(), "vector" | "backdrop")));
}

#[test]
fn settle_acknowledges_cleanup_before_a_proof() {
    let ir = compile(&proof("", "Settle"));
    assert!(!ir
        .diagnostics
        .iter()
        .any(|d| d.code == "W_IMPLICIT_MASS_EXIT"));
}

#[test]
fn a_canvas_keeps_shared_geometry_and_ends_transient_marks_at_its_boundary() {
    let ir = compile(&SOURCE.replace(
        "NEXT",
        "beat next (template: full_canvas_stage, phrasing: Reveal) {\n\
         slot.canvas: [kept, second, third]\n}",
    ));
    let boundary = ir.beats[1].start;
    let old = eval(&ir, boundary - 0.01);
    let at = eval(&ir, boundary);
    let new = eval(&ir, boundary + 0.01);
    assert!(old
        .draws
        .iter()
        .any(|d| d.id.instance_path.contains("/annotation/")));
    assert!(!at
        .draws
        .iter()
        .any(|d| d.id.instance_path.contains("/annotation/")));
    assert!(!new
        .draws
        .iter()
        .any(|d| d.id.instance_path.contains("/annotation/")));
    let signature = |draws: &[Draw]| {
        let d = draws
            .iter()
            .find(|d| d.semantic == "vector" && d.id.math_id == "kept")
            .unwrap();
        assert_eq!(d.opacity, 1.);
        d.id.clone()
    };
    assert_eq!(signature(&old.draws), signature(&new.draws));
}
