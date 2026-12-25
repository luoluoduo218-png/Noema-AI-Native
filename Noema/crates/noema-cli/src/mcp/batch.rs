//! Edits live outside the immutable manifest. No job exists until the entire
//! merged request resolves and the original evidence survives comparison.
use super::*;
use std::time::{SystemTime, UNIX_EPOCH};
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn hash(value: &Json) -> EngineResult<String> {
    let data = serde_json::to_vec(value).map_err(|e| invalid(e.to_string()))?;
    if data.len() > 31 << 20 {
        return Err(invalid("batch exceeds 31 MiB"));
    }
    Ok(blake3::hash(&data).to_hex().to_string())
}
fn parent(dir: &Path) -> EngineResult<String> {
    let recipe = dir.join("recipe.json");
    hash(&json!([
        dir.file_name().unwrap().to_str(),
        project::digest(&dir.join("project.json"))?,
        if recipe.exists() {
            Some(project::digest(&recipe)?)
        } else {
            None
        }
    ]))
}
fn merge(target: &mut Json, updates: Json, depth: u8) {
    if depth > 0 && updates.is_object() && target.is_object() {
        for (key, value) in updates.as_object().unwrap() {
            if value.is_null() {
                target.as_object_mut().unwrap().remove(key);
            } else {
                merge(&mut target[key], value.clone(), depth - 1)
            }
        }
    } else {
        *target = updates
    }
}
fn trim(dir: &Path, current: &str) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut keep = vec![];
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy() == format!("pending-{current}.json")
            || !entry.file_name().to_string_lossy().starts_with("pending-")
        {
            continue;
        }
        if let Ok(m) = path.symlink_metadata() {
            if !m.is_file() {
                continue;
            }
            let age = m
                .modified()
                .ok()
                .and_then(|v| v.elapsed().ok())
                .unwrap_or_default()
                .as_secs();
            if age > 3600 {
                let _ = fs::remove_file(path);
            } else {
                keep.push((age, path));
            }
        }
    }
    keep.sort();
    for (_, path) in keep.into_iter().skip(7) {
        let _ = fs::remove_file(path);
    }
}
pub(super) fn apply(local: &Local, mut request: Patch) -> EngineResult<Reply> {
    local.current()?;
    let output = &local.output;
    let dir = local.draft_dir(&request.job_id)?;
    let guard = project::guard(&dir, "edits.lock")?;
    let fingerprint = parent(&dir)?;
    let token = request.pending_id.take();
    let mut data = serde_json::to_value(&request).map_err(|e| invalid(e.to_string()))?;
    data.as_object_mut().unwrap().retain(|_, v| !v.is_null());
    if let Some(id) = token.as_deref() {
        if id.len() != 64 || !id.bytes().all(|v| v.is_ascii_hexdigit()) {
            return Err(invalid("invalid pending_id"));
        }
        let saved = project::read_json(&dir.join(format!("pending-{id}.json")))
            .map_err(|_| invalid("unknown or expired pending_id for this parent"))?;
        if saved["parent"] != fingerprint
            || saved["until"].as_u64().unwrap_or(0) < now()
            || hash(&json!([fingerprint, saved["request"]]))? != id
        {
            return Err(invalid("pending_id expired or parent snapshot changed"));
        }
        let mut base = saved["request"].clone();
        for (k, v) in data.as_object().unwrap() {
            let depth = match k.as_str() {
                "changes" => 2,
                "parameters" => 1,
                _ => 0,
            };
            merge(&mut base[k], v.clone(), depth);
        }
        if let Some(changes) = base.get_mut("changes").and_then(Json::as_object_mut) {
            changes.retain(|_, v| !v.as_object().is_some_and(|o| o.is_empty()));
        }
        for field in ["changes", "parameters"] {
            if base[field].as_object().is_some_and(|m| m.is_empty()) {
                base.as_object_mut().unwrap().remove(field);
            }
        }
        data = base;
        request = serde_json::from_value(data.clone()).map_err(|e| invalid(e.to_string()))?;
    }
    // Pending corrections keep the original selection. It never enters the
    // project signature or the immutable render inputs.
    let shots = request.shots.take();
    let id = hash(&json!([fingerprint, data]))?;
    let ticket = match super::resolve_patch(local, request, &dir).and_then(|p| {
        local.current()?;
        project::revision::reserve(output, &p, None, Some(&dir))
    }) {
        Ok(p) => p,
        Err(mut e) => {
            project::store(
                &dir,
                &format!("pending-{id}.json"),
                &json!({"parent":fingerprint,"until":now()+3600,"request":data}),
            )?;
            trim(&dir, &id);
            e.metrics.insert("pending_id".into(), json!(id));
            e.metrics.insert("parent".into(), json!(&fingerprint[..16]));
            e.metrics.insert("next".into(),json!("same job_id and pending_id, send only corrected fields. null drops a pending edit"));
            return Err(e);
        }
    };
    drop(guard);
    local.overview(ticket, shots)
}
