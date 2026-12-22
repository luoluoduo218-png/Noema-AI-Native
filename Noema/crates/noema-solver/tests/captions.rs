use noema_ir::eval;
use std::collections::BTreeMap;

const SCENE: &str = r#"dsl_version="0.2" scene "Captions" {
  world { vec v=[1,1] }
  beat first { caption:"Main" slot.canvas:[v]
    cue intro (duration:range(1s,1s,pref:1s)) {}
    cue detail (duration:range(1s,1s,pref:1s)) { caption:"Cue" }
    cue hold (duration:range(1s,1s,pref:1s)) {}
  }
  beat second { slot.canvas:[v] cue blank {} }
}"#;
#[test]
fn exact_caption_boundaries_use_one_caption_in_queries_and_renderers() {
    let ir = noema_solver::solve(&noema_dsl::parse(SCENE).unwrap(), &BTreeMap::new()).unwrap();
    for (t, expect) in [
        (0., Some("Main")),
        (0.99999, Some("Main")),
        (1., Some("Cue")),
        (1.99999, Some("Cue")),
        (2., Some("Main")),
        (3., None),
        (ir.duration, None),
    ] {
        assert_eq!(ir.caption_at(t), expect);
        let frame = eval(&ir, t);
        let visible: Vec<_> = frame
            .draws
            .iter()
            .filter(|d| d.semantic == "caption")
            .collect();
        assert_eq!(visible.len(), usize::from(expect.is_some()));
        if let Some(span) = ir.caption_span_at(t) {
            assert_eq!(*visible[0], span.lines[0])
        }
    }
}

#[test]
fn concurrent_captions_name_both_cues_and_beat() {
    let src = r#"dsl_version="0.2" scene "Test" {world {vec v=[1,1]} beat test {slot.canvas:[v] par {cue a {caption:"one"} cue b {caption:"two"}}}}"#;
    let err = noema_solver::solve(&noema_dsl::parse(src).unwrap(), &BTreeMap::new()).unwrap_err();
    assert_eq!(err.code, "E_CAPTION_OVERLAP");
    assert_eq!(err.beat_id.as_deref(), Some("test"));
}

#[test]
fn inherited_caption_can_outlive_short_intro() {
    let src = SCENE
        .replace("Main", "A caption that spans the intro.")
        .replace(
            "cue intro (duration:range(1s,1s,pref:1s))",
            "cue intro (duration:range(0.3s,0.3s,pref:0.3s))",
        )
        .replace(" { caption:\"Cue\" }", " {}");
    assert!(noema_solver::solve(&noema_dsl::parse(&src).unwrap(), &BTreeMap::new()).is_ok());
}

#[test]
fn empty_override_suppresses_one_interval_and_long_chinese_wraps() {
    let text = "\u{6bd4}\u{8f83}\u{4e24}\u{4e2a}\u{56fe}\u{5f62}\u{5728}\u{6c34}\u{5e73}\u{65b9}\u{5411}\u{4e0a}\u{7684}\u{957f}\u{5ea6}\u{3002}";
    let source = SCENE
        .replace(r#"scene "Captions""#, r#"scene "Captions" (aspect:1:2)"#)
        .replace("Main", text)
        .replace("Cue", "")
        .replace("range(1s,1s,pref:1s)", "range(4s,4s,pref:4s)");
    let ir = noema_solver::solve(&noema_dsl::parse(&source).unwrap(), &BTreeMap::new()).unwrap();
    assert!(ir.caption_span_at(0.).unwrap().lines.len() > 1);
    assert!(ir.caption_span_at(4.).is_none());
    assert_eq!(ir.caption_at(8.), Some(text));
}
