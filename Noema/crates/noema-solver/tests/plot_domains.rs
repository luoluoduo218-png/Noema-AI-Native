use noema_ir::{eval, FrameScene, ResolvedScene, Shape};
use std::collections::BTreeMap;

fn plots(expression: &str) -> noema_ir::Result<ResolvedScene> {
    let source = format!(
        r#"dsl_version="0.2" scene "Plot domains" {{
        world {{
            fn f(x) = {expression}
            fn identity(x) = x
            curve graph = plot(f, x:[-1,1])
            region band = area_under(f, from:-1, to:1)
            curve orbit = parametric(identity, f, t:[-1,1])
        }}
        beat show {{ slot.canvas:[graph,band,orbit] cue hold {{}} }}
    }}"#
    );
    noema_solver::solve(&noema_dsl::parse(&source)?, &BTreeMap::new())
}

fn screen_x(frame: &FrameScene, x: f64) -> f64 {
    let center = frame
        .draws
        .iter()
        .find_map(|d| match d.shape {
            Shape::Rect { rect, .. } if d.id.instance_path == "panel:canvas" => {
                Some(rect[0] + rect[2] / 2.)
            }
            _ => None,
        })
        .unwrap();
    center + (x - frame.camera[0]) * libm::exp(frame.camera[2])
}

fn extents(frame: &FrameScene, id: &str, fill: bool) -> Vec<(f64, f64)> {
    frame
        .draws
        .iter()
        .filter(|d| d.id.math_id == id)
        .filter_map(|d| match &d.shape {
            Shape::Polyline {
                points,
                fill: filled,
                ..
            } if *filled == fill => Some(
                points
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                        (lo.min(p[0]), hi.max(p[0]))
                    }),
            ),
            _ => None,
        })
        .collect()
}

#[test]
fn plots_areas_and_parametric_curves_keep_both_sides_of_unsampled_holes_disconnected() {
    for (expression, hole) in [
        ("1/(x-0.01)", 0.01),
        ("0.0001/(x-0.01)^2", 0.01),
        ("tan(x+1.5)", std::f64::consts::FRAC_PI_2 - 1.5),
        ("1 + 0/(x-0.01)", 0.01),
        ("0 * (1 / (x-0.01))", 0.01),
        ("sqrt((x-0.009)*(x-0.011))", 0.01),
        ("log((x-0.009)*(x-0.011))", 0.01),
    ] {
        let ir = plots(expression).unwrap();
        let frame = eval(&ir, ir.duration * 0.37);
        let pole = screen_x(&frame, hole);
        for (id, fill) in [
            ("graph", false),
            ("band", true),
            ("band", false),
            ("orbit", false),
        ] {
            let paths = extents(&frame, id, fill);
            assert!(
                paths.iter().all(|&(lo, hi)| hi < pole || lo > pole),
                "{expression}: {id} crosses {hole} at {pole} in {paths:?}"
            );
            assert!(
                paths.iter().any(|&(_, hi)| hi < pole) && paths.iter().any(|&(lo, _)| lo > pole),
                "{expression}: {id} lost a domain branch"
            );
        }
    }
}

#[test]
fn steep_continuous_graphs_keep_their_single_component() {
    for expression in [
        "10000*x",
        "1/((x-0.01)^2+0.000001)",
        "sqrt((x-0.01)^2)",
        "exp(7*x)",
    ] {
        let ir = plots(expression).unwrap();
        let frame = eval(&ir, 0.);
        for (id, fill) in [("graph", false), ("band", true), ("orbit", false)] {
            assert_eq!(extents(&frame, id, fill).len(), 1, "{expression}: {id}");
        }
    }
}

#[test]
fn wholly_undefined_intervals_report_a_plot_error() {
    assert_eq!(plots("sqrt(-1-x^2)").unwrap_err().code, "E_PLOT");
}

#[test]
fn omitted_domain_intervals_are_reported_once_per_recipe_and_beat() {
    let ir = plots("1/(x-0.01)").unwrap();
    let warnings: Vec<_> = ir
        .diagnostics
        .iter()
        .filter(|d| d.code == "W_PLOT_DOMAIN")
        .collect();
    assert_eq!(warnings.len(), 3);
    for id in ["graph", "band", "orbit"] {
        assert!(warnings
            .iter()
            .any(|d| d.beat_id.as_deref() == Some("show") && d.metrics["geometry"] == id));
    }
    assert!(!plots("10000*x")
        .unwrap()
        .diagnostics
        .iter()
        .any(|d| d.code == "W_PLOT_DOMAIN"));
}

#[test]
fn swept_domain_changes_preserve_the_current_pole_at_arbitrary_frames() {
    let source = r#"dsl_version="0.2" scene "Moving pole" {
        world {
            param p:f64 = -1.1
            fn pole(x) = 0.001/(x-p)
            fn safe(x) = 0.001/((x-p)^2+0.01)
            curve graph = plot(pole, x:[-1,1])
            curve smooth_graph = plot(safe, x:[-1,1])
            region band = area_under(pole, from:-1,to:1)
        }
        beat moving { slot.canvas:[graph,smooth_graph,band]
            cue move (duration:range(2s,4s,pref:3s)) { sweep(@p,to:1.15) }
        }
    }"#;
    let ir = noema_solver::solve(&noema_dsl::parse(source).unwrap(), &BTreeMap::new()).unwrap();
    let mut saw_gap_near_boundary = false;
    for k in 0..160 {
        let t = ir.duration * (k as f64 + 0.37) / 160.;
        let coordinate = ir.parameters["p"].at(t);
        let frame = eval(&ir, t);
        let pole = screen_x(&frame, coordinate);
        for (id, fill) in [("graph", false), ("band", true), ("band", false)] {
            let paths = extents(&frame, id, fill);
            assert!(
                paths.iter().all(|&(lo, hi)| hi < pole || lo > pole),
                "{id} bridges current pole {coordinate} at t={t} ({paths:?})"
            );
            if (0.91..0.96).contains(&coordinate.abs()) {
                assert!(
                    paths.iter().any(|&(_, hi)| hi < pole)
                        && paths.iter().any(|&(lo, _)| lo > pole)
                );
                saw_gap_near_boundary = true;
            }
        }
    }
    assert!(saw_gap_near_boundary);
}

#[test]
fn explicit_breaks_keep_narrow_branches_and_split_closed_areas() {
    let source = r#"dsl_version="0.2" scene "Declared cuts" {
        world {
            fn f(x) = x + 1
            fn identity(x) = x
            curve graph = plot(f,x:[-1,1],breaks:[0.001,0.002])
            region band = area_under(f,from:-1,to:1,breaks:[0.001,0.002])
            curve orbit = parametric(identity,f,t:[-1,1],breaks:[0.001,0.002])
        }
        beat show { slot.canvas:[graph,band,orbit] cue hold {} }
    }"#;
    let ir = noema_solver::solve(&noema_dsl::parse(source).unwrap(), &BTreeMap::new()).unwrap();
    let frame = eval(&ir, ir.duration * 0.81);
    for (id, fill) in [("graph", false), ("band", true), ("orbit", false)] {
        let paths = extents(&frame, id, fill);
        assert_eq!(paths.len(), 3, "{id}");
        for cut in [0.001, 0.002] {
            let gap = screen_x(&frame, cut);
            assert!(paths.iter().all(|&(lo, hi)| hi < gap || lo > gap));
        }
    }
    assert!(!ir.diagnostics.iter().any(|d| d.code == "W_PLOT_DOMAIN"));
}
