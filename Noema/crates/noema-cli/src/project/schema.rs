use super::*;
const INPUTS: &str = include_str!("inputs.json");
pub(super) fn table() -> &'static Json {
    static TABLE: std::sync::OnceLock<Json> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| serde_json::from_str(INPUTS).expect("built-in schema"))
}
pub(super) fn canonical(name: &str) -> &str {
    if name.len() > 64 {
        return name;
    }
    let key = name.trim().to_ascii_lowercase();
    let aliases = &table()["aliases"];
    if let Some(alias) = aliases[&key].as_str() {
        return alias;
    }
    aliases
        .as_object()
        .unwrap()
        .values()
        .filter_map(Json::as_str)
        .chain(["radius", "rms", "value", "components"])
        .find(|s| *s == key)
        .unwrap_or(name.trim())
}
pub(super) fn symbolic(c: &Json) -> bool {
    c["focus"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|v| v.is_object() || v.is_string())
        || c["checks"].as_array().into_iter().flatten().any(|v| {
            v.get("at")
                .or_else(|| v.get(0))
                .is_some_and(|t| t.is_string() || t.is_object())
        })
}
pub(super) fn numeric(v: &Json, fps: f64) -> Option<f64> {
    v.as_f64()
        .or_else(|| Some(v["frame"].as_u64()? as f64 / fps))
}
pub(super) fn resolve(c: &mut Json, fps: u32) -> Result<()> {
    if !symbolic(c) {
        return Ok(());
    }
    let duration = if c["sketch"].is_object() {
        c["sketch"]["seconds"].as_f64().unwrap_or(5.) + 1.
    } else if c["source"].is_string() {
        0.
    } else {
        c["seconds"].as_f64().unwrap_or_else(seconds)
    };
    if duration == 0. {
        // The closing frame is mandatory even when DSL duration is unknown.
        if let Some(a) = c.get_mut("focus").and_then(Json::as_array_mut) {
            a.retain(|v| v != "last");
        }
    }
    let id = c["id"].clone();
    let resolve = |t: &mut Json, path: String| -> Result<()> {
        if t.is_number() {
            return Ok(());
        }
        let frame = match t.as_str() {
            Some("first") => Some(0),
            Some("last") if duration > 0. => {
                Some(FrameClock::new(duration, fps).map_err(err)?.frames as u64 - 1)
            }
            _ if t.as_object().is_some_and(|o| o.len() == 1) => t["frame"].as_u64(),
            _ => None,
        }
        .filter(|&f| f < 216000)
        .ok_or_else(|| {
            err(format!(
                "{id}.{path} use seconds, first, last (timed scenes) or {{frame:N}}"
            ))
        })?;
        *t = json!(frame as f64 / fps as f64);
        Ok(())
    };
    for (i, v) in c
        .get_mut("focus")
        .and_then(Json::as_array_mut)
        .into_iter()
        .flatten()
        .enumerate()
    {
        resolve(v, format!("focus[{i}]"))?;
    }
    for (i, v) in c
        .get_mut("checks")
        .and_then(Json::as_array_mut)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let t = if v.is_array() {
            v.get_mut(0)
        } else {
            v.get_mut("at")
        };
        if let Some(t) = t {
            resolve(t, format!("checks[{i}].at"))?;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frozen_targets_follow_the_declared_clock_across_revisions() {
        let mut raw = json!({"kind":"rotation","seconds":2,"fps":10,"checks":[
            ["last","re",1,0], {"at":{"frame":3},"metric":"im","value":0,"tolerance":1e-6},
            [0.5,"re",0,1e-6]
        ]});
        let prev = Project::resolve(raw.clone(), None).unwrap();
        raw["seconds"] = json!(4);
        raw["fps"] = json!(20);
        let now = Project::resolve(raw.clone(), None).unwrap();
        assert_ne!(prev.chapters[0].checks[0].at, now.chapters[0].checks[0].at);
        author::protect(&prev, &now).unwrap();
        for (index, key, value) in [(0, 0, json!(3.95)), (0, 2, json!(-1)), (2, 0, json!(0.6))] {
            let mut altered = raw.clone();
            altered["checks"][index][key] = value;
            let next = Project::resolve(altered, None).unwrap();
            assert!(author::protect(&prev, &next).is_err());
        }
    }

    #[test]
    fn resolve_after_timing_and_keep_terminal_math_strict() {
        let mut input = json!({"kind":"rotation","seconds":1.001,"fps":10,"focus":["first","last",{"frame":2}],"checks":[["last","re",1,0]]});
        let p = Project::resolve(input.clone(), None).unwrap();
        assert_eq!(p.chapters[0].focus, [0., 1., 0.2]);
        assert_eq!(p.chapters[0].checks[0].at, 1.);
        input["checks"][0][0] = json!(1.001);
        assert!(Project::resolve(input, None).is_err());
    }
}
