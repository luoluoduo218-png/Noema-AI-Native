pub mod evidence;
use noema_ir::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Finding {
    pub code: String,
    pub beat: String,
    pub time: f64,
    pub entities: Vec<VisualInstanceId>,
    pub region: Rect,
    pub detail: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub scene: String,
    pub hard_errors: Vec<Finding>,
    pub diagnostics: Vec<Diagnostic>,
    #[serde(default)]
    pub layout_metrics: LayoutMetrics,
    pub aesthetic_score: f64,
    pub checked_times: usize,
    pub mask_confirmations: usize,
    pub min_text_height_vu: f64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LayoutMetrics {
    pub peak_visible_entities: usize,
    #[serde(default)]
    pub peak_at: Option<f64>,
    #[serde(default)]
    pub closest_edge_at: Option<f64>,
    pub min_text_height: Option<f64>,
    pub min_text_clearance: Option<f64>,
    pub degraded_labels: usize,
}
pub fn visible_load(draws: &[Draw]) -> usize {
    draws
        .iter()
        .filter(|d| {
            d.opacity >= 0.1
                && d.color[3] > 0
                && (text(d) || foreground(d))
                && d.semantic != "caption"
        })
        .map(|d| &d.id.math_id)
        .collect::<BTreeSet<_>>()
        .len()
}
impl Report {
    pub fn passed(&self) -> bool {
        self.hard_errors.is_empty() && self.diagnostics.iter().all(|d| d.severity != "Error")
    }
}
pub use noema_ir::draw_bounds as bounds;
fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x = a[0].max(b[0]);
    let y = a[1].max(b[1]);
    let w = (a[0] + a[2]).min(b[0] + b[2]) - x;
    let h = (a[1] + a[3]).min(b[1] + b[3]) - y;
    if w > 0. && h > 0. {
        Some([x, y, w, h])
    } else {
        None
    }
}
fn text(d: &Draw) -> bool {
    matches!(&d.shape, Shape::Asset { .. })
}
fn foreground(d: &Draw) -> bool {
    matches!(
        d.semantic.as_str(),
        "vector" | "arrowhead" | "mesh" | "curve" | "point"
    )
}
fn needs_test(a: &Draw, b: &Draw) -> bool {
    if a.id == b.id {
        return false;
    }
    if let (Some((p, _)), Some((q, _))) = (
        a.id.instance_path.split_once("/glyph:"),
        b.id.instance_path.split_once("/glyph:"),
    ) {
        if p == q {
            return false;
        }
    }
    let leader_hits_text = |leader: &Draw, other: &Draw| {
        leader.semantic == "callout_leader" && text(other)
            || leader.semantic == "callout_text" && foreground(other)
    };
    leader_hits_text(a, b)
        || leader_hits_text(b, a)
        || (text(a) && text(b))
        || a.id.math_id != b.id.math_id
            && (a.semantic == "label" && foreground(b) || b.semantic == "label" && foreground(a))
}
fn grow(a: Rect, pad: f64) -> Rect {
    [a[0] - pad, a[1] - pad, a[2] + 2. * pad, a[3] + 2. * pad]
}
fn beat_at(ir: &ResolvedScene, t: f64) -> &str {
    ir.beats
        .iter()
        .rev()
        .find(|b| b.start <= t)
        .map_or("", |b| b.id.as_str())
}
fn ink_overlap(ir: &ResolvedScene, a: &Draw, b: &Draw, rect: Rect) -> Result<bool> {
    let clip = [
        rect[0].floor(),
        rect[1].floor(),
        (rect[0] + rect[2]).ceil() - rect[0].floor(),
        (rect[1] + rect[3]).ceil() - rect[1].floor(),
    ];
    let mask = |d: &Draw| {
        noema_render::draw_mask(ir, d, clip, 1.)
            .map_err(|e| Diagnostic::error("E_MASK", "Checker", e))
    };
    let (_, _, a) = mask(a)?;
    let (_, _, b) = mask(b)?;
    Ok(a.iter().zip(b).any(|(&x, y)| x > 0 && y > 0))
}
pub fn check(ir: &ResolvedScene, min_text_height_vu: f64) -> Result<Report> {
    check_times(ir, min_text_height_vu, &reference_times(ir)?)
}
pub fn reference_times(ir: &ResolvedScene) -> Result<Vec<f64>> {
    if ir.duration * 12. > 1_000_000. {
        return Err(Diagnostic::error(
            "E_CHECK_BUDGET",
            "Checker",
            "more than one million reference sample times; split the lesson into shorter scenes",
        ));
    }
    let mut times = vec![0., ir.duration];
    times.extend(ir.tracks.iter().flat_map(|t| t.keys.iter().map(|k| k.time)));
    times.extend(ir.camera_track.iter().map(|k| k.time));
    // Keyframes plus regular interior samples. Local coverage is confirmed at the
    // reference raster resolution. The sampling cadence is recorded in README.
    times.extend((1..(ir.duration * 12.).ceil() as usize).map(|n| n as f64 / 12.));
    times.sort_by(f64::total_cmp);
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-8);
    Ok(times)
}

/// Check only the supplied, already selected times in a scene.
pub fn check_times(ir: &ResolvedScene, min_text_height_vu: f64, times: &[f64]) -> Result<Report> {
    Schedule::new(ir)?.check(min_text_height_vu, times)
}

/// Keep a validated, immutable scene borrowed for partitioned reference checks.
pub struct Schedule<'a>(&'a ResolvedScene);
impl<'a> Schedule<'a> {
    pub fn new(ir: &'a ResolvedScene) -> Result<Self> {
        validate(ir)?;
        Ok(Self(ir))
    }
    pub fn check(&self, min_text_height_vu: f64, times: &[f64]) -> Result<Report> {
        checked_times(self.0, min_text_height_vu, times)
    }
}
fn checked_times(ir: &ResolvedScene, min_text_height_vu: f64, times: &[f64]) -> Result<Report> {
    if !min_text_height_vu.is_finite() || min_text_height_vu < 0. {
        return Err(Diagnostic::error(
            "E_OPTION",
            "Checker",
            "invalid minimum text height",
        ));
    }
    if times.is_empty()
        || times
            .iter()
            .any(|t| !t.is_finite() || *t < 0. || *t > ir.duration)
    {
        return Err(Diagnostic::error(
            "E_CHECK_TIME",
            "Checker",
            "invalid review time",
        ));
    }
    let mut report = Report {
        scene: ir.name.clone(),
        hard_errors: vec![],
        diagnostics: ir.diagnostics.clone(),
        layout_metrics: LayoutMetrics {
            degraded_labels: ir
                .diagnostics
                .iter()
                .filter(|d| d.code == "DEGRADED")
                .count(),
            ..Default::default()
        },
        aesthetic_score: 0.,
        checked_times: times.len(),
        mask_confirmations: 0,
        min_text_height_vu,
    };
    let mut seen = BTreeSet::new();
    let view = [0., 0., ir.viewport[0], ir.viewport[1]];
    let mut score = 0.;
    for &t in times {
        let frame = eval(ir, t);
        let rects: Vec<_> = frame.draws.iter().map(|d| bounds(ir, d)).collect();
        let beat = beat_at(ir, t);
        let mut flag = |code: &str, ids: Vec<VisualInstanceId>, region: Rect, detail: String| {
            if seen.insert((beat.to_string(), code.to_string(), ids.clone())) {
                report.hard_errors.push(Finding {
                    code: code.into(),
                    beat: beat.into(),
                    time: t,
                    entities: ids,
                    region,
                    detail,
                });
            }
        };
        let metrics = &mut report.layout_metrics;
        let load = visible_load(&frame.draws);
        if load > metrics.peak_visible_entities {
            metrics.peak_visible_entities = load;
            metrics.peak_at = Some(t);
        }
        let mut legibility: f64 = 1.;
        let mut clearance: f64 = 1.;
        for id in ir.frame_semantics.readouts.keys() {
            if !ir.read_value(id, t).is_some_and(f64::is_finite) {
                flag(
                    "E_READOUT_DOMAIN",
                    vec![VisualInstanceId {
                        math_id: id.clone(),
                        instance_path: String::new(),
                    }],
                    view,
                    format!("undefined readout {id}"),
                );
            }
        }
        // Every collision rule has at least one text, label or callout endpoint.
        // Keep original draw order for stable diagnostics.
        let mut annotations = Vec::new();
        let padded: Vec<_> = rects.iter().map(|&r| grow(r, 1.)).collect();
        for (i, d) in frame.draws.iter().enumerate() {
            let r = rects[i];
            if (r[0] < -0.01
                || r[1] < -0.01
                || r[0] + r[2] > view[2] + 0.01
                || r[1] + r[3] > view[3] + 0.01)
                && !matches!(
                    d.semantic.as_str(),
                    "background" | "panel" | "grid" | "axis"
                )
            {
                flag(
                    "E_VIEWPORT",
                    vec![d.id.clone()],
                    r,
                    "object extends outside the logical viewport".into(),
                );
            }
            if text(d) {
                if d.opacity >= 0.99 {
                    let margin = r[0]
                        .min(r[1])
                        .min(view[2] - r[0] - r[2])
                        .min(view[3] - r[1] - r[3]);
                    metrics.min_text_height =
                        Some(metrics.min_text_height.map_or(r[3], |x| x.min(r[3])));
                    if metrics.min_text_clearance.is_none_or(|v| margin < v) {
                        metrics.closest_edge_at = Some(t);
                    }
                    metrics.min_text_clearance =
                        Some(metrics.min_text_clearance.map_or(margin, |x| x.min(margin)));
                    legibility = legibility.min((r[3] / 24.).clamp(0., 1.));
                    clearance = clearance.min((margin / 36.).clamp(0., 1.));
                }
                if r[3] < min_text_height_vu && d.opacity >= 0.99 {
                    flag(
                        "E_TEXT_SIZE",
                        vec![d.id.clone()],
                        r,
                        if d.semantic == "caption" {
                            format!("Caption height {:.2} vu. Shorten the explanation or split it across cues.", r[3])
                        } else {
                            format!("asset height {:.2} vu", r[3])
                        },
                    );
                }
                // Contrast of intended solid text against the closest containing panel.
                // Fade-in/out is evaluated at its fully visible endpoint.
                if d.opacity >= 0.99 {
                    let bg = frame.draws[..i]
                        .iter()
                        .zip(&rects[..i])
                        .rev()
                        .find(|(x, br)| {
                            x.semantic == "panel"
                                && r[0] >= br[0]
                                && r[1] >= br[1]
                                && r[0] + r[2] <= br[0] + br[2]
                                && r[1] + r[3] <= br[1] + br[3]
                        })
                        .map_or(ir.background, |(x, _)| x.color);
                    let mut ink = d.color;
                    let alpha = ink[3] as f64 / 255.;
                    for i in 0..3 {
                        ink[i] =
                            (alpha * ink[i] as f64 + (1. - alpha) * bg[i] as f64).round() as u8;
                    }
                    let ratio = noema_math_layout::color::contrast(ink, bg);
                    let lc = noema_math_layout::color::apca(ink, bg).abs();
                    if ratio < 4.5 || lc < 60. {
                        flag(
                            "E_CONTRAST",
                            vec![d.id.clone()],
                            r,
                            format!("WCAG {ratio:.2}, APCA |Lc| {lc:.2}"),
                        );
                    }
                }
            }
            let annotation = text(d) || matches!(d.semantic.as_str(), "label" | "callout_text");
            let (prefix, labels) = if annotation {
                (i, &[][..])
            } else {
                (0, annotations.as_slice())
            };
            for j in (0..prefix).chain(labels.iter().copied()) {
                let Some(overlap) =
                    intersect(padded[i], padded[j]).and_then(|r| intersect(r, view))
                else {
                    continue;
                };
                let other = &frame.draws[j];
                if !needs_test(d, other) {
                    continue;
                }
                report.mask_confirmations += 1;
                if ink_overlap(ir, other, d, overlap)? {
                    flag(
                        "E_INK_OVERLAP",
                        vec![other.id.clone(), d.id.clone()],
                        overlap,
                        "reference raster contains shared ink".into(),
                    );
                }
            }
            if annotation {
                annotations.push(i);
            }
        }
        if load > 0 {
            score += 0.5 * legibility
                + 0.25 * clearance
                + 0.25 / (1. + load.saturating_sub(6) as f64 / 10.);
        }
    }
    report.aesthetic_score = 100. * score
        / report.checked_times as f64
        / (1. + 0.05 * report.layout_metrics.degraded_labels as f64);
    Ok(report)
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoftPatch {
    pub beat: String,
    pub weights: Vec<f64>,
}
pub fn apply_patch(scene: &mut SemanticScene, patch: SoftPatch) -> Result<()> {
    let b = scene
        .beats
        .iter_mut()
        .find(|b| b.id == patch.beat)
        .ok_or_else(|| Diagnostic::error("E_PATCH", "Advisor", "unknown beat"))?;
    if b.weights.len() != patch.weights.len()
        || patch.weights.len() < 2
        || patch.weights.iter().any(|x| !x.is_finite() || *x <= 0.)
    {
        return Err(Diagnostic::error(
            "E_PATCH",
            "Advisor",
            "provide positive weights for existing template columns",
        ));
    }
    b.weights = patch.weights;
    Ok(())
}
pub fn patch_passes(old: &Report, new: &Report) -> bool {
    let signature = |r: &Report| {
        r.hard_errors
            .iter()
            .map(|f| (f.beat.clone(), f.code.clone(), f.entities.clone()))
            .collect::<BTreeSet<_>>()
    };
    let diagnostics = |r: &Report| {
        r.diagnostics
            .iter()
            .filter(|d| d.severity != "Info")
            .map(|d| (d.code.clone(), d.beat_id.clone(), d.message.clone()))
            .collect::<BTreeSet<_>>()
    };
    signature(new).is_subset(&signature(old))
        && diagnostics(new).is_subset(&diagnostics(old))
        && new.layout_metrics.peak_visible_entities <= old.layout_metrics.peak_visible_entities
        && new.layout_metrics.degraded_labels <= old.layout_metrics.degraded_labels
        && new.layout_metrics.min_text_height.unwrap_or(0.) + 1e-6
            >= old.layout_metrics.min_text_height.unwrap_or(0.)
        && new.aesthetic_score + 1e-6 >= old.aesthetic_score
}
pub fn skill_progress(parent: &Beat, children: &[&Beat], round: u32) -> Result<()> {
    let footprint = |b: &Beat| b.slots.values().flatten().collect::<BTreeSet<_>>().len();
    let before = footprint(parent);
    let after = children.iter().map(|b| footprint(b)).max().unwrap_or(0);
    if round == 0
        || round > 2
        || children.len() < 2
        || children.iter().any(|b| footprint(b) == 0)
        || after >= before
    {
        let mut d = Diagnostic::error(
            "E_SKILL_CIRCUIT_OPEN",
            "Pedagogy",
            "split did not reduce maximum active entities or exhausted two rounds",
        );
        d.metrics = BTreeMap::from([
            ("before".into(), json!(before)),
            ("after".into(), json!(after)),
            ("round".into(), json!(round)),
        ]);
        return Err(d);
    }
    Ok(())
}
