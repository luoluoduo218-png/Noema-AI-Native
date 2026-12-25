//! Author input checks run while decoding the project. Never render a frame or
//! create a partial job for a malformed manifest.
use super::*;
use std::collections::BTreeSet;

#[derive(Default)]
struct Issues {
    count: usize,
    items: Vec<Json>,
}
impl Issues {
    fn push(&mut self, index: usize, id: &str, field: &str, message: impl ToString) {
        self.count += 1;
        if self.items.len() < 8 {
            self.items.push(
                json!({"index":index,"chapter":id.chars().take(96).collect::<String>(),
                "field":field,"message":message.to_string().chars().take(250).collect::<String>()}),
            );
        }
    }
    fn check(self) -> Result<()> {
        let Some(first) = self.items.first() else {
            return Ok(());
        };
        let at = first["index"].as_u64().unwrap();
        let id = first["chapter"].as_str().unwrap();
        let field = first["field"].as_str().unwrap();
        let mut e = err(format!(
            "chapters[{at}] {id} {field}: {}",
            first["message"].as_str().unwrap()
        ));
        e.metrics.insert("input_count".into(), json!(self.count));
        e.metrics.insert("inputs".into(), Json::Array(self.items));
        Err(e)
    }
}

pub(super) fn parse(mut input: Json) -> Result<Project> {
    let Some(Json::Array(entries)) = input.get_mut("chapters") else {
        return Err(err("project needs a chapters array"));
    };
    if !(1..=128).contains(&entries.len()) {
        return Err(err("expected 1..128 chapters"));
    }
    let entries = std::mem::take(entries);
    // Consume each chapter once, including large image arrays. Keep collecting
    // independent errors even if a sibling did not deserialize.
    let mut p: Project = serde_json::from_value(input).map_err(err)?;
    if p.render_budget_mib.is_some() {
        noema_render::StreamConfig::default()
            .with_budget_mib(p.render_budget_mib)
            .map_err(err)?;
    }
    if !(1..=4).contains(&p.workers)
        || !(1..=60).contains(&p.fps)
        || !p.width.is_multiple_of(2)
        || !(320..=1920).contains(&p.width)
    {
        return Err(err(
            "expected 1..4 workers, 1..60 fps and even width 320..1920",
        ));
    }
    let mut errors = Issues::default();
    let mut ids = BTreeSet::new();
    for (index, entry) in entries.into_iter().enumerate() {
        let id = entry["id"].as_str().unwrap_or("").to_string();
        let mut issue = |field: &str, message: &str| errors.push(index, &id, field, message);
        let ch: Chapter = match serde_json::from_value(entry) {
            Ok(c) => c,
            Err(e) => {
                issue("chapter", &e.to_string());
                if !id.is_empty() {
                    ids.insert(id);
                }
                continue;
            }
        };
        if id.is_empty() || id.len() > 96 || ids.contains(&id) {
            issue("id", "use a unique nonempty chapter id up to 96 bytes");
        }
        for dep in &ch.depends_on {
            if !ids.contains(dep) {
                issue("depends_on", &format!("missing or later chapter {dep}"))
            }
        }
        if [
            ch.source.is_some(),
            ch.component.is_some(),
            ch.custom.is_some(),
            ch.sketch.is_some(),
        ]
        .into_iter()
        .filter(|v| *v)
        .count()
            != 1
        {
            issue(
                "chapter",
                "choose one source, sketch, component or local custom scene",
            );
        }
        if ch.focus.len() > 12 || ch.focus.iter().any(|t| *t < 0.) {
            issue("focus", "expected up to 12 nonnegative local seconds");
        }
        if ch.custom.is_some() {
            if ch.scratch_mib.is_some_and(|n| n > 4096) {
                issue("custom", "local Rust chapters require scratch_mib <=4096");
            }
        } else if ch.params.is_some() || ch.scratch_mib.is_some() {
            issue(
                "params",
                "params and scratch_mib require a custom Rust chapter",
            );
        }
        if ch.source.is_some() || ch.sketch.is_some() {
            if ch.source.as_ref().is_some_and(|s| s.len() > 1048576)
                || ch
                    .sketch
                    .as_ref()
                    .is_some_and(|v| ch.plan.is_some() || !v.is_object())
                || !ch.checks.is_empty()
                || !ch.invariants.is_empty()
                || !ch.caption.is_empty()
                || !ch.label.is_empty()
                || !ch.title.is_empty()
                || ch.seconds != seconds()
            {
                issue(
                    "chapter",
                    "use DSL source and optional plan, or a sketch object with its own checks",
                );
            }
        } else {
            if ch.plan.is_some() {
                issue("plan", "use checks or invariants on components")
            }
            if ch.checks.len() > 64 {
                issue("checks", "expected at most 64 checks")
            }
            if ch.invariants.len() > 8 || ch.invariants.iter().any(|(_, _, tol)| *tol < 0.) {
                issue(
                    "invariants",
                    "expected at most 8 relations with nonnegative tolerances",
                );
            }
            if !(0.04..=3600.).contains(&ch.seconds) {
                issue("seconds", "use a duration in 0.04..3600 seconds");
            } else {
                let clock = FrameClock::new(ch.seconds, p.fps).map_err(err)?;
                for (i, &at) in ch.focus.iter().enumerate() {
                    if clock.sample_at(at).is_none() && !(p.auto_repair && at == ch.seconds) {
                        issue(
                            &format!("focus[{i}]"),
                            &format!(
                                "outside chapter, last sample {}s",
                                clock.time(clock.frames - 1).unwrap()
                            ),
                        );
                    }
                }
                for (i, probe) in ch.checks.iter().take(64).enumerate() {
                    if clock.sample_at(probe.at).is_none() {
                        let last = clock.frames - 1;
                        let at = probe.at;
                        let seconds = ch.seconds;
                        let t = clock.time(last).unwrap();
                        issue(
                            &format!("checks[{i}].at"),
                            &format!("{at} outside [0,{seconds}). Last frame {last} starts at {t}s. Check displayed frame times."),
                        );
                    }
                    if probe.tolerance < 0. {
                        issue(
                            &format!("checks[{i}].tolerance"),
                            "expected a nonnegative tolerance",
                        )
                    }
                }
            }
        }
        ids.insert(id);
        p.chapters.push(ch);
    }
    errors.check()?;
    Ok(p)
}

// Evaluate scheduling constraints against the current budget on every draft,
// even on a chapter hit. Raising the budget must not invalidate accepted art.
fn budget_issue(p: &Project, peak: Option<(u64, Json)>) -> Result<Option<(Json, Diagnostic)>> {
    let Some((needed, id)) = peak else {
        return Ok(None);
    };
    let available = noema_render::StreamConfig::default()
        .with_budget_mib(p.render_budget_mib)
        .map_err(err)?
        .budget_bytes
        >> 20;
    if needed <= available as u64 {
        return Ok(None);
    }
    let note =
        json!({"chapter":id,"code":"stream_budget","minimum_mib":needed,"available_mib":available});
    let mut e = err(format!(
        "chapter {id} needs render_budget_mib of at least {needed} for one worker. Keep resolution and fps unchanged."
    ));
    e.metrics.insert("first_failure".into(), note.clone());
    Ok(Some((note, e)))
}
pub(super) fn admit(p: &Project, state: &Json) -> Result<()> {
    if let Some((_, e)) = budget_issue(p, peak(state))? {
        return Err(e);
    }
    Ok(())
}
fn peak(info: &Json) -> Option<(u64, Json)> {
    info["chapters"]
        .as_array()?
        .iter()
        .filter_map(|r| Some((r["min_stream_mib"].as_u64()?, &r["id"])))
        .max_by_key(|(n, _)| *n)
        .map(|(n, id)| (n, id.clone()))
}
pub(super) fn stream_config(
    p: &Project,
    scratch: usize,
) -> std::result::Result<noema_render::StreamConfig, String> {
    let mut cfg = noema_render::StreamConfig::default().with_budget_mib(p.render_budget_mib)?;
    cfg.scratch_per_worker = scratch;
    Ok(cfg)
}

pub(super) fn review(p: &Project, info: &mut Json) -> Result<()> {
    // Re-evaluate under the current CPU and budget even on a verified cache
    // hit. Frame workers are independent of concurrent draft chapters.
    let mut limited = Vec::new();
    let mut notes = Vec::new();
    for (row, c) in info["chapters"]
        .as_array()
        .into_iter()
        .flatten()
        .zip(&p.chapters)
    {
        if let (Some(n), Some(scratch)) = (row["frames"].as_u64(), row["scratch_bytes"].as_u64()) {
            let cfg = stream_config(p, scratch as usize).map_err(err)?;
            if let Ok(plan) = cfg.capacity(n as usize, p.width, p.height()) {
                if plan.workers < plan.requested {
                    limited.push(json!({"chapter":c.id,"budget_mib":cfg.budget_bytes>>20,"requested":plan.requested,
                        "workers":plan.workers,"slots":plan.slots,"max_slots":plan.max_slots,"scratch_bytes":scratch}));
                }
            }
        }
        if let (Some(times), Some(duration)) =
            (row["proof_times"].as_array(), row["duration"].as_f64())
        {
            if !c.focus.is_empty() {
                let clock = FrameClock::new(duration, p.fps).map_err(err)?;
                let mut pending = BTreeMap::new();
                for &at in &c.focus {
                    if let Some(k) = clock.sample_at(at) {
                        if !times.contains(&json!(k))
                            && !row["focus_frames"]
                                .as_array()
                                .is_some_and(|v| v.contains(&json!(k)))
                        {
                            pending.entry(k).or_insert(at);
                        }
                    }
                }
                if !pending.is_empty() {
                    notes.push(json!({"chapter":c.id,"code":"unshown_focus","count":pending.len(),"at":pending.values().take(3).collect::<Vec<_>>()}));
                }
            }
        }
        if let Some(at) = row["verification"]["label_at"].as_f64() {
            notes.push(json!({"chapter":c.id,"code":"label_outside_strip","at":[at]}));
        }
        if let Some(items) = row["verification"]["review"].as_array() {
            for item in items {
                let mut note = item.clone();
                note["chapter"] = row["id"].clone();
                notes.push(note);
            }
        }
    }
    if !limited.is_empty() {
        info["memory_limited"] = json!(limited);
    }
    let mut blocked = None;
    if let Some((note, e)) = budget_issue(p, peak(info))? {
        notes.insert(0, note);
        blocked = Some(e);
    }
    if !notes.is_empty() {
        info["preflight"] = Json::Array(notes);
    }
    if info["delivery"] == true {
        if let Some(e) = blocked {
            return Err(e);
        }
    }
    Ok(())
}

pub(super) fn page(s: &Json, meta: &mut Json, ids: &[usize], rows: &[Json]) {
    let Some(notes) = s["preflight"].as_array() else {
        return;
    };
    let mut shown = Vec::new();
    // Keep global delivery blockers even if their chapter is on another page.
    for n in notes
        .iter()
        .filter(|n| n["code"] == "stream_budget" || n.get("chapter").is_none())
    {
        shown.push(n);
    }
    // Interleave chapters so one dense scene cannot hide its neighbors.
    let mut lists = ids
        .iter()
        .map(|&i| {
            notes
                .iter()
                .filter(move |n| n["chapter"] == rows[i]["id"] && n["code"] != "stream_budget")
        })
        .collect::<Vec<_>>();
    for _ in 0..6 {
        for l in &mut lists {
            if let Some(n) = l.next() {
                shown.push(n);
            }
        }
    }
    shown.truncate(6);
    meta.as_object_mut().unwrap().remove("preflight");
    if !shown.is_empty() {
        meta["preflight"] = json!(shown);
    }
    if notes.len() > shown.len() {
        meta["preflight_count"] = json!(notes.len());
    }
}
pub fn summary(s: &Json, meta: &mut Json, chapter: Option<&str>) {
    if let Some(items) = s["memory_limited"].as_array() {
        // Report a repeated budget only once, keeping the full per-chapter
        // records in state.json and the exact result for a targeted inspection.
        let mut profiles = Vec::<(Json, Vec<&Json>)>::new();
        for entry in items
            .iter()
            .filter(|r| chapter.is_none_or(|id| r["chapter"] == id))
        {
            let mut profile = entry.clone();
            let Some(obj) = profile.as_object_mut() else {
                continue;
            };
            obj.remove("chapter");
            if let Some((_, ids)) = profiles.iter_mut().find(|(v, _)| *v == profile) {
                ids.push(&entry["chapter"]);
            } else {
                profiles.push((profile, vec![&entry["chapter"]]));
            }
        }
        if !profiles.is_empty() {
            if profiles.len() > 3 {
                meta["memory_profiles"] = json!(profiles.len());
            }
            meta["memory_limited"] = Json::Array(
                profiles
                    .into_iter()
                    .take(3)
                    .map(|(mut profile, ids)| {
                        if ids.len() == 1 {
                            profile["chapter"] = ids[0].clone();
                        } else if ids.len() == items.len() {
                            profile["chapter_count"] = json!(ids.len());
                        } else {
                            profile["chapters"] = json!(ids.iter().take(3).collect::<Vec<_>>());
                            profile["chapter_count"] = json!(ids.len());
                        }
                        profile
                    })
                    .collect(),
            );
        }
    }
    let Some(entries) = s["preflight"].as_array() else {
        return;
    };
    let mut shown = Vec::new();
    let mut count = 0;
    for entry in entries
        .iter()
        .filter(|e| chapter.is_none_or(|id| e["chapter"] == id))
    {
        count += 1;
        if shown.len() < 6 {
            shown.push(entry)
        }
    }
    if !shown.is_empty() {
        meta["preflight"] = json!(shown)
    }
    if count > shown.len() {
        meta["preflight_count"] = json!(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_limits_stay_available_by_chapter() {
        let state = json!({"memory_limited":[{"chapter":"a","workers":4},{"chapter":"b","workers":4},{"chapter":"c","workers":3}]});
        let mut summary_view = json!({});
        summary(&state, &mut summary_view, None);
        assert_eq!(summary_view["memory_limited"][0]["chapter_count"], 2);
        assert_eq!(summary_view["memory_limited"][1]["chapter"], "c");
        summary(&state, &mut summary_view, Some("b"));
        assert_eq!(
            summary_view["memory_limited"][0],
            state["memory_limited"][1]
        );
    }
    #[test]
    fn malformed_siblings_get_one_bounded_diagnostic() {
        let p = json!({"fps":10,"chapters":[
            {"id":"a","kind":"rotation","seconds":1,"checks":[[1,"re",0,-1]]},
            {"id":"b","kind":"rotation","depends_on":["missing"]},
            {"id":"b","kind":"rotation","typo":true}
        ]});
        let d = Project::resolve(p, None).err().unwrap();
        assert_eq!(d.metrics["input_count"], 4);
        let problems = &d.metrics["inputs"];
        assert_eq!(problems[0]["field"], "checks[0].at");
        assert!(problems[0]["message"].as_str().unwrap().contains("frame 9"));
        assert_eq!(problems[1]["field"], "checks[0].tolerance");
        assert_eq!(problems[2]["field"], "depends_on");
        assert_eq!(problems[3]["index"], 2);
        let p = json!({"chapters":(0..12).map(|i|json!({"id":format!("s{i}"),"kind":"rotation","seconds":-1})).collect::<Vec<_>>()});
        let d = Project::resolve(p, None).err().unwrap();
        assert_eq!(d.metrics["input_count"], 12);
        assert_eq!(d.metrics["inputs"].as_array().unwrap().len(), 8);
    }
    #[test]
    fn auto_seconds_obeys_focus_and_leaves_room_for_an_export_sample() {
        let p = Project::resolve(
            json!({"fps":10,"kind":"rotation","focus":[7.5],"seconds":"auto"}),
            None,
        )
        .unwrap();
        assert_eq!(p.chapters[0].seconds, 7.6);
    }
    #[test]
    fn budget_is_checked_again_when_a_cached_chapter_is_reused() {
        let mut p =
            Project::resolve(json!({"kind":"rotation","render_budget_mib":8}), None).unwrap();
        let minimum = noema_render::StreamConfig::minimum_mib(1920, 1080, 6 << 20).unwrap();
        assert_eq!(minimum, 14);
        let mut state =
            json!({"chapters":[{"id":"lesson","reused":true,"min_stream_mib":minimum}]});
        review(&p, &mut state).unwrap();
        assert_eq!(state["preflight"][0]["code"], "stream_budget");
        assert!(admit(&p, &state).is_err());
        p.render_budget_mib = Some(minimum);
        assert!(admit(&p, &state).is_ok());
    }
}
