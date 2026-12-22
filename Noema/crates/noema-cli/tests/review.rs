use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn review(source: &Path, args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_noema"))
        .arg("review")
        .arg(source)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn edited_captions_callouts_and_parameters_invalidate_their_affected_checks() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("lesson.noema");
    let cache = temp.path().join("cache");
    let cached = ["--cache-dir", cache.to_str().unwrap(), "--measure", "p"];
    let mut lesson = String::from(
        "dsl_version=\"0.2\" scene \"Review\" { world { vec v=[1,0.5] param p:f64=0 }",
    );
    for i in 0..5 {
        let actions = if i == 2 {
            r#"callout(@v,text:"Tip",side:right) sweep(@p,to:1)"#
        } else {
            ""
        };
        lesson += &format!(
            r#" beat b{i} (template:top_formula_bottom_visual,phrasing:Settle) {{
            slot.banner:@p slot.canvas:[v] caption:"Beat {i}" cue c{i} (duration:range(3s,3s,pref:3s)) {{ {actions} }} }}"#
        );
    }
    lesson.push('}');
    fs::write(&source, &lesson).unwrap();
    let cold = review(&source, &cached);
    assert_eq!(cold["checked_beats"], 5);
    let warm = review(&source, &cached);
    assert_eq!(warm["cached_beats"], 5);
    assert_eq!(warm["evaluated_times"], 0);
    for (old, new) in [
        ("Beat 2", "The arrow"),
        ("side:right", "side:left"),
        ("to:1", "to:0.5"),
    ] {
        lesson = lesson.replace(old, new);
        fs::write(&source, &lesson).unwrap();
        let edited = review(&source, &cached);
        assert!(edited["cached_beats"].as_u64().unwrap() > 0, "{old}");
        assert!(edited["checked_beats"].as_u64().unwrap() > 0, "{old}");
        let fresh = review(&source, &["--no-cache", "--measure", "p"]);
        for field in ["ok", "findings", "diagnostics", "measurements"] {
            assert_eq!(edited[field], fresh[field], "{old}: {field}");
        }
    }
    let sheet = temp.path().join("evidence.png");
    let focused = review(
        &source,
        &[
            "--no-cache",
            "--beat",
            "b2",
            "--contact-sheet",
            sheet.to_str().unwrap(),
        ],
    );
    assert_eq!(focused["checked_beats"], 1);
    assert_eq!(focused["evidence"][0]["row"], 1);
    assert!(sheet.is_file());
}
