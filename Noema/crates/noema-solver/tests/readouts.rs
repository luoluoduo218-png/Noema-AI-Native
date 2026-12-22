use noema_ir::{eval, Draw, ResolvedScene, Shape};
use std::collections::BTreeMap;

fn compile(source: &str) -> ResolvedScene {
    noema_solver::solve(&noema_dsl::parse(source).unwrap(), &BTreeMap::new()).unwrap()
}

const DISCRETE: &str =
    include_str!("../../../skills/noema-pedagogy/examples/discrete-structures.noema");

fn number(draws: &[Draw], row: &str) -> String {
    let mut digits: Vec<_> = draws
        .iter()
        .filter(|d| d.semantic == "readout_digit" && d.id.instance_path.contains(row))
        .collect();
    digits.sort_by(|a, b| {
        let x = |d: &Draw| match d.shape {
            Shape::Asset { origin, .. } => origin[0],
            _ => unreachable!(),
        };
        x(a).total_cmp(&x(b))
    });
    digits
        .iter()
        .map(|d| match &d.shape {
            Shape::Asset { key, .. } => key.rsplit('/').next().unwrap(),
            _ => unreachable!(),
        })
        .collect()
}

fn pointer_cell(draws: &[Draw], id: &str) -> usize {
    let pointers: Vec<_> = draws
        .iter()
        .filter(|d| d.semantic == "index_pointer" && d.id.math_id == id)
        .collect();
    assert_eq!(
        pointers.len(),
        1,
        "only one cell can be selected per pointer"
    );
    let Shape::Polyline { points, .. } = &pointers[0].shape else {
        panic!("expected pointer arrow")
    };
    let tip = points[2];
    draws
        .iter()
        .filter(|d| d.semantic == "array_cell")
        .position(|cell| {
            let Shape::Polyline { points, .. } = &cell.shape else {
                return false;
            };
            points[0][0] < tip[0]
                && tip[0] < points[2][0]
                && points[0][1] < tip[1]
                && tip[1] < points[2][1]
        })
        .expect("pointer tip must be in a cell")
}

#[test]
fn decimal_parameter_hud_has_exactly_one_current_value_between_samples() {
    let src = r#"dsl_version="0.2" scene "Decimal" { world {param x:f64 = -11.08 as "epsilon"} beat sweep_value { slot.banner: @x cue change {sweep(@x,to:12.52)} } }"#;
    let ir = compile(src);
    for fraction in [0.015, 0.319, 0.553, 0.817, 1.] {
        let t = fraction * ir.cues[0].end;
        let frame = eval(&ir, t);
        let digits = number(&frame.draws, "/eq:x/");
        assert_eq!(digits, format!("{:.2}", ir.parameters["x"].at(t)), "t={t}");
    }
}

#[test]
fn readout_validation_detects_a_missing_digit_before_playback() {
    let mut ir = compile(DISCRETE);
    let placeholder = ir
        .tracks
        .iter()
        .flat_map(|track| &track.keys)
        .find(|key| key.draw.semantic == "index_readout")
        .unwrap();
    let Shape::Asset { key, .. } = &placeholder.draw.shape else {
        panic!("expected readout anchor")
    };
    assert!(ir.assets.remove(&format!("{key}/1")).is_some());
    assert!(noema_ir::validate(&ir).is_err());
}

#[test]
fn pointer_in_the_discrete_lesson_is_single_at_the_reported_timestamp() {
    let ir = compile(DISCRETE);
    for t in [1.073, 0.001, 2.1, 0.79, 0.84] {
        let frame = eval(&ir, t);
        let index = ir.parameters["idx"].at(t).round() as usize;
        assert_eq!(pointer_cell(&frame.draws, "selected"), index, "t={t}");
        assert_eq!(
            number(&frame.draws, "index_of:selected"),
            index.to_string(),
            "t={t}"
        );
    }
}

#[test]
fn descending_pointer_and_banner_switch_together_between_keys() {
    let src = r#"dsl_version="0.2" scene "Descending" {
      world { param x:f64 = 2 array a = array([8,13,21]) pointer p=pointer(@a,x) }
      beat move (template:top_formula_bottom_visual) {
        slot.banner: [@x,index_of(@p)] slot.canvas: [@a,@p]
        cue change { sweep(@x,to:0) }
      }
    }"#;
    let ir = compile(src);
    let opening = eval(&ir, 0.);
    let label_keys = |row: &str| -> Vec<_> {
        let mut keys: Vec<_> = opening
            .draws
            .iter()
            .filter_map(|d| {
                if d.semantic != "formula" || !d.id.instance_path.contains(row) {
                    return None;
                }
                match &d.shape {
                    Shape::Asset { key, .. } => Some(key),
                    _ => None,
                }
            })
            .collect();
        keys.sort();
        keys
    };
    assert_ne!(
        label_keys("/eq:x/"),
        label_keys("index_of:p"),
        "the continuous and selected values need distinct labels"
    );
    for fraction in [
        0., 0.352, 0.359, 0.36, 0.361, 0.365, 0.635, 0.64, 0.641, 0.648, 1.,
    ] {
        let t = ir.cues[0].end * fraction;
        let raw = ir.parameters["x"].at(t);
        let frame = eval(&ir, t);
        let index = raw.round() as usize;
        assert_eq!(
            pointer_cell(&frame.draws, "p"),
            index,
            "fraction {fraction}"
        );
        assert_eq!(number(&frame.draws, "index_of:p"), index.to_string());
        assert_eq!(number(&frame.draws, "/eq:x/"), format!("{raw:.2}"));
    }
}
