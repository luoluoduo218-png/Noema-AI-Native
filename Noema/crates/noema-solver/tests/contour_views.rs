use noema_ir::{eval, FrameScene, Shape};
use std::collections::BTreeMap;

const DEMO: &str = include_str!("../../../examples/quantitative-fields.noema");

fn legend(frame: &FrameScene, name: &str, level: usize) -> f64 {
    let mut digits: BTreeMap<usize, &str> = BTreeMap::new();
    for d in frame.draws.iter().filter(|d| d.id.math_id == name) {
        if let Some((_, index)) =
            d.id.instance_path
                .split_once(&format!("/legend/{level}/digit/"))
        {
            let Shape::Asset { key, .. } = &d.shape else {
                panic!("missing digit")
            };
            assert!(digits
                .insert(index.parse().unwrap(), key.rsplit('/').next().unwrap())
                .is_none());
        }
    }
    digits.into_values().collect::<String>().parse().unwrap()
}

#[test]
fn absolute_and_relative_contours_agree_with_their_numeric_keys_throughout_the_sweep() {
    let ir = noema_solver::solve(&noema_dsl::parse(DEMO).unwrap(), &BTreeMap::new()).unwrap();
    let mut relative_radius = None;
    for t in [0., 3.891, 4.317, 5.2, 8.] {
        let frame = eval(&ir, t);
        let strength = ir.parameters["strength"].at(t);
        for (entity, panel, level, expected_value) in [
            ("fixed", "before", 0, 1.),
            ("relative", "after", 0, 11.52 * strength * 0.08),
        ] {
            let panel_path = format!("panel:{panel}");
            let rect = frame
                .draws
                .iter()
                .find_map(|d| match &d.shape {
                    Shape::Rect { rect, .. } if d.id.instance_path == panel_path => Some(*rect),
                    _ => None,
                })
                .unwrap();
            let swatch = frame
                .draws
                .iter()
                .find(|d| {
                    d.id.math_id == entity
                        && d.id
                            .instance_path
                            .ends_with(&format!("/legend/{level}/swatch"))
                })
                .unwrap();
            let value = legend(&frame, entity, level);
            assert!((value - expected_value).abs() < 0.001);
            let expected_radius = (expected_value / strength).sqrt();
            let mut radius: f64 = 0.;
            let mut count = 0;
            for curve in frame.draws.iter().filter(|d| {
                d.id.math_id == entity
                    && d.semantic == "field"
                    && d.id.instance_path.contains(&format!("/contour/{level}/"))
            }) {
                assert_eq!(curve.color, swatch.color);
                let Shape::Polyline { points, .. } = &curve.shape else {
                    panic!("missing contour")
                };
                for &[x, y] in points {
                    let dx = (x - rect[0] - rect[2] / 2.) / frame.camera[2].exp() + frame.camera[0];
                    let dy = (rect[1] + rect[3] / 2. - y) / frame.camera[2].exp() + frame.camera[1];
                    let r = dx.hypot(dy);
                    assert!((r - expected_radius).abs() < 0.004, "{entity} at {t}: {r}");
                    radius = radius.max(r);
                    count += 1;
                }
            }
            assert!(count > 24);
            if entity == "relative" {
                let first = *relative_radius.get_or_insert(radius);
                assert!((first - radius).abs() < 1e-9);
            }
        }
    }
}

#[test]
fn contour_options_and_subject_are_checked_at_compile_time() {
    let valid = DEMO.replace(
        "    slot.before:",
        "    subject: read_x(@fixed)\n    slot.before:",
    );
    assert!(noema_dsl::parse(&valid).is_ok());
    for invalid in [
        "levels: []",
        "levels: [2, 1]",
        "levels: [1, 1]",
        "levels: [strength]",
        "levels: auto",
        "legend: 1",
    ] {
        assert!(
            noema_dsl::parse(&DEMO.replace("levels: [1]", invalid)).is_err(),
            "{invalid}"
        );
    }
}
