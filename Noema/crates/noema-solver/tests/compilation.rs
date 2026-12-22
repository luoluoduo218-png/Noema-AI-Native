use noema_ir::*;
use noema_solver::{solve, timing::timeline};
use std::collections::BTreeMap;
fn cue(id: &str, pref: f64) -> Cue {
    Cue {
        id: id.into(),
        min: 0.15,
        pref,
        max: 5.,
        after: vec![],
        narration_span: None,
        actions: vec![],
    }
}
fn beat(id: &str, role: &str, cues: Vec<Cue>) -> Beat {
    Beat {
        id: id.into(),
        template: "full_canvas_stage".into(),
        weights: vec![],
        phrasing: role.into(),
        caption: String::new(),
        slots: BTreeMap::new(),
        cues,
        transition: None,
        canvas_carryover: None,
        subject: None,
    }
}
fn scene(beats: Vec<Beat>) -> SemanticScene {
    SemanticScene {
        name: "s".into(),
        dsl_version: "0.2".into(),
        seed: 1,
        theme: "midnight_oklch".into(),
        aspect: [16, 9],
        world: BTreeMap::new(),
        equations: BTreeMap::new(),
        beats,
    }
}
#[test]
fn breathing_is_coupled_weighted_optimum() {
    let s = scene(vec![
        beat("b", "Build", vec![cue("x", 4.)]),
        beat("s", "Settle", vec![cue("y", 1.)]),
    ]);
    let (_, c) = timeline(&s, &BTreeMap::new()).unwrap();
    let x = (4. + 1.2 * 1.15) / (1. + 1.2 * 1.15 * 1.15);
    assert!((c[0].end - x).abs() < 1e-10);
    assert!((c[1].end - c[1].start - 1.15 * x).abs() < 1e-10);
}
#[test]
fn audio_shorter_than_reading_floor_reorders_dag() {
    let mut a = cue("read", 2.);
    a.narration_span = Some("word".into());
    let mut b = cue("next", 1.);
    b.after = vec!["read".into()];
    let mut beat = beat("phrase", "Setup", vec![a, b]);
    beat.caption = "0123456789 abcdefghijklmnopqrstuv".into();
    let (_, c) = timeline(
        &scene(vec![beat]),
        &BTreeMap::from([(
            "word".into(),
            AudioAnchor {
                start: 1.,
                end: 1.05,
            },
        )]),
    )
    .unwrap();
    assert_eq!(c[0].start, 1.);
    assert!((c[0].end - c[0].start - c[0].reading_floor).abs() < 1e-10);
    assert_eq!(c[1].start, c[0].end);
}
#[test]
fn time_conflict_returns_actual_cycle() {
    let mut a = cue("a", 1.);
    a.after.push("b".into());
    let mut b = cue("b", 1.);
    b.after.push("a".into());
    let mut c = cue("downstream", 1.);
    c.after.push("a".into());
    let e = timeline(
        &scene(vec![beat("b", "Setup", vec![c, a, b])]),
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(e.code, "E_TIME_INFEASIBLE");
    assert!(!e.metrics["iis"].to_string().contains("downstream"));
}
#[test]
fn reading_floor_conflict_points_at_source() {
    let mut a = cue("too_short", 0.2);
    a.max = 0.2;
    let mut b = beat("tight", "Setup", vec![a]);
    b.caption = "Material to read before the next cue.".into();
    let e = timeline(&scene(vec![b]), &BTreeMap::new()).unwrap_err();
    assert_eq!(e.beat_id.as_deref(), Some("tight"));
    assert_eq!(e.metrics["iis"].as_array().unwrap().len(), 2);
}
#[test]
fn published_example_generates_random_seekable_animated_world() {
    let s = noema_dsl::parse(include_str!("../../../examples/eigenvector.noema")).unwrap();
    let ir = solve(&s, &BTreeMap::new()).unwrap();
    assert_eq!(ir.phrase_barriers.len(), 1);
    assert!(!ir.content_hash.is_empty());
    let a = eval(&ir, 0.);
    let b = eval(&ir, ir.cues[0].end);
    let select = |f: FrameScene| {
        f.draws
            .into_iter()
            .find(|d| d.id.math_id == "v0" && d.semantic == "vector")
            .unwrap()
            .shape
    };
    assert_ne!(select(a), select(b));
    let ir2 = solve(&s, &BTreeMap::new()).unwrap();
    assert_eq!(ir.content_hash, ir2.content_hash);
    assert!(ir.tracks.iter().any(|t| t.keys[0].draw.id.math_id == "v"));
    let mut copy = ir;
    verify(&mut copy).unwrap();
}
