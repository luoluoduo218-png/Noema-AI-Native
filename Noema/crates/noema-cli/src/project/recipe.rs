//! Expand declaration-only helpers before checking. Editable snapshots contain
//! the resolved inline sources, never live author paths or evaluated expressions.
use super::*;
const LIMIT: usize = 32 << 20;
pub(super) fn templates(input: &mut Json) -> Result<Json> {
    let Some(obj) = input.as_object_mut() else {
        return Err(err("expected a project object"));
    };
    let templates = obj.remove("templates").unwrap_or(json!({}));
    let style = obj.remove("style").unwrap_or(json!({}));
    if !templates.is_object()
        || !style.as_object().is_some_and(|m| {
            m.keys()
                .all(|s| matches!(s.as_str(), "accent" | "camera" | "seconds"))
        })
    {
        return Err(err(
            "templates must be an object. Style supports accent, seconds and camera",
        ));
    }
    if let Some(v) = style.get("accent") {
        obj.entry("accent").or_insert_with(|| v.clone());
    }
    if serde_json::to_vec(&style).map_err(err)?.len() > 4096 {
        return Err(err("style exceeds 4 KiB"));
    }
    let mut size = 0;
    if let Some(chapters) = obj.get_mut("chapters").and_then(Json::as_array_mut) {
        if chapters.len() > 128 {
            return Err(err("project exceeds 128 chapters"));
        }
        for c in chapters {
            if let Some(name) = c.as_object_mut().and_then(|m| m.remove("use")) {
                let name = name
                    .as_str()
                    .ok_or_else(|| err("use expects a template name"))?;
                let base = templates
                    .get(name)
                    .and_then(Json::as_object)
                    .ok_or_else(|| err(format!("unknown template {name}")))?;
                if base.contains_key("use") || base.contains_key("id") || base.contains_key("from")
                {
                    return Err(err("templates omit use, id and from"));
                }
                size += serde_json::to_vec(base).map_err(err)?.len();
                if size > LIMIT {
                    return Err(err("template expansion exceeds 32 MiB"));
                }
                let mut result = Json::Object(base.clone());
                if result["custom"].is_string()
                    && c["params"].is_object()
                    && result["params"].is_object()
                {
                    author::merge_params(
                        &mut result,
                        c.as_object_mut().unwrap().remove("params").unwrap(),
                    )?;
                }
                result
                    .as_object_mut()
                    .unwrap()
                    .append(c.as_object_mut().unwrap());
                *c = result;
            }
        }
    }
    Ok(style)
}
fn resolve(v: &mut Json, parameters: &Json, budget: &mut usize) -> Result<()> {
    match v {
        Json::String(s)
            if s.starts_with('$')
                && !s[1..].is_empty()
                && s[1..]
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_') =>
        {
            let new = parameters
                .get(&s[1..])
                .ok_or_else(|| err(format!("undefined parameter {s}")))?;
            *budget = budget
                .checked_sub(serde_json::to_vec(new).map_err(err)?.len())
                .ok_or_else(|| err("expanded parameters exceed 32 MiB"))?;
            *v = new.clone()
        }
        Json::Object(o) => {
            for (k, x) in o {
                if !matches!(
                    k.as_str(),
                    "checks" | "plan" | "expect" | "kind" | "png" | "source" | "path"
                ) {
                    resolve(x, parameters, budget)?;
                }
            }
        }
        Json::Array(a) => {
            for x in a {
                resolve(x, parameters, budget)?;
            }
        }
        _ => {}
    }
    Ok(())
}
pub(super) fn bind(input: &mut Json, edits: &mut BTreeMap<String, Json>) -> Result<Option<Json>> {
    let auto = input.get("auto_repair").is_none_or(|v| v == true);
    let active = input.get("parameters").is_some();
    let dynamic = input["chapters"].as_array().is_some_and(|a| {
        a.iter().any(|c| {
            schema::symbolic(c)
                || c["seconds"].is_object()
                || c["seconds"] == "auto"
                || c["component"]["camera"].is_string()
                || auto && autofix::grid_candidate(c)
        })
    });
    if !active && !dynamic {
        return Ok(None);
    }
    let saved = input.clone();
    let table = input
        .as_object_mut()
        .unwrap()
        .remove("parameters")
        .unwrap_or(json!({}));
    if !table.as_object().is_some_and(|o| {
        o.len() <= 256
            && o.iter().all(|(k, v)| {
                !k.is_empty()
                    && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    && serde_json::to_vec(v).is_ok_and(|b| b.len() <= 4096)
            })
    }) {
        return Err(err(
            "parameters expects up to 256 named values of at most 4 KiB each",
        ));
    }
    let fps = input["fps"].as_u64().unwrap_or(30).max(1) as f64;
    let mut budget = LIMIT;
    if active {
        if let Some(v) = input.get_mut("accent") {
            resolve(v, &table, &mut budget)?;
        }
    }
    // Bind timing first. A parameter may itself contain a follow link.
    if active {
        for c in input["chapters"].as_array_mut().into_iter().flatten() {
            if let Some(v) = c.get_mut("seconds") {
                resolve(v, &table, &mut budget)?;
            }
        }
    }
    let anchors = input["chapters"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["seconds"]["follow"].as_str().map(str::to_owned))
        .collect::<std::collections::BTreeSet<_>>();
    let mut lengths = BTreeMap::<String, f64>::new();
    let mut total = 0usize;
    for c in input["chapters"]
        .as_array_mut()
        .ok_or_else(|| err("expected chapters"))?
    {
        if active {
            for field in [
                "component",
                "sketch",
                "params",
                "caption",
                "label",
                "title",
                "focus",
            ] {
                if let Some(v) = c.get_mut(field) {
                    resolve(v, &table, &mut budget)?;
                }
            }
        }
        let mut log = Json::Null;
        if auto && autofix::grid_candidate(c) {
            autofix::grid(c, &mut log);
        }
        if c["component"]["kind"] == "parametric" {
            match c["component"]["camera"].as_str() {
                Some("auto") => {}
                Some("orbit") => {
                    c["component"]["camera"] = json!([[-55, 27, 0.94], [235, 35, 0.94]])
                }
                Some("fixed") => c["component"]["camera"] = json!([[-48, 32, 1], [-48, 32, 1]]),
                Some(_) => {
                    return Err(err(
                        "use camera auto, orbit, fixed or two [azimuth,elevation,zoom] poses",
                    ))
                }
                _ => {}
            }
        }
        if c["component"].is_object() || c["custom"].is_string() {
            let s = &c["seconds"];
            let duration = if s == "auto" {
                let mut reading = 0.;
                for field in ["caption", "title", "label"] {
                    for ch in c[field].as_str().unwrap_or("").chars() {
                        reading += if ch.is_ascii() { 1. / 15. } else { 1. / 5. };
                    }
                }
                let last = c["checks"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|p| schema::numeric(p.get(0).or_else(|| p.get("at"))?, fps))
                    .chain(
                        c["focus"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|v| schema::numeric(v, fps)),
                    )
                    .fold(0., f64::max);
                let mut frames = ((1.2_f64 + reading).max(3.).max(last + 1. / fps) * fps).ceil();
                if auto && !c["id"].as_str().is_some_and(|id| anchors.contains(id)) {
                    frames = autofix::pace(c, frames, fps, &mut log);
                }
                Some(frames / fps)
            } else if s.is_object() {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Relative {
                    follow: String,
                    scale: Option<f64>,
                    add: Option<f64>,
                }
                let r: Relative = serde_json::from_value(s.clone()).map_err(err)?;
                let base = lengths.get(&r.follow).ok_or_else(|| {
                    err("seconds.follow needs an earlier component or custom chapter")
                })?;
                Some(((*base * r.scale.unwrap_or(1.) + r.add.unwrap_or(0.)) * fps).round() / fps)
            } else {
                None
            };
            if let Some(sec) = duration {
                if !(0.04..=3600.).contains(&sec) {
                    return Err(err("derived seconds outside 0.04..3600"));
                }
                c["seconds"] = json!(sec);
            }
            if let Some(id) = c["id"].as_str() {
                if !log.is_null() {
                    edits.insert(id.to_owned(), log);
                }
                lengths.insert(
                    id.to_string(),
                    c["seconds"].as_f64().unwrap_or_else(seconds),
                );
            }
        }
        schema::resolve(c, fps as u32)?;
        total += serde_json::to_vec(c).map_err(err)?.len();
        if total > LIMIT {
            return Err(err("expanded project exceeds 32 MiB"));
        }
    }
    Ok(Some(saved))
}

pub fn update_parameters(input: &mut Json, edits: Json) -> Result<()> {
    let fields = edits
        .as_object()
        .filter(|m| !m.is_empty())
        .ok_or_else(|| err("parameters needs changed values"))?;
    let parameters = input["parameters"]
        .as_object_mut()
        .ok_or_else(|| err("project has no declared parameters"))?;
    for (k, v) in fields {
        *parameters
            .get_mut(k)
            .ok_or_else(|| err(format!("unknown parameter {k}")))? = v.clone();
    }
    Ok(())
}
pub fn editable(dir: &Path) -> Result<Json> {
    if !dir.join("recipe.json").exists() {
        return read_json(&dir.join("project.json"));
    }
    let p = load(dir)?;
    if !revision::same_inputs(dir, &p)? {
        return Err(err("recipe changed, rebuild from the authoring manifest"));
    }
    p.recipe.ok_or_else(|| err("expected an editable recipe"))
}

/// Rebind only dynamic declarations. The consumer compares both snapshots
/// against the files before editing or reserving a delivery.
pub fn load(dir: &Path) -> Result<Project> {
    let path = dir.join("recipe.json");
    if path.exists() {
        Project::resolve(read_json(&path)?, None)
    } else {
        Project::parse(read_json(&dir.join("project.json"))?)
    }
}

/// Common, easily grouped binding errors. Leave the strict decoder in charge
/// of types and bounds. Don't walk large geometry arrays a second time.
pub(super) fn diagnose(input: &Json) -> Result<()> {
    let Some(chapters) = input["chapters"].as_array().filter(|a| a.len() <= 128) else {
        return Ok(());
    };
    let mut groups = BTreeMap::<(String, String), Vec<String>>::new();
    let mut count = 0;
    let mut prior = std::collections::BTreeSet::new();
    let mut inputs = Vec::new();
    for (i, c) in chapters.iter().enumerate() {
        let id = c["id"].as_str().unwrap_or_default();
        let mut add = |field: &str, message: String| {
            count += 1;
            let short = message.chars().take(200).collect::<String>();
            let name = id.chars().take(96).collect::<String>();
            if inputs.len() < 8 {
                inputs.push(json!({"chapter":name,"index":i,"field":field,"message":short}));
            }
            groups.entry((field.into(), short)).or_default().push(name);
        };
        let template = c["use"].as_str().map(|key| &input["templates"][key]);
        if let Some(v) = template {
            if !v.is_object() || ["id", "use", "from"].iter().any(|k| v.get(k).is_some()) {
                add("use", format!("unknown or invalid template {}", c["use"]));
                continue;
            }
        }
        let field = |k: &str| {
            c.get(k)
                .or_else(|| template.and_then(|t| t.get(k)))
                .unwrap_or(&Json::Null)
        };
        let component = if field("component").is_object() {
            field("component")
        } else {
            c
        };
        let get = |k: &str| component.get(k).unwrap_or_else(|| field(k));
        let bound = |v: &Json| {
            v.as_str()
                .and_then(|s| s.strip_prefix('$'))
                .and_then(|s| input["parameters"].get(s))
        };
        let timing = field("seconds");
        let timing = bound(timing).unwrap_or(timing);
        if let Some(follow) = timing["follow"].as_str() {
            if !prior.contains(follow) {
                add(
                    "seconds.follow",
                    format!("expected earlier timed chapter {follow}"),
                )
            }
        }
        if get("kind") == "parametric" {
            let camera = get("camera");
            let camera = if camera.is_null() {
                &input["style"]["camera"]
            } else {
                camera
            };
            if let Some(name) = bound(camera).unwrap_or(camera).as_str() {
                if !matches!(name, "auto" | "orbit" | "fixed") && !name.starts_with('$') {
                    add(
                        "camera",
                        format!("unknown {name}, use auto, orbit, fixed or two poses"),
                    )
                }
            }
        }
        if input["parameters"].is_object() {
            for k in [
                "seconds",
                "focus",
                "caption",
                "label",
                "title",
                "camera",
                "xyz",
                "grid",
                "terms",
                "alpha",
                "turns",
                "phase",
                "heights",
                "pixels",
                "modes",
                "svg",
                "radius",
                "until",
                "travel",
                "sweep",
                "probe",
                "scalar",
                "wireframe",
                "counts",
                "params",
            ] {
                if let Some(name) = get(k).as_str().and_then(|v| v.strip_prefix('$')) {
                    if !name.is_empty()
                        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                        && input["parameters"].get(name).is_none()
                    {
                        add(k, format!("undefined parameter ${name}"));
                    }
                }
            }
        }
        prior.insert(id);
    }
    if !inputs.is_empty() {
        let mut e = err(inputs[0]["message"].as_str().unwrap());
        e.metrics.insert("input_count".into(), json!(count));
        e.metrics.insert("inputs".into(), json!(inputs));
        e.metrics.insert("groups".into(),json!(groups.into_iter().take(8).map(|((field,message),ids)|json!({"field":field,"message":message,"count":ids.len(),"chapters":ids.iter().take(8).collect::<Vec<_>>() })).collect::<Vec<_>>()));
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_variants_preserve_unmodified_bindings_and_evidence() {
        let mut input = json!({
            "templates":{"shape":{"custom":"scene","params":{"gain":"$g","base":2},"checks":[[0,"y",2,0]]}},
            "chapters":[{"id":"a","use":"shape","params":{"base":3}},
                        {"id":"b","from":"a","set":{"params":{"base":4}}}]
        });
        templates(&mut input).unwrap();
        let (a, b) = input["chapters"].as_array_mut().unwrap().split_at_mut(1);
        author::expand(&mut b[0], a, &mut 0).unwrap();
        assert_eq!(b[0]["params"], json!({"gain":"$g","base":4}));
        assert_eq!(a[0]["params"]["base"], 3);
        assert_eq!(a[0]["checks"], b[0]["checks"]);
        assert!(author::apply(&mut b[0], json!({"checks":[]})).is_err());
    }
    #[test]
    fn patch_follows_parameters_but_keeps_local_overrides_and_goals() {
        let raw = json!({"parameters":{"turns":1},"style":{"seconds":4},"templates":{
          "spin":{"kind":"rotation","turns":"$turns","checks":[[0,"re",1,1e-6]]}
        },"chapters":[
          {"id":"a","use":"spin"},
          {"id":"b","use":"spin","seconds":{"follow":"a","scale":0.5,"add":1}},
          {"id":"c","use":"spin","turns":4}
        ]});
        let p = Project::resolve(raw, None).unwrap();
        assert_eq!(p.chapters[1].seconds, 3.);
        let tmp = tempfile::tempdir().unwrap();
        let dir = create(tmp.path(), &p).unwrap();
        let mut edits = editable(&dir).unwrap();
        update_parameters(&mut edits, json!({"turns":2})).unwrap();
        let q = Project::resolve(edits, None).unwrap();
        for i in [0, 1] {
            assert_ne!(cache_key(&p, i).unwrap(), cache_key(&q, i).unwrap());
        }
        assert_eq!(cache_key(&p, 2).unwrap(), cache_key(&q, 2).unwrap());
        assert_eq!(q.chapters[0].checks[0].value, 1.);
        let master = create(tmp.path(), &q).unwrap();
        let recipe = editable(&master).unwrap();
        assert!(recipe.get("video").is_none());
        assert_eq!(recipe["parameters"]["turns"], 2);
    }
    #[test]
    fn invalid_links_do_not_reach_the_renderer() {
        for spec in [
            json!({"chapters":[{"id":"a","use":"missing"}]}),
            json!({"parameters":{},"kind":"rotation","turns":"$missing"}),
            json!({"kind":"rotation","seconds":{"follow":"later"}}),
            json!({"kind":"rotation","seconds":{"follow":"lesson"}}),
        ] {
            assert!(Project::resolve(spec, None).is_err());
        }
    }
}
