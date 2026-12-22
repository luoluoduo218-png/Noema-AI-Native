use noema_ir::{AudioAnchor, Beat, BeatTime, CueTime, Diagnostic, Result, SemanticScene};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
struct Variable {
    id: String,
    floor: f64,
    low: f64,
    high: f64,
    target: f64,
    weight: f64,
    duration: f64,
    anchor: Option<f64>,
}
fn conflict(
    beat: &Beat,
    description: &str,
    ids: &[String],
    constraints: Vec<String>,
) -> Diagnostic {
    let mut d = Diagnostic::error("E_TIME_INFEASIBLE", "Pass2_Timeline", description);
    d.beat_id = Some(beat.id.clone());
    d.metrics.insert("cues".into(), json!(ids));
    d.metrics.insert("iis".into(), json!(constraints));
    d.suggestions
        .push("Relax the listed upper bound or split the reading material across cues.".into());
    d
}
pub(super) fn reading_gap(error: &mut Diagnostic, required: f64, available: f64) {
    error
        .metrics
        .insert("required_seconds".into(), json!(required));
    error
        .metrics
        .insert("available_seconds".into(), json!(available));
    error.metrics.insert(
        "shortfall_seconds".into(),
        json!((required - available).max(0.)),
    );
}

/// Pacing defaults in the absence of user calibration. The computed lower bound
/// is persisted with each cue, so audio re-solves can be audited independently.
pub(super) fn reading_floor(caption: &str, symbols: f64) -> f64 {
    let letters = caption.chars().filter(|c| !c.is_whitespace()).count();
    (letters as f64 / 16. + symbols / 9.).max(0.15)
}
fn variables(
    scene: &SemanticScene,
    anchors: &BTreeMap<String, AudioAnchor>,
) -> Result<Vec<Vec<Variable>>> {
    let mut result = Vec::new();
    let mut used = BTreeSet::new();
    for beat in &scene.beats {
        let mut row = Vec::new();
        for (index, cue) in beat.cues.iter().enumerate() {
            let mut terms = BTreeSet::new();
            let mut symbol_cost = 0.;
            for term in cue
                .actions
                .iter()
                .filter(|a| a.kind == "reveal_steps")
                .flat_map(|a| &a.targets)
                .filter_map(|id| scene.equations.get(id))
                .flat_map(|formula| formula.split(|c: char| !c.is_alphanumeric() && c != '_'))
                .filter(|s| !s.is_empty())
            {
                // An indexed symbol is one recognition unit. The eye revisits
                // repeated terms during a derivation but does not re-read them in full.
                symbol_cost += if terms.insert(term) { 1. } else { 0.125 };
            }
            let claim = cue
                .actions
                .iter()
                .find(|a| a.kind == "claim_caption")
                .and_then(|a| a.by.as_deref());
            let mut floor = reading_floor(
                claim.unwrap_or(if index == 0 { &beat.caption } else { "" }),
                symbol_cost,
            );
            // A beat caption can continue across a short opening cue. Defer only
            // the inherited text budget to its actual uninterrupted display span.
            if index == 0 && claim.is_none() && beat.cues.len() > 1 && floor > cue.max {
                floor = reading_floor("", symbol_cost);
            }
            let low = cue.min.max(floor);
            if !cue.min.is_finite()
                || !cue.max.is_finite()
                || !cue.pref.is_finite()
                || cue.min < 0.
                || low > cue.max
            {
                let mut error = conflict(
                    beat,
                    "The duration interval cannot accommodate the reading floor.",
                    std::slice::from_ref(&cue.id),
                    vec![
                        format!("{} >= {}", cue.id, low),
                        format!("{} <= {}", cue.id, cue.max),
                    ],
                );
                reading_gap(&mut error, low, cue.max);
                return Err(error);
            }
            let anchor = cue.narration_span.as_ref().and_then(|key| {
                anchors.get(key).map(|a| {
                    used.insert(key.clone());
                    a
                })
            });
            if anchor.is_some_and(|a| {
                !a.start.is_finite() || !a.end.is_finite() || a.start < 0. || a.start >= a.end
            }) {
                return Err(conflict(
                    beat,
                    "An audio anchor needs a finite nonnegative start and a later end.",
                    std::slice::from_ref(&cue.id),
                    vec!["audio interval".into()],
                ));
            }
            let role_weight = if beat.phrasing.eq_ignore_ascii_case("Settle") {
                1.2
            } else {
                1.
            };
            let (target, weight) = anchor.map_or((cue.pref, role_weight), |a| {
                let w = 0.2 * role_weight;
                ((a.end - a.start + w * cue.pref) / (1. + w), 1. + w)
            });
            row.push(Variable {
                id: cue.id.clone(),
                floor,
                low,
                high: cue.max,
                target,
                weight,
                duration: target.clamp(low, cue.max),
                anchor: anchor.map(|a| a.start),
            });
        }
        if row.is_empty() {
            let floor = reading_floor(&beat.caption, 0.);
            row.push(Variable {
                id: format!("{}/hold", beat.id),
                floor,
                low: floor,
                high: f64::MAX,
                target: 2_f64.max(floor),
                weight: 1.,
                duration: 2_f64.max(floor),
                anchor: None,
            });
        }
        result.push(row);
    }
    if let Some(key) = anchors.keys().find(|k| !used.contains(*k)) {
        return Err(Diagnostic::error(
            "E_AUDIO_SPAN",
            "Pass2_Timeline",
            format!("No cue binds narration span '{key}'."),
        ));
    }
    Ok(result)
}

/// Eliminate the settle variables. For a shared multiplier x the optimal build
/// durations are clipped affine functions of x. The KKT residual is monotone,
/// including the kinks where a settle reaches an interval bound.
fn solve_phrase(beats: &[Beat], rows: &mut [Vec<Variable>]) -> Result<()> {
    // The reduced QP depends only on role, bounds and the weighted audio target.
    // Dependency edges and absolute anchor starts are applied by the STN afterwards.
    static CACHE: crate::cache::Cache<Vec<f64>> = std::sync::LazyLock::new(crate::cache::cache);
    let mut hash = blake3::Hasher::new();
    for (beat, row) in beats.iter().zip(rows.iter()) {
        hash.update(&(row.len() as u64).to_le_bytes());
        hash.update(&[
            u8::from(beat.phrasing.eq_ignore_ascii_case("build")),
            u8::from(beat.phrasing.eq_ignore_ascii_case("settle")),
        ]);
        for cue in &beat.cues {
            hash.update(&(cue.id.len() as u64).to_le_bytes());
            hash.update(cue.id.as_bytes());
            hash.update(&(cue.after.len() as u64).to_le_bytes());
            for dependency in &cue.after {
                hash.update(&(dependency.len() as u64).to_le_bytes());
                hash.update(dependency.as_bytes());
            }
        }
        for v in row {
            for x in [v.low, v.high, v.target, v.weight] {
                hash.update(&x.to_le_bytes());
            }
        }
    }
    let key = *hash.finalize().as_bytes();
    if let Some(cached) = crate::cache::get(&CACHE, &key) {
        for (v, d) in rows.iter_mut().flatten().zip(cached) {
            v.duration = d;
        }
        return Ok(());
    }
    solve_phrase_uncached(beats, rows)?;
    crate::cache::insert(
        &CACHE,
        key,
        rows.iter().flatten().map(|v| v.duration).collect(),
    );
    Ok(())
}
/// Select a serial cue chain. A parallel sibling can remain short while its
/// beat as a whole receives the pause required by the phrase.
fn longest_chain(beat: &Beat, row: &[Variable], weight: impl Fn(&Variable) -> f64) -> Vec<usize> {
    if beat.cues.is_empty() {
        return vec![0];
    }
    let indices: BTreeMap<_, _> = beat
        .cues
        .iter()
        .enumerate()
        .map(|(i, c)| (c.id.as_str(), i))
        .collect();
    let mut paths: Vec<Option<(f64, Vec<usize>)>> = vec![None; row.len()];
    for _ in 0..row.len() {
        let mut changed = false;
        for (i, cue) in beat.cues.iter().enumerate() {
            if paths[i].is_some() {
                continue;
            }
            let parents: Vec<_> = cue
                .after
                .iter()
                .filter_map(|id| indices.get(id.as_str()).copied())
                .collect();
            if parents.iter().any(|&parent| paths[parent].is_none()) {
                continue;
            }
            let (cost, mut path) = parents
                .iter()
                .filter_map(|&parent| paths[parent].as_ref())
                .max_by(|left, right| left.0.total_cmp(&right.0))
                .cloned()
                .unwrap_or_default();
            path.push(i);
            paths[i] = Some((cost + weight(&row[i]), path));
            changed = true;
        }
        if !changed {
            break;
        }
    }
    paths
        .into_iter()
        .flatten()
        .max_by(|left, right| left.0.total_cmp(&right.0))
        .map_or_else(Vec::new, |(_, path)| path)
}

fn solve_phrase_uncached(beats: &[Beat], rows: &mut [Vec<Variable>]) -> Result<()> {
    let builds: Vec<_> = beats
        .iter()
        .enumerate()
        .filter(|(_, b)| b.phrasing.eq_ignore_ascii_case("build"))
        .flat_map(|(i, _)| (0..rows[i].len()).map(move |j| (i, j)))
        .collect();
    let settle = beats
        .iter()
        .position(|b| b.phrasing.eq_ignore_ascii_case("settle"));
    let Some(settle) = settle.filter(|_| !builds.is_empty()) else {
        return Ok(());
    };
    let factor = 1.15 / builds.len() as f64;
    let required = factor * builds.iter().map(|&(i, j)| rows[i][j].low).sum::<f64>();
    let duration = |chain: &[usize], weight: fn(&Variable) -> f64| {
        chain.iter().map(|&j| weight(&rows[settle][j])).sum::<f64>()
    };
    let mut chain = longest_chain(&beats[settle], &rows[settle], |cue| cue.duration);
    if chain.is_empty() {
        return Ok(());
    } // The scheduler reports dependency cycles.
    if duration(&chain, |v| v.high) + 1e-12 < required {
        chain = longest_chain(&beats[settle], &rows[settle], |cue| cue.high);
    }
    let upper = duration(&chain, |v| v.high);
    if upper + 1e-12 < required {
        let mut ids: Vec<_> = chain.iter().map(|&j| rows[settle][j].id.clone()).collect();
        let mut limits = vec![
            format!("longest possible Settle chain <= {upper}"),
            "settle >= 1.15 * mean(build)".into(),
        ];
        for &(i, j) in &builds {
            let cue = &rows[i][j];
            ids.push(cue.id.clone());
            limits.push(format!("{} >= {}", cue.id, cue.low));
        }
        return Err(conflict(
            &beats[settle],
            "No serial path in this Settle beat can satisfy phrase breathing.",
            &ids,
            limits,
        ));
    }

    let projected = |cue: &Variable, a: f64, multiplier: f64| {
        (cue.target + multiplier * a / cue.weight).clamp(cue.low, cue.high)
    };
    let residual = |multiplier: f64| {
        let recovery: f64 = chain
            .iter()
            .map(|&j| projected(&rows[settle][j], 1., multiplier))
            .sum();
        let effort: f64 = builds
            .iter()
            .map(|&(i, j)| projected(&rows[i][j], -factor, multiplier))
            .sum();
        recovery - factor * effort
    };
    if residual(0.) >= 0. {
        return Ok(());
    }
    let (mut lo, mut hi) = (0., 1.);
    while residual(hi) < -1e-12 && hi < f64::MAX / 2. {
        hi *= 2.;
    }
    for _ in 0..84 {
        let mid = lo + (hi - lo) * 0.5;
        if residual(mid) < -1e-12 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    for (i, j) in builds {
        let cue = &mut rows[i][j];
        cue.duration = projected(cue, -factor, hi);
    }
    for j in chain {
        let cue = &mut rows[settle][j];
        cue.duration = projected(cue, 1., hi);
    }
    Ok(())
}

pub fn timeline(
    scene: &SemanticScene,
    anchors: &BTreeMap<String, AudioAnchor>,
) -> Result<(Vec<BeatTime>, Vec<CueTime>)> {
    let mut rows = variables(scene, anchors)?;
    let mut first = 0;
    for (i, b) in scene.beats.iter().enumerate() {
        if b.phrasing.eq_ignore_ascii_case("settle") || i + 1 == scene.beats.len() {
            solve_phrase(&scene.beats[first..=i], &mut rows[first..=i])?;
            first = i + 1;
        }
    }
    let mut beat_times = Vec::new();
    let mut cues = Vec::new();
    let mut clock: f64 = 0.;
    let mut history = BTreeMap::new();
    for (b, vars) in scene.beats.iter().zip(rows) {
        let index: BTreeMap<_, _> = vars
            .iter()
            .enumerate()
            .map(|(i, v)| (v.id.as_str(), i))
            .collect();
        if index.len() != vars.len() {
            return Err(conflict(
                b,
                "Duplicate cue ID within a beat.",
                &[],
                vec!["cue identity".into()],
            ));
        }
        let mut ends = vec![None; vars.len()];
        let mut seen = BTreeSet::new();
        let mut result = vec![None; vars.len()];
        while seen.len() < vars.len() {
            let old = seen.len();
            for (i, v) in vars.iter().enumerate() {
                if seen.contains(&i) {
                    continue;
                }
                let mut start = clock.max(v.anchor.unwrap_or(clock));
                let mut ready = true;
                for dep in b.cues.get(i).into_iter().flat_map(|c| &c.after) {
                    let end = if let Some(&j) = index.get(dep.as_str()) {
                        ends[j]
                    } else if let Some(t) = history.get(dep) {
                        Some(*t)
                    } else {
                        return Err(conflict(
                            b,
                            "Unknown or forward cross-beat cue dependency.",
                            &[v.id.clone(), dep.clone()],
                            vec![format!("{dep} precedes {}", v.id)],
                        ));
                    };
                    if let Some(t) = end {
                        start = start.max(t);
                    } else {
                        ready = false;
                        break;
                    }
                }
                if ready {
                    let end = start + v.duration;
                    if !end.is_finite() || end <= start {
                        return Err(conflict(
                            b,
                            "Cue end cannot be represented on the timeline.",
                            std::slice::from_ref(&v.id),
                            vec!["finite duration".into()],
                        ));
                    }
                    ends[i] = Some(end);
                    seen.insert(i);
                    result[i] = Some(CueTime {
                        id: v.id.clone(),
                        beat_id: b.id.clone(),
                        start,
                        end,
                        reading_floor: v.floor,
                    });
                }
            }
            if seen.len() == old {
                // Follow pending edges until an actual cycle repeats; descendants are excluded.
                let mut chain = Vec::new();
                let mut i = (0..vars.len()).find(|i| !seen.contains(i)).unwrap();
                let cycle = loop {
                    if let Some(pos) = chain.iter().position(|n| *n == i) {
                        break &chain[pos..];
                    }
                    chain.push(i);
                    i = b.cues[i]
                        .after
                        .iter()
                        .filter_map(|s| index.get(s.as_str()).copied())
                        .find(|i| !seen.contains(i))
                        .unwrap();
                };
                let ids: Vec<_> = cycle.iter().map(|&i| vars[i].id.clone()).collect();
                return Err(conflict(
                    b,
                    "Cue precedence contains a cycle.",
                    &ids,
                    ids.iter()
                        .enumerate()
                        .map(|(i, id)| format!("{} precedes {id}", ids[(i + 1) % ids.len()]))
                        .collect(),
                ));
            }
        }
        let start = clock;
        for c in result.into_iter().flatten() {
            clock = clock.max(c.end);
            history.insert(c.id.clone(), c.end);
            cues.push(c);
        }
        beat_times.push(BeatTime {
            id: b.id.clone(),
            start,
            end: clock,
            template: b.template.clone(),
            phrasing: b.phrasing.clone(),
        });
    }
    Ok((beat_times, cues))
}
