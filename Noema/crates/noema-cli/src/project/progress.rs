use super::*;
pub(super) fn progress(dir: &Path, s: &Json) -> Result<()> {
    store(
        dir,
        "progress.json",
        &json!({"status":s["status"],"phase":s["phase"],"completed":s["completed"],"total":s["total"],"active":s["active"]}),
    )
}
pub fn queue(dir: &Path, total: usize) -> Result<()> {
    let s = json!({"status":"queued","total":total,"completed":0,"phase":"launch"});
    store(dir, "state.json", &s)?;
    progress(dir, &s)
}
pub(super) fn interrupted(dir: &Path, s: &Json) -> bool {
    let stale = match s["status"].as_str() {
        Some("queued") => dir
            .join("state.json")
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|v| v.as_secs() >= 30),
        Some("running") => true,
        _ => false,
    };
    stale && lock(dir).is_ok()
}
pub fn working(dir: &Path) -> Result<bool> {
    let Ok(s) = read_json(&dir.join("progress.json")) else {
        return Ok(matches!(
            state(dir)?["status"].as_str(),
            Some("queued" | "running")
        ));
    };
    if !matches!(s["status"].as_str(), Some("queued" | "running")) {
        return Ok(false);
    }
    if interrupted(dir, &s) {
        return Ok(matches!(
            state(dir)?["status"].as_str(),
            Some("queued" | "running")
        ));
    }
    Ok(true)
}
pub fn stopped(dir: &Path, detail: &str) -> Result<()> {
    let _lock = lock(dir)?;
    let mut s = read_json(&dir.join("state.json"))?;
    if matches!(s["status"].as_str(), Some("queued" | "running")) {
        let mut e = err("worker stopped before completion");
        e.metrics.insert("first_failure".into(),json!({"stage":s["phase"],"detail":detail.chars().take(160).collect::<String>(),"action":"resume stopped job"}));
        s["status"] = json!("interrupted");
        s["error"] = json!(e);
        store(dir, "state.json", &s)?;
        progress(dir, &s)?;
    }
    Ok(())
}
