use noema_ir::{eval, Shape};
use std::collections::BTreeMap;

const LESSON: &str = r#"dsl_version="0.2" scene "Secant dynamics" {
    world {
        param dx:f64 = 1.5
        fn f(x) = sin(x) + x^2
        axes graph = axes_2d(x:[-2,3],y:[-2,9])
        curve chord = secant_line(f, x0:0.7, dx:dx)
    }
    beat approach {
        slot.canvas: [graph, chord]
        cue sweep_dx (duration: range(3.5s,4s,pref:3.8s)) { sweep(@dx,to:0.01) }
    }
}"#;

#[test]
fn secant_satisfies_the_analytic_equation_in_between_baked_keys() {
    let scene = noema_dsl::parse(LESSON).unwrap();
    let ir = noema_solver::solve(&scene, &BTreeMap::new()).unwrap();
    let f = |x: f64| libm::sin(x) + x * x;
    let origin = |point: [f64; 2], camera: [f64; 3]| {
        let scale = libm::exp(camera[2]);
        [point[0] * scale, -point[1] * scale]
    };
    for fraction in [0.03, 0.074, 0.147, 0.353, 0.437, 0.693, 0.833, 0.98, 0.99] {
        let t = ir.cues[0].end * fraction;
        let dx = ir.parameters["dx"].at(t);
        let frame = eval(&ir, t);
        let chord = frame
            .draws
            .iter()
            .filter(|d| d.id.math_id == "chord")
            .collect::<Vec<_>>();
        let marker = |suffix: &str| {
            chord
                .iter()
                .find_map(|d| match &d.shape {
                    Shape::Circle { center, .. } if d.id.instance_path.ends_with(suffix) => {
                        Some(*center)
                    }
                    _ => None,
                })
                .unwrap()
        };
        let a = marker("/point/0");
        let b = marker("/point/1");
        let delta = origin([dx, f(0.7 + dx) - f(0.7)], frame.camera);
        for axis in 0..2 {
            assert!(
                (b[axis] - a[axis] - delta[axis]).abs() < 1e-8,
                "t = {t}: {a:?} {b:?} {delta:?}"
            );
        }
        let segment = chord
            .iter()
            .find_map(|d| match &d.shape {
                Shape::Polyline { points, .. } => Some(points),
                _ => None,
            })
            .unwrap();
        let [p, q] = [segment[0], *segment.last().unwrap()];
        for point in [a, b] {
            let signed_area = (q[0] - p[0]) * (point[1] - p[1]) - (q[1] - p[1]) * (point[0] - p[0]);
            assert!(
                signed_area.abs() < 1e-7,
                "distance drifted at {t}: {signed_area}"
            );
        }
        assert_eq!(eval(&ir, t).draws, frame.draws);
    }
}

#[test]
fn logarithmic_sweeps_have_geometric_midpoints_and_require_positive_endpoints() {
    let source = LESSON.replace("to:0.01", "to:0.01,scale:log");
    let scene = noema_dsl::parse(&source).unwrap();
    let ir = noema_solver::solve(&scene, &BTreeMap::new()).unwrap();
    let track = &ir.parameters["dx"];
    assert!((track.at(ir.cues[0].end / 2.) - libm::sqrt(0.015)).abs() < 1e-12);
    assert_eq!(track.at(ir.cues[0].end), 0.01);
    for bad in [
        source.replace("to:0.01", "to:0"),
        source.replace("dx:f64 = 1.5", "dx:f64 = -1.5"),
    ] {
        let scene = noema_dsl::parse(&bad).unwrap();
        assert_eq!(
            noema_solver::solve(&scene, &BTreeMap::new())
                .unwrap_err()
                .code,
            "E_SWEEP_DOMAIN"
        );
    }
}

#[test]
fn an_affine_cue_preserves_the_analytic_secant_between_samples() {
    let source = LESSON
        .replace("param dx", "mat shear = [[1,0.3],[0,1]] param dx")
        .replace(
            "sweep(@dx,to:0.01)",
            "sweep(@dx,to:0.01) transform(@chord, by:@shear)",
        );
    let scene = noema_dsl::parse(&source).unwrap();
    let ir = noema_solver::solve(&scene, &BTreeMap::new()).unwrap();
    let t = 0.68737 * ir.cues[0].end;
    let dx = ir.parameters["dx"].at(t);
    let f = |x: f64| libm::sin(x) + x * x;
    let rise = f(0.7 + dx) - f(0.7);
    let frame = eval(&ir, t);
    let marker = |suffix: &str| {
        frame
            .draws
            .iter()
            .find_map(|d| match &d.shape {
                Shape::Circle { center, .. }
                    if d.id.math_id == "chord" && d.id.instance_path.ends_with(suffix) =>
                {
                    Some(*center)
                }
                _ => None,
            })
            .unwrap()
    };
    let [a, b] = [marker("/point/0"), marker("/point/1")];
    let scale = libm::exp(frame.camera[2]);
    let u = noema_ir::smooth(t / ir.cues[0].end);
    assert!((b[0] - a[0] - scale * (dx + 0.3 * u * rise)).abs() < 1e-8);
    assert!((a[1] - b[1] - scale * rise).abs() < 1e-8);
}

#[test]
fn a_script_can_author_a_depth_tested_curve_along_a_mesh_face() {
    let source = r#"dsl_version="0.2" scene "Attached curve" {
      world {
        mesh face = triangle_mesh([[0,0,0],[2,0,0],[0,2,0]], [[0,1,2]])
        curve level_path = surface_curve([[0.25,0.25,0],[1,0.25,0],[0.25,1,0]]) @role(invariant)
      }
      beat surface { slot.canvas: [face, level_path] cue hold {} }
    }"#;
    let scene = noema_dsl::parse(source).unwrap();
    let ir = noema_solver::solve(&scene, &BTreeMap::new()).unwrap();
    let draw = eval(&ir, 0.5)
        .draws
        .into_iter()
        .find(|d| d.id.math_id == "level_path")
        .unwrap();
    let Shape::SurfaceCurve {
        points, depth_bias, ..
    } = draw.shape
    else {
        panic!("expected surface stroke")
    };
    assert_eq!(points.len(), 3);
    assert!((0. < depth_bias) && (depth_bias < 0.001));
    assert!((points[0][2] - (-0.25 + 0.7 * 0.25)).abs() < 1e-12);
}

#[test]
fn a_shared_canvas_evaluates_the_sweep_during_the_entry_blend() {
    let source = LESSON.replace(
        "beat approach {",
        "beat setup { slot.canvas: [graph,chord] cue steady {} } beat approach {",
    );
    let ir = noema_solver::solve(&noema_dsl::parse(&source).unwrap(), &BTreeMap::new()).unwrap();
    let t = ir.cues[1].start + 0.173;
    let frame = eval(&ir, t);
    let marker = |suffix: &str| {
        frame
            .draws
            .iter()
            .find_map(|d| match &d.shape {
                Shape::Circle { center, .. }
                    if d.id.math_id == "chord" && d.id.instance_path.ends_with(suffix) =>
                {
                    Some(*center)
                }
                _ => None,
            })
            .unwrap()
    };
    let dx = ir.parameters["dx"].at(t);
    assert!(
        (marker("/point/1")[0] - marker("/point/0")[0] - libm::exp(frame.camera[2]) * dx).abs()
            < 1e-8
    );
}
