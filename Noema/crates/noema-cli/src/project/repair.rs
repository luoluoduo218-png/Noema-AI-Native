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

use crate::layout_cache::LayoutCache;
use noema_checker::Report;
pub(super) struct BeatChecks {
    parts: Option<LayoutCache>,
    reused: usize,
}
impl BeatChecks {
    pub fn new(c: &Chapter, dir: &Path, i: usize, ir: &ResolvedScene) -> Self {
        let enabled = ir.beats.len() > 1 && ir.beats.len() <= 128 && c.depends_on.is_empty();
        let parts = enabled.then(|| {
            let read = || -> Option<LayoutCache> {
                let path = dir.join(format!("beats-{i}.json"));
                if path.symlink_metadata().ok()?.len() > 8 << 20 {
                    return None;
                }
                let mut entry = read_json(&path).ok()?;
                if entry["engine"] != engine_id() {
                    return None;
                }
                let data = entry["parts"].take();
                if entry["hash"]
                    != blake3::hash(&serde_json::to_vec(&data).ok()?)
                        .to_hex()
                        .as_str()
                {
                    return None;
                }
                serde_json::from_value(data).ok()
            };
            read().unwrap_or_default()
        });
        Self { parts, reused: 0 }
    }
    pub fn check(&mut self, ir: &ResolvedScene) -> Result<Report> {
        if let Some(parts) = &mut self.parts {
            let (report, _, reused) = parts.check(ir, None, false)?;
            self.reused = reused.len();
            Ok(report)
        } else {
            noema_checker::check(ir, 12.)
        }
    }
    pub fn persist(&self, dir: &Path, i: usize) -> usize {
        // Caching is optional. A failed write must never certify a scene.
        if let Some(cache) = &self.parts {
            if let Ok(data) = serde_json::to_value(cache) {
                let engine = engine_id();
                if let Ok(bytes) = serde_json::to_vec(&data) {
                    if bytes.len() < 8 << 20 {
                        let hash = blake3::hash(&bytes).to_hex().to_string();
                        let _ = store(
                            dir,
                            &format!("beats-{i}.json"),
                            &json!({"engine":engine,"hash":hash,"parts":data}),
                        );
                    }
                }
            }
        }
        self.reused
    }
}

// Bounded coordinate search. Re-evaluate adjacent transitions after every
// adjustment. Intermediate repairs are private until the whole scene passes.
pub(super) fn fit(
    scene: &SemanticScene,
    ir: &ResolvedScene,
    initial: &Report,
    checks: &mut BeatChecks,
    mut accepts: impl FnMut(&ResolvedScene) -> bool,
) -> Result<Option<(ResolvedScene, Report, Vec<Json>)>> {
    let mut working = scene.clone();
    let mut current = initial.clone();
    let mut patches = Vec::new();
    let mut edit = noema_solver::EditCache::default();
    let mut remaining = 24usize;
    while remaining > 0 && patches.len() < 6 {
        let mut improved = false;
        'search: for b in &scene.beats {
            let n = b.weights.len();
            if n < 2
                || !current.hard_errors.iter().any(|f| f.beat == b.id)
                || patches.iter().any(|v: &Json| v["beat"] == b.id)
            {
                continue;
            }
            let sum = b.weights.iter().sum::<f64>();
            let mut columns: Vec<_> = (0..n).collect();
            if let Some(f) = current.hard_errors.iter().find(|f| f.beat == b.id) {
                let x = (f.region[0] + f.region[2] * 0.5) / ir.viewport[0];
                let mut start = 0.;
                let centers = b
                    .weights
                    .iter()
                    .map(|v| {
                        let mid = start + v / (2. * sum);
                        start += v / sum;
                        mid
                    })
                    .collect::<Vec<_>>();
                columns.sort_by(|&a, &b| (centers[a] - x).abs().total_cmp(&(centers[b] - x).abs()));
            }
            for delta in [-0.04, 0.04, -0.08, 0.08, -0.12, 0.12] {
                for &col in &columns {
                    if remaining == 0 {
                        return Ok(None);
                    }
                    remaining -= 1;
                    let mut weights: Vec<f64> = b.weights.iter().map(|w| *w / sum).collect();
                    let old = weights[col];
                    let new = (old + delta).clamp(0.08, 0.90);
                    if old >= 1. || old == new {
                        continue;
                    }
                    for (i, x) in weights.iter_mut().enumerate() {
                        *x = if i == col {
                            new
                        } else {
                            *x * (1. - new) / (1. - old)
                        };
                    }
                    let mut candidate = working.clone();
                    let patch = noema_checker::SoftPatch {
                        beat: b.id.clone(),
                        weights,
                    };
                    let record = json!({"beat":patch.beat,"weights":patch.weights});
                    if noema_checker::apply_patch(&mut candidate, patch).is_err() {
                        continue;
                    }
                    let Ok(next) =
                        noema_solver::solve_incremental(&candidate, &BTreeMap::new(), &mut edit)
                    else {
                        continue;
                    };
                    if ir.parameters != next.parameters
                        || ir.cues != next.cues
                        || ir.duration != next.duration
                    {
                        continue;
                    }
                    let Ok(check) = checks.check(&next) else {
                        continue;
                    };
                    if check.hard_errors.len() >= current.hard_errors.len()
                        || !noema_checker::patch_passes(&current, &check)
                    {
                        continue;
                    }
                    if check.passed() {
                        if !noema_checker::patch_passes(initial, &check) || !accepts(&next) {
                            continue;
                        }
                        patches.push(record);
                        return Ok(Some((next, check, patches)));
                    }
                    patches.push(record);
                    current = check;
                    working = candidate;
                    improved = true;
                    break 'search;
                }
            }
        }
        if !improved {
            break;
        }
    }
    Ok(None)
}
