//! Daily authoring contract at the CLI boundary.
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn invoke(root: &Path, args: &[&str]) -> Value {
    let run = Command::new(env!("CARGO_BIN_EXE_noema"))
        .current_dir(root)
        .args(["film", "film.json"])
        .args(args)
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
    serde_json::from_slice(&run.stdout).unwrap()
}

#[test]
fn one_file_review_and_verified_trace_reuse() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let chapters: Vec<_> = (0..5)
        .map(|i| {
            json!({
                "id":format!("r{i}"), "seconds":1, "component":{"kind":"rotation"},
                "checks":[{"at":0.5,"metric":"re","value":-1,"tolerance":0.00001}]
            })
        })
        .collect();
    fs::write(
        dir.join("film.json"),
        json!({"fps":10,"width":320,
        "require_evidence":true,"chapters":chapters})
        .to_string(),
    )
    .unwrap();
    let d = invoke(dir, &["draft", "-o", "sheet.png"]);
    assert_eq!(d["tiles"].as_array().unwrap().len(), 5);
    assert!(d.get("next_offset").is_none());
    assert_eq!(
        tiny_skia::Pixmap::load_png(dir.join("sheet.png"))
            .unwrap()
            .height(),
        5 * 225
    );
    let trace = invoke(dir, &["finish", "--trace"]);
    assert_eq!(trace["next"], "deliver");
    assert_eq!(trace["decoded_frames"], 50);
    let again = invoke(dir, &["finish"]);
    assert_eq!(again["job_id"], trace["job_id"]);
    assert_eq!(again["reused_master"], true);
    let other = invoke(dir, &["finish", "--trace"]);
    assert_ne!(other["job_id"], trace["job_id"]);
    assert_eq!(invoke(dir, &["finish"])["job_id"], trace["job_id"]);
    // A bad file must not be accepted from the measured or ordinary cache.
    fs::write(trace["video"].as_str().unwrap(), b"broken").unwrap();
    let repaired = invoke(dir, &["finish"]);
    assert_ne!(repaired["job_id"], trace["job_id"]);
    assert_eq!(repaired["decoded_frames"], 50);
    assert_eq!(repaired["next"], "deliver");
}

#[test]
fn missing_math_evidence_cannot_get_a_clean_receipt() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    fs::write(
        dir.join("film.json"),
        json!({"fps":10,"width":320,
        "chapters":[{"id":"missing","seconds":1,"component":{"kind":"rotation"}}]})
        .to_string(),
    )
    .unwrap();
    invoke(dir, &["draft"]);
    let out = invoke(dir, &["finish"]);
    assert_eq!(out["next"], "review", "{out}");
    assert_eq!(out["unverified_chapters"], json!(["missing"]));
}
