//! Input shorthand is expanded before persistence. MCP and
//! the CLI share exactly the same chapter representation and checks.
use super::{err, Json, Result};
use serde_json::json;

pub(super) fn sibling(path: Option<&std::path::Path>) -> Result<std::path::PathBuf> {
    let lesson = path
        .filter(|p| p.extension().is_some_and(|e| e == "noema"))
        .ok_or_else(|| err("plan=true needs a .noema path"))?;
    Ok(lesson.with_extension("plan.json"))
}

pub(super) fn single(input: &mut Json) {
    if input.get("kind").is_none() && input.get("plot").is_none() {
        return;
    }
    let mut chapter = input.take();
    let mut project = json!({});
    for name in [
        "width",
        "fps",
        "workers",
        "encoder",
        "auto_repair",
        "parameters",
        "templates",
        "style",
        "require_evidence",
        "render_budget_mib",
        "accent",
    ] {
        if let Some(value) = chapter.as_object_mut().and_then(|m| m.remove(name)) {
            project[name] = value
        }
    }
    if chapter.get("id").is_none() {
        chapter["id"] = json!("lesson")
    }
    project["chapters"] = Json::Array(vec![chapter]);
    *input = project;
}

/// A variant refers to an earlier, already resolved chapter. Copy the
/// snapshot, including its plan and numerical expectations, exactly once.
pub(super) fn expand(ch: &mut Json, earlier: &[Json], total: &mut usize) -> Result<()> {
    let Some(fields) = ch.as_object_mut() else {
        return Err(err("expected a chapter object"));
    };
    if let Some(from) = fields.remove("from") {
        let id = fields.remove("id").ok_or_else(|| err("variant needs id"))?;
        let patch = fields.remove("set");
        if !fields.is_empty() || !from.is_string() || !id.is_string() {
            return Err(err("variant accepts id, from and optional set"));
        }
        let base = earlier
            .iter()
            .find(|v| v["id"] == from)
            .ok_or_else(|| err("from must name an earlier chapter"))?;
        *total += serde_json::to_vec(base).map_err(err)?.len();
        if *total > 32 * 1024 * 1024 {
            return Err(err("expanded project too large"));
        }
        *ch = base.clone();
        ch["id"] = id;
        if let Some(edit) = patch {
            apply(ch, edit)?
        }
    } else if fields.contains_key("kind") || fields.contains_key("plot") {
        let component = fields.contains_key("kind");
        let mut outer = json!({});
        for key in [
            "id",
            "title",
            "caption",
            "label",
            "seconds",
            "checks",
            "invariants",
            "contrast",
            "depends_on",
            "focus",
        ] {
            if (matches!(key, "id" | "depends_on" | "focus" | "contrast") || component)
                && fields.contains_key(key)
            {
                outer[key] = fields.remove(key).unwrap();
            }
        }
        outer[if component { "component" } else { "sketch" }] = ch.take();
        *ch = outer;
    }
    Ok(())
}

/// Merge only the top-level drawing inputs. Preserve other parameter bindings.
/// Nested values, including arrays, are single, atomic inputs.
pub(super) fn merge_params(item: &mut Json, value: Json) -> Result<()> {
    let Json::Object(mut fields) = value else {
        return Err(err("custom params patch expects an object"));
    };
    if item["params"].is_null() {
        item["params"] = json!({});
    }
    item["params"]
        .as_object_mut()
        .ok_or_else(|| err("edit the bound params object in parameters"))?
        .append(&mut fields);
    Ok(())
}

pub fn apply(item: &mut Json, change: Json) -> Result<()> {
    match change {
        Json::Array(pairs) => {
            let target = if item["source"].is_string() {
                &mut item["source"]
            } else if item["component"]["kind"] == "epicycles"
                && item["component"]["svg"].is_string()
            {
                &mut item["component"]["svg"]
            } else {
                return Err(err("replacement pairs require inline DSL source or SVG"));
            };
            let source = target.as_str().unwrap();
            if source.starts_with('$') && !source.contains(char::is_whitespace) {
                return Err(err("edit the bound parameter instead"));
            }
            if pairs.is_empty() || pairs.len() > 128 {
                return Err(err("expected 1..128 replacement pairs"));
            }
            let mut edits = Vec::with_capacity(pairs.len());
            for pair in pairs {
                let [find, replacement]: [String; 2] = serde_json::from_value(pair)
                    .map_err(|_| err("expected [find,replace] text pairs"))?;
                let at = source
                    .find(&find)
                    .filter(|&pos| !find.is_empty() && source.rfind(&find) == Some(pos))
                    .ok_or_else(|| err("find must match exactly once"))?;
                edits.push((at, at + find.len(), replacement));
            }
            // Positions are always relative to the original text. Inserted
            // phrases cannot inadvertently become targets of a later edit.
            edits.sort_unstable_by_key(|x| x.0);
            let mut cursor = 0;
            let mut result = String::with_capacity(source.len());
            for (begin, end, replacement) in edits {
                if begin < cursor {
                    return Err(err("overlapping replacements"));
                }
                result.push_str(&source[cursor..begin]);
                result.push_str(&replacement);
                cursor = end;
            }
            result.push_str(&source[cursor..]);
            if result.len() > 1024 * 1024 {
                return Err(err("edited text exceeds 1 MiB"));
            }
            *target = Json::String(result);
        }
        Json::Object(mut fields) if !fields.is_empty() => {
            if let Some(pairs) = fields.remove("replace") {
                if !pairs.is_array() || fields.contains_key("source") || fields.contains_key("svg")
                {
                    return Err(err(
                        "use replace pairs without a second source or svg field",
                    ));
                }
                apply(item, pairs)?;
            }
            for name in ["depends_on", "focus", "contrast"] {
                if let Some(value) = fields.remove(name) {
                    item[name] = value;
                }
                if fields.is_empty() {
                    return Ok(());
                }
            }
            if item["sketch"].is_object() {
                for (key, value) in fields {
                    if key == "expect"
                        && !item["sketch"]["expect"].is_null()
                        && item["sketch"]["expect"] != value
                    {
                        return Err(err("edits cannot replace an existing expected value"));
                    }
                    item["sketch"][key] = value;
                }
            } else if item["custom"].is_string() {
                for (key, value) in fields {
                    match key.as_str() {
                        "title" | "caption" | "label" | "seconds" | "scratch_mib" => item[key]=value,
                        "params" => merge_params(item, value)?,
                        _ => return Err(err(format!("unsupported custom field {key}. Place drawing inputs inside params, preserve checks and module"))),
                    }
                }
            } else if item["component"].is_object() {
                for (key, value) in fields {
                    match key.as_str() {
                        "title" | "caption" | "label" | "seconds" => item[key] = value,
                        "checks" | "invariants" | "kind" | "plan" | "id" | "png" => {
                            return Err(err("cannot replace checks, identity or component type"))
                        }
                        // Component deserialization rejects unknown fields. A
                        // variant may supply previously omitted optional ones.
                        _ => item["component"][key] = value,
                    }
                }
            } else {
                return Err(err("use [find,replace] pairs for DSL"));
            }
        }
        _ => return Err(err("expected nonempty fields or [find,replace] pairs")),
    }
    Ok(())
}

// Compare declared clocks, not seconds derived from the previous frame rate
// or chapter duration. Numeric times stay fixed. The metric, value and
// tolerance are always compared on the resolved probe.
fn targets(
    p: &super::Project,
    chapter: usize,
) -> impl Iterator<Item = (&str, f64, f64, Option<&Json>, Option<f64>)> {
    let authored = p.recipe.as_ref().map(|r| &r["chapters"][chapter]["checks"]);
    p.chapters[chapter]
        .checks
        .iter()
        .enumerate()
        .map(move |(i, check)| {
            let clock = authored
                .and_then(|checks| checks.get(i))
                .and_then(|v| v.get("at").or_else(|| v.get(0)))
                .filter(|t| t.is_string() || t.is_object());
            (
                check.metric.as_str(),
                check.value,
                check.tolerance,
                clock,
                clock.is_none().then_some(check.at),
            )
        })
}

pub(super) fn protect(old: &super::Project, p: &super::Project) -> Result<()> {
    let mut diff = vec![];
    if old.require_evidence && !p.require_evidence {
        diff.push(json!({"field":"require_evidence","message":"preserve required evidence"}));
    }
    // Stable identities survive a reorder or insertion. Only existing targets
    // are frozen, so the author may add independent checks to a draft.
    for (i, ch) in p.chapters.iter().enumerate() {
        let Some((j, prev)) = old.chapters.iter().enumerate().find(|(_, c)| c.id == ch.id) else {
            continue;
        };
        let kind = |c: &super::Chapter| {
            (
                c.component.as_ref().map(std::mem::discriminant),
                c.sketch.is_some(),
                c.source.is_some(),
                c.custom.is_some(),
            )
        };
        let expect = |c: &super::Chapter| {
            c.sketch
                .as_ref()
                .and_then(|s| s.get("expect"))
                .filter(|v| !v.is_null())
                .cloned()
        };
        for (k, changed) in [
            ("kind", kind(prev) != kind(ch) || prev.custom != ch.custom),
            ("plan", prev.plan.is_some() && prev.plan != ch.plan),
            (
                "checks",
                targets(old, j).any(|v| !targets(p, i).any(|other| v == other)),
            ),
            (
                "invariants",
                prev.invariants.iter().any(|v| !ch.invariants.contains(v)),
            ),
            (
                "expect",
                expect(prev).is_some() && expect(prev) != expect(ch),
            ),
            (
                "depends_on",
                prev.depends_on.iter().any(|v| !ch.depends_on.contains(v)),
            ),
            ("contrast", prev.contrast.is_some() && ch.contrast.is_none()),
        ] {
            if changed {
                diff.push(json!({"chapter":ch.id,"field":k,"message":"preserve original evidence and inputs, use a new project for a new claim"}));
            }
        }
    }
    if !diff.is_empty() {
        let mut e = err("revision would change frozen evidence or provenance");
        e.metrics.insert("input_count".into(), json!(diff.len()));
        diff.truncate(8);
        e.metrics.insert("inputs".into(), json!(diff));
        return Err(e);
    }
    Ok(())
}
