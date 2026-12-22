use noema_dsl::{migrate, parse};
use noema_ir::Value;

const EXAMPLE: &str = include_str!("../../../examples/eigenvector.noema");
#[test]
fn complete_rfc_source_survives_migration_without_losing_data() {
    let scene = parse(EXAMPLE).unwrap();
    assert_eq!(scene.beats.len(), 2);
    assert_eq!(scene.equations.len(), 3);
    assert_eq!(
        scene.world["A"].value,
        Value::Matrix(vec![vec![4., 1.], vec![2., 3.]])
    );
    assert_eq!(scene.beats[0].cues[1].after, ["apply_A"]);
    assert!(scene.beats[1].cues.iter().all(|c| c.after.is_empty()));
    assert_eq!(
        scene.beats[0].cues[0].narration_span.as_deref(),
        Some("span_01")
    );
    let migrated = migrate(EXAMPLE).unwrap();
    assert_eq!(scene, parse(&migrated).unwrap());
    assert_eq!(migrated, migrate(&migrated).unwrap());
    assert!(migrated.contains("// Settle = Phrase Barrier"));
}
#[test]
fn checks_bad_assertions_shapes_rewrites_and_version() {
    assert_eq!(
        parse(&EXAMPLE.replace("[50deg, 130deg]", "[1deg, 2deg]"))
            .unwrap_err()
            .code,
        "E_MATH_ASSERTION"
    );
    assert_eq!(
        parse(&EXAMPLE.replace("(@A - @lambda * I)", "(@A + @lambda * I)"))
            .unwrap_err()
            .code,
        "E_REWRITE_UNVERIFIED"
    );
    assert_eq!(
        parse(&EXAMPLE.replace("\"0.1\"", "\"99.0\""))
            .unwrap_err()
            .code,
        "E_DSL_VERSION"
    );
    assert_eq!(
        parse(&EXAMPLE.replace("vec [e1, e2]", "vec [e1]"))
            .unwrap_err()
            .code,
        "E_DIMENSION"
    );
    assert!(parse(&EXAMPLE.replace("range(1.0s, 2.4s, pref: 1.5s)", "2.0s")).is_err());
    assert!(parse(&EXAMPLE.replace("v0, e1, e2]", "bad, e1, e2]")).is_err());
}
#[test]
fn migration_renames_only_legacy_beat_fields() {
    let s = EXAMPLE.replace("phrasing:", "phrase:");
    assert!(migrate(&s).unwrap().contains("phrasing: Settle"));
    assert!(parse(&s.replace("\"0.1\"", "\"0.2\"")).is_err());
}
#[test]
fn math_world_curves_assertions_and_mesh() {
    let s = r#"dsl_version="0.2" scene "test" {
      world { expr f=x^2 + 1  expr df=derivative(f,x) scalar slope_at=slope(f,x,3)
      curve c=sample_curve(f,x,0,1,3) vec p=[1,2] assert on_curve(p,f)
      assert equal(slope_at,6) mesh m=triangle_mesh([[0,0,0],[0,1,0],[1,0,0]],[[0,1,2]]) }
      beat a {slot.canvas:[c,m] }
    }"#;
    let r = parse(s).unwrap();
    assert_eq!(
        r.world["c"].value,
        Value::Polyline(vec![[0., 1.], [0.5, 1.25], [1., 2.]])
    );
}
#[test]
fn nested_cue_dag_joins_parallel_frontier() {
    let s = r#"dsl_version="0.2" scene "s" {world {vec v=[1,0]} beat a { seq {
    cue a {} par { cue b {} cue c {} } cue d { focus([v]) } } } }"#;
    let r = parse(s).unwrap();
    assert_eq!(r.beats[0].cues[3].after, ["b", "c"]);
    assert_eq!(
        parse(&s.replace("cue a {}", "cue a (after: d) {}"))
            .unwrap_err()
            .code,
        "E_CUE_CYCLE"
    );
    assert_eq!(
        parse(&s.replace("cue a {}", "cue a (after: typo) {}"))
            .unwrap_err()
            .code,
        "E_CUE_REFERENCE"
    );
}

#[test]
fn bundled_teaching_skill_emits_an_executable_script() {
    let s = include_str!("../../../examples/pedagogy-eigenvector.noema");
    let scene = parse(s).unwrap();
    assert_eq!(scene.beats.len(), 4);
    assert_eq!(scene.beats[2].slots["before"].len(), 4);
    assert!(scene.equations["eq3"].contains(" * I"));
    assert!(scene.beats[3]
        .cues
        .last()
        .unwrap()
        .actions
        .iter()
        .any(|a| a.kind == "reveal_steps" && a.stagger == Some(0.45)));
    assert_eq!(parse(&migrate(s).unwrap()).unwrap(), scene);
}
