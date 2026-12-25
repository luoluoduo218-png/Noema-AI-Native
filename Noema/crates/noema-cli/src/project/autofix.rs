//! Unambiguous authoring conveniences. Never infer evidence, resize a grid,
//! resample values or adjust an explicit duration to make a check pass.
use super::*;

pub(super) fn grid_candidate(c: &Json) -> bool {
    let model = &c["component"];
    let Some(key) = grid_field(model) else {
        return false;
    };
    model[key].is_array() && (model.get("grid").is_none() || model[key][0].is_array())
}

fn grid_field(model: &Json) -> Option<&'static str> {
    match model["kind"].as_str()? {
        "image" => Some("pixels"),
        "surface" => Some("heights"),
        _ => None,
    }
}

pub(super) fn grid(c: &mut Json, log: &mut Json) {
    let model = &mut c["component"];
    let Some(key) = grid_field(model) else { return };
    let Some(values) = model[key].as_array() else {
        return;
    };
    let matrix = values.first().is_some_and(Json::is_array);
    if !matrix && model.get("grid").is_some() {
        return;
    }
    let n = if matrix {
        values.len()
    } else {
        values.len().isqrt()
    };
    let image = key == "pixels";
    if n < 2
        || n > if image { 1024 } else { 512 }
        || image && !n.is_power_of_two()
        || model
            .get("grid")
            .is_some_and(|v| v.as_u64() != Some(n as u64))
    {
        return;
    }
    if matrix {
        if !values.iter().all(|v| {
            v.as_array()
                .is_some_and(|row| row.len() == n && row.iter().all(Json::is_number))
        }) {
            return;
        }
        let rows = std::mem::take(model[key].as_array_mut().unwrap());
        model[key] = Json::Array(
            rows.into_iter()
                .flat_map(|v| match v {
                    Json::Array(r) => r,
                    _ => unreachable!(),
                })
                .collect(),
        );
        log["row_major"] = json!(key);
    } else if values.len() != n * n || !values.iter().all(Json::is_number) {
        return;
    }
    if model.get("grid").is_none() {
        model["grid"] = json!(n);
        log["grid"] = json!(n);
    }
}

// Only a flexible reading-time estimate may grow. Keep timed claims and
// dependent timelines stable. Refuse large increases in export work.
pub(super) fn pace(c: &Json, base: f64, fps: f64, log: &mut Json) -> f64 {
    if c["checks"].as_array().is_some_and(|a| {
        a.iter()
            .any(|p| p.get(0).or_else(|| p.get("at")).and_then(Json::as_f64) != Some(0.))
    }) {
        return base;
    }
    let m = &c["component"];
    let (code, frames) = match m["kind"].as_str() {
        Some("epicycles") => {
            let n = m["counts"].as_array().map_or(0, Vec::len) as f64;
            if n <= base {
                return base;
            }
            // One extra sample also keeps stage boundaries off exact ties.
            ("unseen_stages", n + 1.)
        }
        Some("rotation" | "signal") => {
            let freq = if m["kind"] == "rotation" {
                m["turns"].as_f64().unwrap_or(1.).abs()
            } else {
                m["terms"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(128)
                    .filter(|t| t.get(0).and_then(Json::as_f64) != Some(0.))
                    .filter_map(|t| t.get(1)?.as_f64())
                    .map(f64::abs)
                    .fold(0., f64::max)
            };
            if freq * 2. < base {
                return base;
            }
            ("motion_alias", (freq * 2.).floor() + 1.)
        }
        _ => return base,
    };
    if frames > base && frames - base <= fps && frames <= 3600. * fps {
        log[code] = json!({"from_frames":base as u64,"to_frames":frames as u64});
        frames
    } else {
        base
    }
}

/// Fixed dictionary, only used for native probes and only for a metric
/// actually returned by that component. No fuzzy matching or expression edits.
pub(super) fn metric<'a>(name: &'a str, values: &BTreeMap<String, f64>) -> &'a str {
    if name.len() > 64 || values.contains_key(name) {
        return name;
    }
    let canonical = super::schema::canonical(name);
    if values.contains_key(canonical) {
        canonical
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_complete_squares_have_one_lossless_shape() {
        let raw = json!({"kind":"surface","heights":[[0.,1.],[-1.,0.]]});
        let p = Project::resolve(raw.clone(), None).unwrap();
        assert_eq!(p.adjustments["lesson"]["grid"], 2);
        let snapshot = serde_json::to_value(&p).unwrap();
        assert_eq!(
            snapshot["chapters"][0]["component"]["heights"],
            json!([0., 1., -1., 0.])
        );
        let tmp = tempfile::tempdir().unwrap();
        let path = create(tmp.path(), &p).unwrap();
        let edited = recipe::editable(&path).unwrap();
        assert!(edited["chapters"][0]["component"]["heights"][0].is_array());
        for (field, value) in [
            ("grid", json!(3)),
            ("auto_repair", json!(false)),
            ("heights", json!([[0., 1.], [0.]])),
        ] {
            let mut invalid = raw.clone();
            invalid[field] = value;
            assert!(Project::resolve(invalid, None).is_err());
        }
    }
    #[test]
    fn auto_pace_never_changes_fixed_times_or_moves_checked_observations() {
        let mut raw = json!({"kind":"rotation","seconds":"auto","turns":6,"fps":4});
        let get = |r: Json| Project::resolve(r, None).unwrap().chapters[0].seconds;
        assert_eq!(get(raw.clone()), 3.25);
        raw["turns"] = json!(12);
        assert_eq!(get(raw.clone()), 3.);
        raw["turns"] = json!(6);
        raw["seconds"] = json!(3);
        assert_eq!(get(raw.clone()), 3.);
        raw["seconds"] = json!("auto");
        raw["checks"] = json!([[0.5, "re", 1, 0.01]]);
        assert_eq!(get(raw.clone()), 3.);
        raw["checks"] = json!([[3., "re", 1, 0.01]]);
        raw["seconds"] = json!(3);
        assert!(Project::resolve(raw, None).is_err());
    }
}
