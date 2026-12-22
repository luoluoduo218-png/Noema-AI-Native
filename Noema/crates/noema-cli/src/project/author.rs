//! Input shorthand is expanded before persistence. Both MCP front ends and
//! the CLI share exactly the same chapter representation and checks.
use super::{err, Json, Result};
use serde_json::json;

pub(crate) fn sibling(path: Option<&std::path::Path>) -> Result<std::path::PathBuf> {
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
        "video",
        "auto_repair",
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
        for key in ["id", "title", "caption", "label", "seconds", "checks"] {
            if (key == "id" || component) && fields.contains_key(key) {
                outer[key] = fields.remove(key).unwrap();
            }
        }
        outer[if component { "component" } else { "sketch" }] = ch.take();
        *ch = outer;
    }
    Ok(())
}

pub(crate) fn apply(item: &mut Json, change: Json) -> Result<()> {
    match change {
        Json::Array(pairs) => {
            let source = item["source"]
                .as_str()
                .ok_or_else(|| err("replacement pairs require DSL source"))?;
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
                return Err(err("edited DSL exceeds 1 MiB"));
            }
            item["source"] = Json::String(result);
        }
        Json::Object(fields) if !fields.is_empty() => {
            if item["sketch"].is_object() {
                for (key, value) in fields {
                    if key == "expect"
                        && !item["sketch"]["expect"].is_null()
                        && item["sketch"]["expect"] != value
                    {
                        return Err(err("set cannot replace an existing expected value"));
                    }
                    item["sketch"][key] = value;
                }
            } else if item["component"].is_object() {
                for (key, value) in fields {
                    match key.as_str() {
                        "title" | "caption" | "label" | "seconds" => item[key] = value,
                        "checks" | "kind" | "plan" | "id" | "png" => {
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
