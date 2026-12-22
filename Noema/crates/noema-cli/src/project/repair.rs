//! Bounded, deterministic repairs on a private copy of the authoring scene.
use super::*;
use noema_ir::SemanticScene;

// Accept one complete Markdown block from a model. Extra prose or multiple
// blocks are ambiguous, so they must still go through the strict parser.
pub(super) fn fenced_lesson(source: &str) -> Option<&str> {
    let (header, tail) = source.trim().split_once('\n')?;
    let (body, footer) = tail.rsplit_once('\n')?;
    if matches!(header.trim_end(), "```" | "```noema")
        && footer.trim() == "```"
        && !body
            .lines()
            .any(|line| line.trim_start().starts_with("```"))
    {
        Some(body)
    } else {
        None
    }
}

pub(super) fn solve(
    scene: &mut SemanticScene,
    enabled: bool,
) -> Result<(ResolvedScene, Option<Json>)> {
    let mut changes = Vec::new();
    loop {
        match noema_solver::solve(scene, &BTreeMap::new()) {
            Ok(ir) => return Ok((ir, (!changes.is_empty()).then(|| json!({"timing":changes})))),
            Err(mut error) => {
                if !enabled
                    || changes.len() >= 4
                    || error.code != "E_TIME_INFEASIBLE"
                    || error.metrics.get("kind").and_then(Json::as_str) != Some("opening_caption")
                {
                    return Err(error);
                }
                let Some(change) = extend_opening(scene, &mut error) else {
                    return Err(error);
                };
                changes.push(change);
            }
        }
    }
}

fn extend_opening(scene: &mut SemanticScene, error: &mut Diagnostic) -> Option<Json> {
    let required = error.metrics.get("required_seconds")?.as_f64()?;
    let (_, timings) = noema_solver::timing::timeline(scene, &BTreeMap::new()).ok()?;
    let beat = scene
        .beats
        .iter_mut()
        .find(|b| Some(&b.id) == error.beat_id.as_ref())?;
    // Only use a serial chain without narration bindings. Stop before the
    // first different caption so later cues cannot inflate the display budget.
    if beat.cues.iter().any(|c| c.narration_span.is_some())
        || beat
            .cues
            .windows(2)
            .any(|pair| !pair[1].after.contains(&pair[0].id))
    {
        return None;
    }
    let end = beat
        .cues
        .iter()
        .position(|cue| {
            cue.actions.iter().any(|a| {
                a.kind == "claim_caption" && a.by.as_ref().is_some_and(|text| text != &beat.caption)
            })
        })
        .unwrap_or(beat.cues.len());
    let prefix = &mut beat.cues[..end];
    let limit: f64 = prefix.iter().map(|c| c.max).sum();
    error.metrics.insert("maximum_seconds".into(), json!(limit));
    if required > limit + 1e-9 {
        return None;
    }

    let durations: BTreeMap<_, _> = timings
        .iter()
        .filter(|t| t.beat_id == beat.id)
        .map(|t| (t.id.as_str(), t.end - t.start))
        .collect();
    let mut remaining = required;
    let mut target = Vec::new();
    for cue in prefix.iter() {
        let current = durations.get(cue.id.as_str())?.clamp(cue.min, cue.max);
        remaining -= current;
        target.push(current);
    }
    if remaining <= 1e-9 {
        return None;
    }
    // Prefer extra time at the end, keeping earlier animation onsets stable.
    for (cue, value) in prefix.iter().zip(&mut target).rev() {
        let extra = remaining.min(cue.max - *value);
        *value = (*value + extra).min(cue.max);
        remaining -= extra;
    }
    if remaining > 1e-9 {
        return None;
    }
    let mut updates = Vec::new();
    for (cue, seconds) in prefix.iter_mut().zip(target) {
        if seconds > cue.min {
            updates.push(json!({"cue":cue.id,"old_min":cue.min,"old_pref":cue.pref,
                "min":seconds,"pref":cue.pref.max(seconds),"max":cue.max}));
            cue.min = seconds;
            cue.pref = cue.pref.max(seconds);
        }
    }
    Some(json!({"beat":beat.id,"required_seconds":required,"cues":updates}))
}
