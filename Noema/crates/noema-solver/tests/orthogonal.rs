use noema_dsl::parse;
use noema_ir::{camera_at, eval, ParameterTrack, Shape};
use noema_solver::solve;
use std::collections::BTreeMap;

fn compile(source: &str) -> noema_ir::ResolvedScene {
    solve(&parse(source).unwrap(), &BTreeMap::new()).unwrap()
}

#[test]
fn original_tensor_lesson_resolves_without_source_migration() {
    let ir = compile(include_str!(
        "../../../examples/einstein-field-equations.noema"
    ));
    assert_eq!(ir.beats.len(), 6);
    assert!(ir
        .diagnostics
        .iter()
        .any(|d| d.message.contains("non_singular(g_munu)")));
    assert!(ir
        .diagnostics
        .iter()
        .any(|d| d.message.contains("divergence_free(nabla,T_munu)")));
    let frame = eval(&ir, ir.beats[0].end / 2.);
    assert!(frame.draws.iter().any(|d| d.semantic == "field"));
    assert!(frame
        .draws
        .iter()
        .any(|d| d.id.math_id == "geodesic_bundle"));
}

#[test]
fn sweep_and_dependent_geometry_are_random_access() {
    let ir = compile(include_str!("../../../examples/calculus-sweep.noema"));
    let ParameterTrack { initial, spans } = &ir.parameters["dx"];
    assert_eq!(*initial, 1.5);
    assert_eq!(spans.len(), 1);
    let track = &ir.parameters["dx"];
    let t0 = spans[0].start;
    let t1 = spans[0].end;
    assert!((track.at((t0 + t1) / 2.) - 0.76).abs() < 1e-10);
    assert_eq!(track.at(t1), 0.02);
    assert_eq!(track.at(t0), 1.5);
    let chord = |t| {
        eval(&ir, t)
            .draws
            .into_iter()
            .find(|d| d.id.math_id == "chord" && matches!(d.shape, Shape::Polyline { .. }))
            .unwrap()
            .shape
    };
    let first = chord(0.);
    let last = chord(t1);
    assert_ne!(first, last);
    assert_eq!(chord(0.), first);
}

#[test]
fn parallel_sweeps_cannot_race() {
    let scene = parse(
        r#"dsl_version="0.2" scene "conflict" {
      world { param x:f64=1 }
      beat a { par { cue v { sweep(@x,to:2) } cue w { sweep(@x,to:3) } } }
    }"#,
    )
    .unwrap();
    let error = solve(&scene, &BTreeMap::new()).unwrap_err();
    assert_eq!(error.code, "E_SWEEP_CONFLICT");
}

#[test]
fn unit_scopes_are_enforced_and_lock_keeps_the_camera_still() {
    let source = r#"dsl_version="0.2" scene "lock" {
      world { vec p=[1,2] }
      beat a { slot.canvas:[p] cue focus (duration:range(1s,2s,pref:1.5s)) { camera:lock } }
    }"#;
    let ir = compile(source);
    assert_eq!(
        camera_at(&ir.camera_track, 0.),
        camera_at(&ir.camera_track, 1.23)
    );
    let wrong = parse(&source.replace("1.5s", "1.5deg")).unwrap_err();
    assert_eq!(wrong.code, "E_UNIT");
}

#[test]
fn composed_functions_and_seeded_probability_views_follow_the_same_sweep() {
    let source = r#"dsl_version="0.2" scene "dependencies" {
      world {
        param spread:f64=1
        fn f(x)=spread*x
        fn composite(x)=f(x)+1
        curve graph=plot(composite,x:[-1,1])
        dist bell=normal(mu:0,sigma:@spread)
        curve density_plot=density(bell,from:-4,to:4)
        pointcloud sample_points=samples(bell,4,42)
      }
      beat a { slot.canvas:[graph,density_plot,sample_points]
        cue motion (duration:range(1s,2s,pref:1.5s)) { sweep(@spread,to:2) }
      }
    }"#;
    let ir = compile(source);
    let end = ir.parameters["spread"].spans[0].end;
    let shape_at = |id, time| {
        eval(&ir, time)
            .draws
            .into_iter()
            .find(|d| d.id.math_id == id)
            .unwrap()
            .shape
    };
    for id in ["graph", "density_plot", "sample_points"] {
        let first = shape_at(id, 0.);
        assert_ne!(shape_at(id, end), first);
        assert_eq!(shape_at(id, 0.), first);
    }
    let invalid = parse(&source.replace("to:2", "to:0")).unwrap();
    assert_eq!(
        solve(&invalid, &BTreeMap::new()).unwrap_err().code,
        "E_PLOT"
    );
}

#[test]
fn a_hidden_entity_can_be_revealed_again() {
    let scene = compile(
        r#"dsl_version="0.2" scene "visibility" {
      world { point p=[1,0] }
      beat a { slot.canvas:[p]
        seq {
          cue remove (duration:range(1s,2s,pref:1.5s)) { hide(@p) }
          cue show (duration:range(1s,2s,pref:1.5s)) { reveal(@p) }
        }
      }
    }"#,
    );
    let visible = |time| {
        eval(&scene, time)
            .draws
            .iter()
            .any(|d| d.id.math_id == "p" && d.opacity > 0.999)
    };
    assert!(visible(0.));
    assert!(!visible(scene.cues[0].end));
    assert!(visible(scene.cues[1].end));
}

#[test]
fn quantitative_vector_field_shafts_preserve_magnitude_ratios() {
    let source = r#"dsl_version="0.2" scene "Arrow lengths" {
      world {
        field east(x,y)=x
        field north(x,y)=0
        curve flow=vector_field(east,north,x:[1,2],y:[0,1],samples:2,length:proportional,scale:0.25)
      }
      beat a { slot.canvas:[flow] cue hold {} }
    }"#;
    for (mode, expected) in [
        ("length:proportional,scale:0.25", [0.25, 0.5]),
        ("length:direction", [0.77, 0.77]),
        ("length:compressed", [0.77 / 2., 0.77 * 2. / 3.]),
    ] {
        let ir = compile(&source.replace("length:proportional,scale:0.25", mode));
        let frame = eval(&ir, 0.);
        let zoom = frame.camera[2].exp();
        for (col, length) in expected.iter().enumerate() {
            let path = format!("view:canvas/flow/0/stroke/{}/0", col * 2);
            let draw = frame
                .draws
                .iter()
                .find(|d| d.id.instance_path == path)
                .unwrap();
            let Shape::Polyline { points, .. } = &draw.shape else {
                panic!()
            };
            assert!(
                ((points[1][0] - points[0][0]) / zoom - length).abs() < 1e-9,
                "{mode}"
            );
        }
    }
}

#[test]
fn one_dimensional_sample_views_draw_exact_values_and_empirical_counts() {
    let source = r#"dsl_version="0.2" scene "Sample encodings" {
      world {
        dist coin=binomial(n:1,p:0.5)
        samples strip=samples(coin,n:12,seed:42,view:strip)
        samples counts=samples(coin,12,42,view:frequency)
      }
      beat a { slot.canvas:[strip,counts] cue hold {} }
    }"#;
    let ir = compile(source);
    let verify = |ir: &noema_ir::ResolvedScene, time, probability| {
        let frame = eval(ir, time);
        let marks = |id: &str| {
            let center = frame
                .draws
                .iter()
                .find_map(|d| match d.shape {
                    Shape::Rect { rect, .. } if d.id.instance_path == "panel:canvas" => {
                        Some([rect[0] + rect[2] / 2., rect[1] + rect[3] / 2.])
                    }
                    _ => None,
                })
                .unwrap();
            let zoom = frame.camera[2].exp();
            let mut marks = Vec::new();
            for i in 0..12 {
                let path = format!("view:canvas/{id}/0/point/{i}");
                let draw = frame
                    .draws
                    .iter()
                    .find(|d| d.id.instance_path == path)
                    .unwrap();
                let Shape::Circle { center: point, .. } = draw.shape else {
                    panic!()
                };
                marks.push([
                    (point[0] - center[0]) / zoom + frame.camera[0],
                    (center[1] - point[1]) / zoom + frame.camera[1],
                ]);
            }
            marks
        };
        let strip = marks("strip");
        let frequency = marks("counts");
        let mut counts = [0; 2];
        let samples = noema_math::Distribution::binomial(1, probability)
            .unwrap()
            .sample(12, 42)
            .unwrap();
        for ((raw, binned), x) in strip.iter().zip(&frequency).zip(samples) {
            assert!((raw[0] - x).abs() < 1e-9 && raw[1].abs() < 1e-9);
            counts[x as usize] += 1;
            assert!((binned[0] - x).abs() < 1e-9);
            assert!((binned[1] - counts[x as usize] as f64).abs() < 1e-9);
        }
        assert_eq!(counts.iter().sum::<usize>(), 12);
    };
    verify(&ir, 0., 0.5);
    let dynamic = source
        .replace(
            "dist coin=binomial(n:1,p:0.5)",
            "param bias:f64=0.1\n dist coin=binomial(n:1,p:@bias)",
        )
        .replace(
            "cue hold {}",
            "cue change (duration:range(1s,2s,pref:1.5s)) { sweep(@bias,to:0.9) }",
        );
    let ir = compile(&dynamic);
    for fraction in [0.15, 0.376, 0.55, 0.923] {
        let time = ir.duration * fraction;
        verify(&ir, time, ir.parameters["bias"].at(time));
    }
    for invalid in [
        "view:frequency,bin_width:0",
        "view:strip,bin_width:1",
        "view:unknown",
    ] {
        assert!(parse(&source.replace("view:frequency", invalid)).is_err());
    }
}
