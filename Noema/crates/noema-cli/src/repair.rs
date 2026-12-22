//! A repair may replace exactly one beat, without dropping the lesson's evidence.
use super::*;
use noema_checker::evidence::{evaluate, Plan};
use std::collections::BTreeSet;

fn changed(msg: &str) -> Diagnostic {
    Diagnostic::error("E_REPAIR_SCOPE", "Pedagogy", msg)
}
fn exhausted() -> Diagnostic {
    Diagnostic::error(
        "E_SKILL_CIRCUIT_OPEN",
        "Pedagogy",
        "two attempts exhausted for this source and beat",
    )
}
pub fn key(source: &str, beat: &str) -> String {
    let mut hash = blake3::Hasher::new();
    hash.update(source.as_bytes())
        .update(&[0])
        .update(beat.as_bytes());
    hash.finalize().to_hex().to_string()
}
pub fn reserve(dir: &Path, key: &str, hint: Option<u32>) -> Result<u32> {
    fs::create_dir_all(dir).map_err(|e| fail(e.to_string()))?;
    for round in 1..=2 {
        let path = dir.join(format!("{key}.{round}"));
        if path.exists() {
            continue;
        }
        if hint.is_some_and(|n| n != round) {
            return Err(Diagnostic::error(
                "E_REPAIR_ROUND",
                "Pedagogy",
                format!("expected round {round}"),
            ));
        }
        match fs::File::create_new(path) {
            Ok(_) => return Ok(round),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(fail(e.to_string())),
        }
    }
    Err(exhausted())
}
fn items(beat: &Beat) -> BTreeSet<(&String, &String)> {
    beat.slots
        .iter()
        .flat_map(|(slot, ids)| ids.iter().map(move |id| (slot, id)))
        .collect()
}

pub fn verify(
    original: &str,
    candidate: &str,
    beat: &str,
    ids: &[String],
    round: u32,
    plan: Option<&Plan>,
) -> Result<(ResolvedScene, serde_json::Value)> {
    if !(1..=2).contains(&round) {
        return Err(exhausted());
    }
    let old = noema_dsl::parse(original)?;
    let mut new = noema_dsl::parse(candidate)?;
    let index = old
        .beats
        .iter()
        .position(|b| b.id == beat)
        .ok_or_else(|| changed("unknown parent"))?;
    let end = index + ids.len();
    if ids.len() < 2
        || ids.iter().any(|id| id == beat)
        || new.beats.len() != old.beats.len() - 1 + ids.len()
        || new.beats[index..end].iter().map(|b| &b.id).ne(ids.iter())
        || noema_dsl::world_blocks(original)? != noema_dsl::world_blocks(candidate)?
    {
        return Err(changed(
            "expected a contiguous replacement at the parent and identical world declarations",
        ));
    }
    let parent = &old.beats[index];
    let children: Vec<_> = new.beats.splice(index..end, [parent.clone()]).collect();
    if old != new || children.iter().flat_map(items).collect::<BTreeSet<_>>() != items(parent) {
        return Err(changed(
            "scene, equations, unaffected beats and parent slot contents must be preserved",
        ));
    }
    let caption = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    if children
        .iter()
        .map(|b| caption(&b.caption))
        .collect::<String>()
        != caption(&parent.caption)
        || children.first().unwrap().canvas_carryover != parent.canvas_carryover
        || children.first().unwrap().transition != parent.transition
        || children.last().unwrap().phrasing != parent.phrasing
        || parent.subject.is_some() && !children.iter().any(|b| b.subject == parent.subject)
    {
        return Err(changed(
            "preserve explanation, entry, subject and phrase boundary",
        ));
    }
    let mut previous = BTreeSet::new();
    let mut expected = parent.cues.iter().cloned();
    for child in &children {
        let local = items(child);
        for cue in &child.cues {
            let mut next = expected.next().ok_or_else(|| changed("extra cue"))?;
            // Sequential beat boundaries satisfy earlier dependencies implicitly.
            next.after.retain(|id| !previous.contains(id));
            if next != *cue {
                return Err(changed("preserve cue IDs, order, actions, dependencies, durations and narration anchors"));
            }
            for target in cue.actions.iter().flat_map(|a| a.targets.iter()) {
                if items(parent).iter().any(|(_, id)| *id == target)
                    && !local.iter().any(|(_, id)| *id == target)
                {
                    return Err(changed("cue target removed from its shot"));
                }
            }
        }
        previous.extend(child.cues.iter().map(|c| c.id.clone()));
    }
    if expected.next().is_some() {
        return Err(changed("missing cue"));
    }
    noema_checker::skill_progress(parent, &children.iter().collect::<Vec<_>>(), round)?;
    new.beats.splice(index..=index, children);
    let ir = solve(&new, &BTreeMap::new())?;
    let report = noema_checker::check(&ir, 12.)?;
    let mut d = changed("repair must pass layout checks without hiding labels");
    if !report.passed()
        || report.diagnostics.iter().any(|d| {
            d.metrics.get("level") == Some(&json!(3))
                && d.beat_id.as_ref().is_some_and(|b| ids.contains(b))
        })
    {
        d.metrics.insert("report".into(), json!(report));
        return Err(d);
    }
    if let Some(plan) = plan {
        let results = evaluate(&ir, plan, EXPORT_FPS)?;
        if !results.passed {
            d.message = "repair lost required evidence".into();
            d.metrics.insert("evidence".into(), json!(results));
            return Err(d);
        }
    }
    let mut stats = json!({"round":round,"remaining":2-round,"scene_hash":ir.content_hash,"source_key":key(original,beat),"layout":report});
    if let Ok(before) = solve(&old, &BTreeMap::new()) {
        let peak = |ir: &ResolvedScene, beats: &[String]| {
            ir.beats
                .iter()
                .filter(|b| beats.contains(&b.id))
                .map(|b| {
                    let mut times = vec![(b.start + b.end) / 2.];
                    times.extend(
                        ir.tracks
                            .iter()
                            .flat_map(|tr| tr.keys.iter().map(|k| k.time))
                            .filter(|t| *t >= b.start && *t < b.end),
                    );
                    times.sort_by(f64::total_cmp);
                    times.dedup();
                    times
                        .into_iter()
                        .map(|t| noema_checker::visible_load(&eval(ir, t).draws))
                        .max()
                        .unwrap_or(0)
                })
                .max()
                .unwrap_or(0)
        };
        let a = peak(&before, &[beat.to_string()]);
        let b = peak(&ir, ids);
        stats["visible_peak"] = json!({"before":a,"after":b});
        if b >= a {
            return Err(changed("visible entity peak did not fall"));
        }
    }
    Ok((ir, stats))
}
