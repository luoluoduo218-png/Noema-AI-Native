use std::collections::BTreeMap;

const SCENE: &str = r#"dsl_version="0.2" scene "Read the support" {
 world {
   dist d = beta(a:2,b:5)
   curve pdf = density(d,from:0,to:1)
   axes ax = axes_2d(x:[-4,9],y:[0,3],step:1)
 }
 beat compare { subject: read_x(@pdf) slot.canvas:[ax,pdf] }
}"#;

#[test]
fn small_subject_hint_measures_the_requested_axis_in_its_panel() {
    let solve =
        |s: &str| noema_solver::solve(&noema_dsl::parse(s).unwrap(), &BTreeMap::new()).unwrap();
    let scene = solve(SCENE);
    let warnings: Vec<_> = scene
        .diagnostics
        .iter()
        .filter(|d| d.code == "W_SMALL_SUBJECT")
        .collect();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].metrics["subject"], "pdf");
    assert_eq!(warnings[0].metrics["panel"], "canvas");
    assert!(warnings[0].metrics["fraction"].as_f64().unwrap() < 0.1);
    for control in [
        SCENE.replace("subject: read_x(@pdf)", ""),
        SCENE.replace("read_x", "read_y"),
        SCENE.replace("[-4,9]", "[0,1]"),
    ] {
        assert!(!solve(&control)
            .diagnostics
            .iter()
            .any(|d| d.code == "W_SMALL_SUBJECT"));
    }
}

#[test]
fn reject_missing_or_nonvisual_subjects() {
    for bad in [
        SCENE.replace("@pdf", "@typo"),
        SCENE.replace("ax,pdf", "ax"),
        SCENE.replace("@pdf", "@d").replace("ax,pdf", "ax,pdf,d"),
    ] {
        assert!(noema_dsl::parse(&bad).is_err());
    }
}
