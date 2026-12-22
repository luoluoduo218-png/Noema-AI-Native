use serde_json::Value;
use std::{path::Path, process::Command};

#[test]
fn export_manifest_reports_the_actual_bounded_stream() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let movie = tmp.path().join("clip.mp4");
    let manifest = tmp.path().join("manifest.json");
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/probability.noema");
    let out = Command::new(env!("CARGO_BIN_EXE_noema"))
        .arg("export")
        .arg(src)
        .args([
            "--fps",
            "4",
            "--width",
            "320",
            "--render-budget-mib",
            "1",
            "--manifest",
        ])
        .arg(&manifest)
        .arg("-o")
        .arg(&movie)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let record: Value = serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
    let stats = &record["stream"];
    assert_eq!(stats["budget_bytes"], 1 << 20);
    assert!(stats["rgba_bytes"].as_u64().unwrap() <= 1 << 20);
    assert!(stats["frames"].as_u64().unwrap() <= record["frames"].as_u64().unwrap());
    assert!(stats["export_s"].as_f64().unwrap() >= stats["elapsed_s"].as_f64().unwrap());
    assert!(movie.is_file());
}
