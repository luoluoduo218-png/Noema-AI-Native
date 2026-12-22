use noema_solver::{solve, solve_incremental, EditCache};
use std::collections::BTreeMap;

const SCENE: &str = r#"dsl_version="0.2"
scene "Demo" {
world {
    param u:f64=0
    readout time=u as "t"
    readout total=u*2 as "N_(x)"
    readout power=u^2 as "N_(y)"
    fn x(s)=cos(2*s*u)
    fn y(s)=sin(3*s*u)
    axes ax=axes_2d(x:[-2,2],y:[-2,2],step:1,labels:true)
    curve trail=parametric(x,y,t:[0,2*pi])
}
beat first(template:split_canvas_derivation(56%,44%),phrasing:Settle){
    slot.canvas:[ax,trail] slot.formula:[u,power,total,time]
    cue move {sweep(@u,to:1)}
}
beat middle(template:split_canvas_derivation(56%,44%),phrasing:Settle){
    slot.canvas:[ax,trail] slot.formula:[time,total,power]
    caption:"First"
    cue hold {pulse(@trail)}
}
beat last(template:split_canvas_derivation(56%,44%),phrasing:Settle){
    slot.canvas:[ax,trail] slot.formula:[u]
    cue finish {pulse(@trail)}
}
}"#;
fn compare(source: &str, cache: &mut EditCache) {
    let scene = noema_dsl::parse(source).unwrap();
    let a = solve_incremental(&scene, &BTreeMap::new(), cache).unwrap();
    let b = solve(&scene, &BTreeMap::new()).unwrap();
    assert_eq!(a.content_hash, b.content_hash);
    assert_eq!(a, b);
}

#[test]
fn edits_match_cold_solves_including_transitions_and_numeric_assets() {
    let mut cache = EditCache::default();
    compare(SCENE, &mut cache);
    assert!(cache.reused.is_empty());
    let replacement = SCENE.replace("[time,total,power]", "[power,time]");
    compare(&replacement, &mut cache);
    assert_eq!(cache.rebuilt, ["middle"]);
    compare(&replacement.replace("First", "Second"), &mut cache);
    assert_eq!(cache.rebuilt, ["middle"]);
    let alias = replacement
        .replace("First", "Second")
        .replace("\"t\"", "\"t/(2 pi)\"");
    compare(&alias, &mut cache);
    assert_eq!(cache.reused, ["last"]);
    compare(&alias.replace("to:1", "to:1.7"), &mut cache);
    assert!(cache.reused.is_empty());
    compare(SCENE, &mut cache);
    compare(SCENE, &mut cache);
    assert_eq!(cache.reused.len(), 3);
}
#[test]
fn failed_edit_cannot_poison_last_successful_generation() {
    let mut cache = EditCache::default();
    compare(SCENE, &mut cache);
    let mut scene = noema_dsl::parse(SCENE).unwrap();
    scene.beats[1]
        .slots
        .get_mut("formula")
        .unwrap()
        .push("missing".into());
    assert!(solve_incremental(&scene, &BTreeMap::new(), &mut cache).is_err());
    compare(SCENE, &mut cache);
    assert!(cache.rebuilt.is_empty());
}

#[test]
fn parameter_curve_refines_high_frequency_and_retains_endpoints() {
    let f = |expr| noema_math::FieldKernel::new(&["s".into()], expr, &BTreeMap::new()).unwrap();
    let path = |x, y| {
        let mut runs = noema_ir::sample_plot(
            Some(&f(x)),
            &f(y),
            [0., std::f64::consts::TAU],
            &[],
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(runs.omitted_intervals, 0);
        assert_eq!(runs.paths.len(), 1);
        runs.paths.pop().unwrap()
    };
    let line = path("s", "s");
    assert!(line.len() < 100);
    let circle = path("cos(7*s)", "sin(7*s)");
    assert!(circle.len() > 129 && circle.len() <= 4129);
    assert_eq!(circle[0], [1., 0.]);
    assert!(circle.last().unwrap()[1].abs() < 1e-10);
    for pair in circle.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let error = 1. - libm::hypot(a[0].midpoint(b[0]), a[1].midpoint(b[1]));
        assert!(error <= 0.000351, "chord error {error}");
    }
    // Seed endpoints and midpoints alias exactly at this frequency.
    let repeated = path("cos(64*s)", "sin(64*s)");
    assert!(repeated.iter().any(|p| p[0] < -0.99));
    assert!(repeated.len() <= 4129);
}
