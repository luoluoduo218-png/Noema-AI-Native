//! Shared exact reference checks for lesson edits and project drafts.
use crate::fail;
use noema_checker::Report;
use noema_ir::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Write},
};
pub fn feed(hash: &mut blake3::Hasher, value: &impl Serialize) -> Result<()> {
    // Buffer serialization: feeding each punctuation byte separately into
    // BLAKE3 dominates the cost of reviewing a dense sampled curve.
    let mut bytes = io::BufWriter::with_capacity(16384, &mut *hash);
    serde_json::to_writer(&mut bytes, value).map_err(|e| fail(e.to_string()))?;
    bytes.flush().map_err(|e| fail(e.to_string()))?;
    drop(bytes);
    hash.update(b"\n");
    Ok(())
}

fn add_keys<T>(items: &[T], start: f64, end: f64, time: impl Fn(&T) -> f64) -> &[T] {
    let lo = items
        .partition_point(|k| time(k) <= start)
        .saturating_sub(1);
    let hi = (items.partition_point(|k| time(k) <= end) + 1).min(items.len());
    &items[lo..hi]
}

pub fn dependencies<'a>(
    ir: &'a ResolvedScene,
    version: &str,
    fps: u32,
) -> Result<(blake3::Hasher, BTreeMap<&'a str, String>)> {
    let mut global = blake3::Hasher::new();
    let mut asset_hashes = BTreeMap::new();
    {
        // Match every field so adding a new evaluator dependency also updates the cache contract.
        let MotionPlan {
            callouts: _,
            contours,
            samples,
            plots,
            pointers,
            chords,
            linear: _, // Interpolation mode is included with each active track.
        } = &ir.motion;
        feed(
            &mut global,
            &(
                &version,
                fps,
                ir.duration,
                ir.viewport,
                ir.background,
                &ir.font_manifest_sha256,
                &ir.frame_semantics.readouts,
                contours,
                samples,
                plots,
                pointers,
                chords,
            ),
        )?;
        for (key, asset) in &ir.assets {
            let mut h = blake3::Hasher::new();
            feed(&mut h, asset)?;
            asset_hashes.insert(key.as_str(), h.finalize().to_hex().to_string());
        }
    }
    Ok((global, asset_hashes))
}

pub fn beat_key(
    ir: &ResolvedScene,
    b: &BeatTime,
    times: &[f64],
    base: &blake3::Hasher,
    asset_hashes: &BTreeMap<&str, String>,
) -> Result<String> {
    let mut hash = base.clone();
    feed(&mut hash, &(b, times))?;
    let lo = times[0];
    let hi = *times.last().unwrap();
    for (path, binding) in &ir.motion.callouts {
        if binding.start <= hi && binding.beat_end >= lo {
            feed(&mut hash, &(path, binding))?;
        }
    }
    for beat in ir.beats.iter().filter(|b| b.end >= lo && b.start <= hi) {
        feed(&mut hash, &beat)?
    }
    for (id, track) in &ir.parameters {
        feed(&mut hash, &(id, track.at(lo)))?;
        for span in track.spans.iter().filter(|s| s.end >= lo && s.start <= hi) {
            feed(&mut hash, &span)?
        }
    }
    feed(&mut hash, &add_keys(&ir.camera_track, lo, hi, |k| k.time))?;
    let mut used = BTreeSet::new();
    let mut asset_for = |d: &Draw| {
        if let Shape::Asset { key, .. } = &d.shape {
            used.insert(key.clone());
            if matches!(d.semantic.as_str(), "parameter_readout" | "index_readout") {
                used.extend(READOUT_CHARACTERS.chars().map(|c| format!("{key}/{c}")));
            }
            if d.semantic == "contour_key" {
                used.extend(
                    CONTOUR_DIGITS
                        .chars()
                        .map(|c| format!("{CONTOUR_FONT}/{c}")),
                );
            }
        }
    };
    for c in ir.captions.iter().filter(|c| c.start <= hi && c.end >= lo) {
        feed(&mut hash, &c)?;
        c.lines.iter().for_each(&mut asset_for);
    }
    for track in &ir.tracks {
        if track.keys.first().is_none_or(|k| k.time > hi)
            || track.keys.last().is_some_and(|k| k.time < lo)
        {
            continue;
        }
        let keys = add_keys(&track.keys, lo, hi, |k| k.time);
        // A dormant track between two visible appearances contributes no ink.
        // Changing its future entrance must not invalidate the gap.
        if keys.iter().all(|k| k.draw.opacity == 0.) {
            continue;
        }
        feed(&mut hash, &keys)?;
        feed(
            &mut hash,
            &ir.motion.linear.contains(&keys[0].draw.id.instance_path),
        )?;
        for key in keys {
            asset_for(&key.draw)
        }
    }
    for id in used {
        feed(&mut hash, &(&id, asset_hashes.get(id.as_str())))?;
    }
    Ok(hash.finalize().to_hex().to_string())
}

// Same reference clock as check(), partitioned at the right-open beat boundaries.
// Bind cache entries to actual resolved track neighborhoods, not just source text:
// a previous beat can change the next transition even when its DSL is untouched.
#[derive(Default, Serialize, Deserialize)]
pub struct LayoutCache {
    parts: BTreeMap<String, Report>,
    #[serde(skip)]
    last: Option<(String, Report)>,
}
impl LayoutCache {
    pub fn check(
        &mut self,
        ir: &ResolvedScene,
        only: Option<&str>,
        fresh: bool,
    ) -> Result<(Report, Vec<String>, Vec<String>)> {
        if only.is_some_and(|id| !ir.beats.iter().any(|b| b.id == id)) {
            return Err(fail("unknown beat"));
        }
        if !fresh && only.is_none() {
            if let Some((hash, r)) = &self.last {
                if hash == &ir.content_hash {
                    return Ok((
                        r.clone(),
                        vec![],
                        ir.beats.iter().map(|b| b.id.clone()).collect(),
                    ));
                }
            }
        }
        let schedule = noema_checker::Schedule::new(ir)?;
        let times = noema_checker::reference_times(ir)?;
        let (global, assets) = dependencies(ir, "reference", 12)?;
        let mut checked = vec![];
        let mut reused = vec![];
        let mut total = Report {
            scene: ir.name.clone(),
            hard_errors: vec![],
            diagnostics: ir
                .diagnostics
                .iter()
                .filter(|d| only.is_none() || d.beat_id.is_none() || d.beat_id.as_deref() == only)
                .cloned()
                .collect(),
            layout_metrics: Default::default(),
            aesthetic_score: 0.,
            checked_times: 0,
            mask_confirmations: 0,
            min_text_height_vu: 12.,
        };
        let mut keep = BTreeSet::new();
        for (i, b) in ir.beats.iter().enumerate() {
            if only.is_some_and(|id| id != b.id) {
                continue;
            }
            let lo = times.partition_point(|&t| t < b.start);
            let hi = ir.beats.get(i + 1).map_or(times.len(), |next| {
                times.partition_point(|&t| t < next.start)
            });
            let slice = &times[lo..hi];
            if slice.is_empty() {
                continue;
            }
            let key = beat_key(ir, b, slice, &global, &assets)?;
            keep.insert(key.clone());
            if fresh || !self.parts.contains_key(&key) {
                let mut report = schedule.check(12., slice)?;
                report.diagnostics.clear();
                self.parts.insert(key.clone(), report);
                checked.push(b.id.clone());
            } else {
                reused.push(b.id.clone());
            }
            let part = &self.parts[&key];
            total.checked_times += part.checked_times;
            total.mask_confirmations += part.mask_confirmations;
            total.hard_errors.extend_from_slice(&part.hard_errors);
            let m = &part.layout_metrics;
            let all = &mut total.layout_metrics;
            if m.peak_visible_entities > all.peak_visible_entities {
                all.peak_at = m.peak_at;
            }
            if m.min_text_clearance
                .is_some_and(|v| all.min_text_clearance.is_none_or(|old| v < old))
            {
                all.closest_edge_at = m.closest_edge_at;
            }
            all.peak_visible_entities = all.peak_visible_entities.max(m.peak_visible_entities);
            let min = |x: Option<f64>, y: Option<f64>| x.into_iter().chain(y).reduce(f64::min);
            all.min_text_height = min(all.min_text_height, m.min_text_height);
            all.min_text_clearance = min(all.min_text_clearance, m.min_text_clearance);
            total.aesthetic_score += part.aesthetic_score
                * part.checked_times as f64
                * (1. + 0.05 * m.degraded_labels as f64);
        }
        total.layout_metrics.degraded_labels = total
            .diagnostics
            .iter()
            .filter(|d| d.code == "DEGRADED")
            .count();
        total.aesthetic_score /= total.checked_times.max(1) as f64
            * (1. + 0.05 * total.layout_metrics.degraded_labels as f64);
        if only.is_none() {
            self.last = Some((ir.content_hash.clone(), total.clone()));
        }
        if only.is_none() || self.parts.len() > ir.beats.len() + 64 {
            self.parts.retain(|k, _| keep.contains(k));
        }
        Ok((total, checked, reused))
    }
}
