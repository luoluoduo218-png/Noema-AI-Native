//! Deterministic compilation of timing, panel constraints, camera trajectories and draw tracks.
mod assets;
mod cache;
pub mod camera;
mod captions;
mod discrete;
mod fields;
pub mod geometry;
mod incremental;
mod layout;
pub use incremental::EditCache;
mod lifecycle;
mod panels;
mod parameters;
mod primitives;
mod sandbox;
mod subject;
pub mod timing;
mod world;
use assets::Assets;
use layout::{Layout, Previous};
use noema_ir::*;
use std::collections::{BTreeMap, BTreeSet};
type Frame = BTreeMap<VisualInstanceId, Draw>;
fn palette(scene: &SemanticScene, role: &str) -> Color {
    let light = scene.theme.contains("light") || scene.theme.contains("paper");
    let rgb = match (role, light) {
        ("background", false) => [12, 19, 32],
        ("panel", false) => [18, 29, 46],
        ("grid", false) => [43, 62, 84],
        ("axis", false) => [111, 141, 160],
        ("contrast", false) => [255, 194, 120],
        ("invariant", false) => [130, 239, 215],
        ("operator", false) => [185, 183, 255],
        ("text", false) => [239, 243, 251],
        (_, false) => [158, 207, 255],
        ("background", true) => [235, 238, 243],
        ("panel", true) => [252, 251, 247],
        ("grid", true) => [209, 216, 224],
        ("axis", true) => [135, 150, 165],
        ("contrast", true) => [130, 55, 10],
        ("invariant", true) => [5, 89, 77],
        ("operator", true) => [69, 55, 138],
        ("text", true) => [25, 35, 48],
        (_, true) => [29, 73, 119],
    };
    [rgb[0], rgb[1], rgb[2], 255]
}
fn draw(
    id: &str,
    path: &str,
    layer: i32,
    semantic: &str,
    shape: Shape,
    color: Color,
    origin: Option<Point>,
) -> Draw {
    Draw {
        id: VisualInstanceId {
            math_id: id.into(),
            instance_path: path.into(),
        },
        layer,
        semantic: semantic.into(),
        shape,
        color,
        opacity: 1.,
        camera_origin: origin,
        screen_offset: [0.; 2],
    }
}
fn windows(cues: &[CueTime], b: &Beat) -> Vec<CueTime> {
    cues.iter().filter(|t| t.beat_id == b.id).cloned().collect()
}
fn style(scene: &SemanticScene, b: &Beat, ts: &[CueTime], time: f64, frame: &mut Frame) {
    let mut focuses = Vec::new();
    for (cue, window) in b.cues.iter().zip(ts).filter(|(_, w)| time >= w.start) {
        for action in cue.actions.iter().filter(|a| a.kind == "focus") {
            let amount = (world::amount(time, window) * 2.).min(1.);
            focuses.push((window.start, action, amount));
        }
    }
    focuses.sort_by(|a, b| a.0.total_cmp(&b.0));
    if !focuses.is_empty() {
        let panels: BTreeMap<_, _> = frame
            .values()
            .filter(|d| d.semantic == "panel")
            .filter_map(|d| {
                let name = d.id.instance_path.strip_prefix("panel:")?;
                Some((name.to_owned(), d.color))
            })
            .collect();
        for d in frame.values_mut() {
            if matches!(d.semantic.as_str(), "panel" | "caption" | "backdrop") {
                continue;
            }
            let mut amount = 0.;
            for (_, action, phase) in &focuses {
                let hit = action.targets.iter().any(|id| {
                    d.id.math_id == *id || d.id.instance_path.contains(&format!("/eq:{id}/"))
                });
                let target = if hit { 0. } else { 1. };
                amount += (target - amount) * phase;
            }
            if amount <= 0. {
                continue;
            }
            let bg = lifecycle::view_name(d)
                .and_then(|name| panels.get(name).copied())
                .unwrap_or_else(|| palette(scene, "background"));
            if lifecycle::data_geometry(d) {
                d.color = noema_math_layout::color::dim_data(d.color, bg, d.opacity, amount);
            } else {
                let dim = noema_math_layout::color::dim(
                    d.color,
                    bg,
                    matches!(d.shape, Shape::Asset { .. }),
                );
                d.color = std::array::from_fn(|i| {
                    (d.color[i] as f64 + (dim[i] as f64 - d.color[i] as f64) * amount).round() as u8
                });
            }
        }
    }
    for (cue, w) in b.cues.iter().zip(ts) {
        for a in &cue.actions {
            if a.kind == "link_pulse" && time >= w.start && time <= w.end {
                let phase = ((time - w.start) / (w.end - w.start)).clamp(0., 1.);
                let amount = 0.64 * libm::sin(std::f64::consts::PI * phase).powi(2);
                for d in frame.values_mut() {
                    if !a.targets.contains(&d.id.math_id) {
                        continue;
                    }
                    let in_equation = d.id.instance_path.contains("/eq:");
                    if in_equation
                        && a.by
                            .as_ref()
                            .is_some_and(|eq| !d.id.instance_path.contains(&format!("/eq:{eq}/")))
                    {
                        continue;
                    }
                    let accent = palette(scene, "contrast");
                    for (channel, highlight) in d.color.iter_mut().zip(accent).take(3) {
                        *channel = (*channel as f64 + (highlight as f64 - *channel as f64) * amount)
                            .round() as u8;
                    }
                }
            }
        }
    }
    visibility(b, ts, time, frame);
}

fn visibility(beat: &Beat, times: &[CueTime], time: f64, frame: &mut Frame) {
    let mut targets: BTreeMap<&str, Vec<(f64, f64, f64)>> = BTreeMap::new();
    for (cue, window) in beat.cues.iter().zip(times) {
        for action in &cue.actions {
            let span = window.end - window.start;
            let (stagger, duration, to) = match action.kind.as_str() {
                "hide" => (0., span, 0.),
                "reveal_steps" => {
                    let count = action.targets.len().max(1) as f64;
                    let stagger = action
                        .stagger
                        .unwrap_or(span / (count + 1.))
                        .min(span / count);
                    (stagger, span - (count - 1.) * stagger, 1.)
                }
                _ => continue,
            };
            let duration = duration.max(1e-9);
            for (i, id) in action.targets.iter().enumerate() {
                let begin = window.start + stagger * i as f64;
                targets.entry(id).or_default().push((begin, duration, to));
            }
        }
    }
    for (id, mut changes) in targets {
        changes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let fade = |from, to, start, duration, at| {
            let phase: f64 = (at - start) / duration;
            from + (to - from) * noema_ir::smooth(phase.clamp(0., 1.)).clamp(0., 1.)
        };
        let initial = 1. - changes[0].2;
        let mut active = (initial, initial, changes[0].0, changes[0].1);
        for (start, duration, to) in changes.into_iter().take_while(|x| x.0 <= time) {
            let from = fade(active.0, active.1, active.2, active.3, start);
            active = (from, to, start, duration);
        }
        let alpha = fade(active.0, active.1, active.2, active.3, time);
        let equation = format!("/eq:{id}/");
        for draw in frame
            .values_mut()
            .filter(|draw| draw.id.math_id == id || draw.id.instance_path.contains(&equation))
        {
            draw.opacity *= alpha;
        }
    }
}
fn sample_times(scene: &SemanticScene, b: &Beat, w: &BeatTime, ts: &[CueTime]) -> Vec<f64> {
    let mut times = vec![w.start, w.end];
    if b.cues.iter().flat_map(|cue| &cue.actions).any(|action| {
        matches!(
            action.kind.as_str(),
            "annotate" | "annotate_angle" | "measure"
        )
    }) {
        times.push(transient_fade_start(w));
    }
    for (cue, t) in b.cues.iter().zip(ts) {
        times.extend([t.start, t.end]);
        for a in &cue.actions {
            let n = match a.kind.as_str() {
                "transform" => 12,
                "focus" => 2,
                "link_pulse" => 8,
                "sweep" | "sweep_log" => 40,
                "hide" => 4,
                "trace" => 14,
                "camera_frame" | "camera_zoom_to" => 12,
                "reveal_steps" => 4,
                _ => 1,
            };
            for k in 1..n {
                times.push(t.start + (t.end - t.start) * k as f64 / n as f64);
            }
            if let Some(s) = a.stagger {
                for k in 1..a.targets.len() {
                    times.push((t.start + k as f64 * s).min(t.end));
                }
            }
        }
    }
    if b.slots.values().flatten().any(|id| {
        scene
            .world
            .get(id)
            .is_some_and(|e| matches!(e.value, Value::Procedural { .. }))
    }) {
        for i in 1..64 {
            times.push(w.start + (w.end - w.start) * i as f64 / 64.);
        }
    }
    times.sort_by(f64::total_cmp);
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    times
}
fn transient_fade_start(window: &BeatTime) -> f64 {
    window.end - ((window.end - window.start) * 0.15).min(0.12)
}
fn hidden(d: &Draw) -> Draw {
    let mut a = d.clone();
    a.opacity = 0.;
    a
}
fn push(tracks: &mut BTreeMap<VisualInstanceId, Vec<Key>>, time: f64, d: Draw) {
    let keys = tracks.entry(d.id.clone()).or_default();
    if keys.last().is_some_and(|k| k.time == time) {
        keys.pop();
    }
    keys.push(Key { time, draw: d });
}
fn snapshot(
    tracks: &mut BTreeMap<VisualInstanceId, Vec<Key>>,
    last: &Frame,
    current: &Frame,
    t0: f64,
    t1: f64,
) {
    for (id, d) in current {
        if !last.contains_key(id) && t0 < t1 {
            let start = if d.semantic.starts_with("callout_") {
                t1.next_down().max(t0)
            } else {
                t0
            };
            push(tracks, start, hidden(d));
        }
        push(tracks, t1, d.clone());
    }
    for (id, d) in last {
        if !current.contains_key(id) {
            if d.semantic.starts_with("callout_") && t0 < t1 {
                push(tracks, t1.next_down().max(t0), d.clone());
            }
            push(tracks, t1, hidden(d));
        }
    }
}
fn transition(
    tracks: &mut BTreeMap<VisualInstanceId, Vec<Key>>,
    last: &Frame,
    next: &Frame,
    t: f64,
    end: f64,
    kind: Option<&str>,
    scene: &SemanticScene,
) {
    if kind == Some("instant") {
        for (id, d) in last {
            if !next.contains_key(id) {
                push(tracks, t, hidden(d));
            }
        }
        for d in next.values() {
            push(tracks, t, d.clone());
        }
        return;
    }
    let span = end - t;
    // When a retained formula changes rows, its interpolated glyphs can cross
    // incoming/outgoing rows. Stage that column as two stationary fades. Keep
    // ordinary glyph tracking for stable rows and leave geometry motion intact.
    let column = |d: &Draw| {
        d.id.instance_path
            .split_once("/eq:")
            .map(|(p, _)| p.to_owned())
    };
    let reflow: BTreeSet<_> = last
        .iter()
        .filter_map(|(id, old)| {
            let new = next.get(id)?;
            let (Shape::Asset { origin: a, .. }, Shape::Asset { origin: b, .. }) =
                (&old.shape, &new.shape)
            else {
                return None;
            };
            ((a[1] - b[1]).abs() > 1.).then(|| column(old)).flatten()
        })
        .collect();
    let fades = |d: &Draw| !reflow.is_empty() && column(d).is_some_and(|c| reflow.contains(&c));
    for (id, d) in last {
        if fades(d) {
            push(tracks, t, d.clone());
            push(tracks, t + span * 0.48, hidden(d));
            continue;
        }
        if !next.contains_key(id) {
            push(tracks, t, d.clone());
            let related = next.values().find(|n| {
                n.id.math_id == id.math_id
                    && n.semantic == d.semantic
                    && !matches!(d.shape, Shape::Asset { .. })
            });
            let mut exit = hidden(d);
            if let Some(n) = related {
                exit.camera_origin = n.camera_origin;
                exit.screen_offset = n.screen_offset;
            }
            push(
                tracks,
                if matches!(kind, Some("crossfade" | "wipe")) || related.is_some() {
                    end
                } else {
                    t + span * 0.42
                },
                exit,
            );
        }
    }
    for (id, d) in next {
        if fades(d) {
            push(tracks, t + span * 0.52, hidden(d));
            push(tracks, end, d.clone());
            continue;
        }
        if let Some(old) = last.get(id) {
            push(tracks, t, old.clone());
            if let Some(path) = kind
                .and_then(|s| s.strip_prefix("morph_along("))
                .and_then(|s| s.strip_suffix(')'))
                .and_then(|name| scene.world.get(name.trim().trim_start_matches('@')))
            {
                if let Value::Polyline(ps) = &path.value {
                    if let (Some(first), Some(last)) = (ps.first(), ps.last()) {
                        let n = ps.len().saturating_sub(1);
                        for (i, p) in ps.iter().enumerate().skip(1).take(n.saturating_sub(1)) {
                            let u = i as f64 / n as f64;
                            let mut via = d.clone();
                            for k in 0..2 {
                                via.screen_offset[k] +=
                                    30. * (p[k] - first[k] - (last[k] - first[k]) * u);
                            }
                            push(tracks, t + span * u, via);
                        }
                    }
                }
            }
        } else {
            let related = last.values().find(|n| {
                n.id.math_id == id.math_id
                    && n.semantic == d.semantic
                    && !matches!(d.shape, Shape::Asset { .. })
            });
            let mut enter = hidden(d);
            if let Some(n) = related {
                enter.camera_origin = n.camera_origin;
                enter.screen_offset = n.screen_offset;
            }
            let start = match kind {
                _ if d.semantic == "backdrop" => t,
                Some("crossfade") => t,
                Some("wipe") => {
                    let x = match d.shape {
                        Shape::Asset { origin, .. } | Shape::Circle { center: origin, .. } => {
                            origin[0]
                        }
                        _ => 0.,
                    };
                    t + span
                        * 0.45
                        * (x / (scene.aspect[0] as f64 / scene.aspect[1] as f64 * 1000.))
                            .clamp(0., 1.)
                }
                _ if related.is_some() => t,
                _ => t + span * 0.5,
            };
            push(tracks, start, enter);
        }
        push(tracks, end, d.clone());
    }
}
fn compact(keys: Vec<Key>) -> Vec<Key> {
    let mut out = Vec::with_capacity(keys.len());
    for k in keys {
        if out.len() > 1 {
            let n = out.len();
            let a: &Key = &out[n - 2];
            let b: &Key = &out[n - 1];
            if a.draw == b.draw && b.draw == k.draw {
                out.pop();
            }
        }
        out.push(k);
    }
    out
}

pub fn solve(
    scene: &SemanticScene,
    anchors: &BTreeMap<String, AudioAnchor>,
) -> Result<ResolvedScene> {
    solve_inner(scene, anchors, None)
}
pub fn solve_incremental(
    scene: &SemanticScene,
    anchors: &BTreeMap<String, AudioAnchor>,
    cache: &mut EditCache,
) -> Result<ResolvedScene> {
    solve_inner(scene, anchors, Some(cache))
}
fn solve_inner(
    scene: &SemanticScene,
    anchors: &BTreeMap<String, AudioAnchor>,
    cache: Option<&mut EditCache>,
) -> Result<ResolvedScene> {
    if scene.aspect.contains(&0) || scene.beats.is_empty() {
        return Err(Diagnostic::error(
            "E_SCENE",
            "Pass2_Timeline",
            "A scene requires a positive aspect ratio and at least one beat.",
        ));
    }
    let viewport = [
        1000. * scene.aspect[0] as f64 / scene.aspect[1] as f64,
        1000.,
    ];
    let (beats, cues) = timing::timeline(scene, anchors)?;
    let parameters = parameters::lower(scene, &cues)?;
    let mut edit = cache
        .map(|c| incremental::Edit::new(c, scene, &parameters))
        .transpose()?;
    let sampler = primitives::Sampler::new(scene)?;
    let mut measures = Vec::new();
    let mut designs = Vec::new();
    let mut poses = Vec::new();
    let mut assets = Assets::new(scene);
    let field_plots = fields::lower(scene)?;
    let contour_programs = fields::views(scene, &field_plots)?;
    let mut callouts = Vec::new();
    let mut diagnostics: Vec<_> = scene
        .world
        .iter()
        .filter_map(|(id, entry)| {
            let Value::Assumption { statement } = &entry.value else {
                return None;
            };
            let mut d = Diagnostic::error("I_MATH_ASSUMPTION", "Pass1_Math", statement);
            d.severity = "Information".into();
            d.metrics.insert("id".into(), serde_json::json!(id));
            Some(d)
        })
        .collect();
    let mut ids = BTreeSet::new();
    for (b, w) in scene.beats.iter().zip(&beats) {
        if !ids.insert(&b.id) {
            return Err(Diagnostic::error(
                "E_DUPLICATE",
                "Pass2_Timeline",
                format!("Duplicate beat '{}'.", b.id),
            ));
        }
        let panels = panels::split_discrete(scene, panels::layout(b, viewport)?);
        let times = windows(&cues, b);
        measures.extend(layout::ratios(scene, b, &panels, &times)?);
        callouts.push(layout::callouts::bind(scene, b, &panels, &times, w.end)?);
        let samples = sample_times(scene, b, w, &times);
        let cached = edit
            .as_mut()
            .map(|e| e.domain(scene, b, w, &times))
            .transpose()?
            .flatten();
        let domain = if let Some(d) = cached {
            d
        } else {
            world::domain(
                scene,
                b,
                &panels,
                &times,
                &samples,
                &sampler,
                &parameters,
                &mut assets,
                None,
            )?
        };
        designs.push((panels, times, domain));
    }
    let mut phrase_start = 0;
    for (i, beat) in beats.iter().enumerate() {
        if !beat.phrasing.eq_ignore_ascii_case("settle") && i + 1 < beats.len() {
            continue;
        }
        let phrase = &designs[phrase_start..=i];
        let has_foreground = phrase
            .iter()
            .any(|(_, _, domain)| !domain.foreground.is_empty());
        let views: Vec<Vec<_>> = phrase
            .iter()
            .map(|(_, _, domain)| {
                if has_foreground {
                    &domain.foreground
                } else {
                    &domain.fallback
                }
            })
            .map(|views| views.iter().collect())
            .collect();
        let prior = poses.last().copied();
        let error = || layout::diagnostic(&scene.beats[i], 4, "camera envelope");
        let mut fitted = camera::fit_phrase(&views, prior, camera::SCALE_CAP).ok_or_else(error)?;
        let mut cap = camera::SCALE_CAP;
        let mut feedback = None;
        for (offset, ((panels, times, domain), &pose)) in phrase.iter().zip(&fitted).enumerate() {
            let j = phrase_start + offset;
            let w = &beats[j];
            let builder = Layout {
                measures: &measures,
                scene,
                beat: &scene.beats[j],
                callouts: &callouts[j],
                contours: &contour_programs,
                times,
                window: w,
                panels,
                domain,
                plots: &field_plots,
                sampler: &sampler,
                parameters: &parameters,
            };
            if let Err(d) = builder.frame(
                w.end,
                pose,
                &mut assets,
                &mut Previous::new(),
                &mut Vec::new(),
            ) {
                if d.code != "E_PEDAGOGICAL_OVERLOAD" {
                    return Err(d);
                }
                cap = cap.min(libm::exp(pose[2]) * 0.82);
                feedback = Some(d);
            }
        }
        // Readable labels can request one smaller camera cap for the entire phrase.
        if let Some(d) = feedback {
            fitted = camera::fit_phrase(&views, prior, cap).ok_or(d)?;
        }
        poses.extend(fitted);
        phrase_start = i + 1;
    }
    let mut camera_track = camera::stable_track(&beats, &poses);
    let mut last_camera_end = 0.;
    for (i, (panels, times, domain)) in designs.iter().enumerate() {
        let beat = &scene.beats[i];
        let mut directives: Vec<_> = beat
            .cues
            .iter()
            .zip(times)
            .flat_map(|(cue, window)| {
                cue.actions
                    .iter()
                    .filter(|a| a.kind.starts_with("camera_"))
                    .map(move |a| (a, window))
            })
            .collect();
        directives.sort_by(|a, b| a.1.start.total_cmp(&b.1.start));
        for (action, window) in directives {
            if window.start < last_camera_end {
                return Err(Diagnostic::error(
                    "E_CAMERA_CONFLICT",
                    "Pass3_Camera",
                    "camera directives overlap; connect their cues with seq/after",
                ));
            }
            last_camera_end = window.end;
            let first = beats[i].start;
            let starts_at_cut = i > 0
                && window.start == first
                && camera_track.iter().any(|key| key.time == first.next_up());
            let start = if starts_at_cut {
                first.next_up().min(window.end)
            } else {
                window.start
            };
            let at = noema_ir::camera_at(&camera_track, start);
            let missing_target = || {
                let mut d = Diagnostic::error(
                    "E_CAMERA_TARGET",
                    "Pass3_Camera",
                    "Camera targets must include chart positions.",
                );
                d.beat_id = Some(beat.id.clone());
                d
            };
            let target = match action.kind.as_str() {
                "camera_lock" => at,
                "camera_zoom_to" => {
                    let samples: Vec<_> = (0..=12)
                        .map(|n| start + (window.end - start) * f64::from(n) / 12.)
                        .collect();
                    let target = world::domain(
                        scene,
                        beat,
                        panels,
                        times,
                        &samples,
                        &sampler,
                        &parameters,
                        &mut assets,
                        Some(&action.targets),
                    )?;
                    if target.foreground.is_empty() {
                        return Err(missing_target());
                    }
                    let views: Vec<_> = target.foreground.iter().collect();
                    let [low, high] = geometry::scale_range(&views, camera::SCALE_CAP)
                        .ok_or_else(missing_target)?;
                    let limit = (window.end - start) * 0.2;
                    let log_scale = libm::log(high).min(at[2] + limit);
                    let scale = libm::exp(log_scale);
                    if scale < low {
                        return Err(missing_target());
                    }
                    let [x, y] = geometry::center_in(geometry::center_range(&views, scale), None);
                    [x, y, log_scale]
                }
                "camera_frame" => {
                    let mut low = [f64::INFINITY; 2];
                    let mut high = [f64::NEG_INFINITY; 2];
                    for id in &action.targets {
                        let value = &scene.world.get(id).ok_or_else(missing_target)?.value;
                        let points = if let Value::Geometry(recipe) = value {
                            sampler
                                .sample(recipe, &parameters, window.end)?
                                .into_iter()
                                .flat_map(|stroke| stroke.points)
                                .collect()
                        } else {
                            world::points(value)
                        };
                        // A target can appear at different transformed positions in
                        // multiple panels. Account for every instance in the frame.
                        let transforms: Vec<_> = panels
                            .iter()
                            .filter(|panel| panel.items.contains(id))
                            .map(|panel| {
                                world::panel_transform(scene, beat, times, window.end, id, panel)
                            })
                            .collect::<Result<_>>()?;
                        for matrix in transforms.into_iter().chain(
                            (!panels.iter().any(|panel| panel.items.contains(id)))
                                .then_some(world::Matrix::I),
                        ) {
                            for &point in &points {
                                let p = matrix.apply(point);
                                for axis in 0..2 {
                                    low[axis] = low[axis].min(p[axis]);
                                    high[axis] = high[axis].max(p[axis]);
                                }
                            }
                        }
                    }
                    if !low[0].is_finite() {
                        return Err(missing_target());
                    }
                    let views: Vec<_> = if domain.foreground.is_empty() {
                        domain.fallback.iter().collect()
                    } else {
                        domain.foreground.iter().collect()
                    };
                    let range = geometry::center_range(&views, libm::exp(at[2]));
                    let preferred = std::array::from_fn(|axis| (low[axis] + high[axis]) * 0.5);
                    let [x, y] = geometry::center_in(range, Some(preferred));
                    [x, y, at[2]]
                }
                _ => continue,
            };
            camera_track.retain(|key| key.time < start || key.time > window.end);
            camera_track.push(camera::still(start, at));
            if window.end > start {
                camera_track.push(camera::still(window.end, target));
            }
            if window.end == beats[i].end && i + 1 < poses.len() && target != poses[i + 1] {
                let reset = window.end.next_up();
                if !camera_track.iter().any(|key| key.time == reset) {
                    camera_track.push(camera::still(reset, poses[i + 1]));
                }
            }
            camera_track.sort_by(|a, b| a.time.total_cmp(&b.time));
        }
    }
    let mut tracks = BTreeMap::new();
    let mut motion = MotionPlan {
        contours: contour_programs,
        callouts: callouts
            .iter()
            .flatten()
            .map(|s| (s.base.clone(), s.binding.clone()))
            .collect(),
        pointers: discrete::bindings(scene, &parameters)?,
        ..Default::default()
    };
    let mut last = Frame::new();
    let mut last_t = 0.;
    let mut previous = Previous::new();
    let mut barriers = Vec::new();
    let mut phrase_start = 0;
    for (i, ((b, w), (panels, times, domain))) in
        scene.beats.iter().zip(&beats).zip(&designs).enumerate()
    {
        let blend = if i == 0 || b.transition.as_deref() == Some("instant") {
            0.
        } else {
            ((w.end - w.start) * 0.18).min(0.38)
        };
        let old_pose = noema_ir::camera_at(&camera_track, w.start);
        let right = w.start.next_up().min(w.end);
        let new_pose = noema_ir::camera_at(&camera_track, right);
        let cut = i > 0 && old_pose != new_pose && camera_track.iter().any(|key| key.time == right);
        let transition_start = if cut { right } else { w.start };
        let first_sample = (w.start + blend).max(transition_start);
        sampler.register_motion(
            scene,
            b,
            panels,
            times,
            w,
            [transition_start, first_sample],
            &parameters,
            &mut motion,
        )?;
        let builder = Layout {
            measures: &measures,
            scene,
            beat: b,
            callouts: &callouts[i],
            contours: &motion.contours,
            times,
            window: w,
            panels,
            domain,
            plots: &field_plots,
            sampler: &sampler,
            parameters: &parameters,
        };
        let mut samples = sample_times(scene, b, w, times);
        samples.retain(|&t| t > first_sample + 1e-9);
        samples.insert(0, first_sample);
        let backdrop = lifecycle::backdrop(
            scene,
            b,
            panels,
            &last,
            noema_ir::camera_at(&camera_track, last_t),
            &motion,
            &parameters,
            last_t,
        );
        let frames = edit
            .as_mut()
            .map(|e| {
                e.samples(
                    &builder,
                    &samples,
                    &camera_track,
                    &mut assets,
                    &mut previous,
                    &mut diagnostics,
                )
            })
            .transpose()?;
        for (index, t) in samples.into_iter().enumerate() {
            let pose = noema_ir::camera_at(&camera_track, t);
            let mut current = if let Some(frames) = &frames {
                frames[index].clone()
            } else {
                builder.frame(t, pose, &mut assets, &mut previous, &mut diagnostics)?
            };
            style(scene, b, times, t, &mut current);
            let fade = transient_fade_start(w);
            if t > fade {
                let opacity = noema_ir::smooth(((w.end - t) / (w.end - fade)).clamp(0., 1.));
                for draw in current
                    .values_mut()
                    .filter(|d| lifecycle::transient(d) && !d.semantic.starts_with("callout_"))
                {
                    draw.opacity *= opacity;
                }
            }
            current.extend(backdrop.iter().map(|(id, draw)| (id.clone(), draw.clone())));
            if i > 0 && index == 0 {
                if let Some(warning) = lifecycle::mass_exit(&scene.beats[i - 1], b, &last, &current)
                {
                    diagnostics.push(warning);
                }
                let rebased;
                let outgoing = if cut {
                    rebased = last
                        .iter()
                        .map(|(id, draw)| (id.clone(), camera::rebase(draw, old_pose, new_pose)))
                        .collect();
                    &rebased
                } else {
                    &last
                };
                transition(
                    &mut tracks,
                    outgoing,
                    &current,
                    transition_start,
                    t,
                    b.transition.as_deref(),
                    scene,
                );
            } else {
                snapshot(&mut tracks, &last, &current, last_t, t);
            }
            last = current;
            last_t = t;
        }
        if b.phrasing.eq_ignore_ascii_case("settle") {
            let payload = serde_json::to_vec(&(
                &scene.beats[phrase_start..=i],
                &poses[phrase_start..=i],
                &cues
                    .iter()
                    .filter(|c| c.start >= beats[phrase_start].start && c.end <= w.end)
                    .map(|c| (&c.id, c.end - c.start, c.start - beats[phrase_start].start))
                    .collect::<Vec<_>>(),
            ))
            .map_err(|e| Diagnostic::error("E_IR", "Pass3_Camera", e.to_string()))?;
            barriers.push(Barrier {
                beat_id: b.id.clone(),
                time: w.end,
                cache_key: blake3::hash(&payload).to_hex().to_string(),
            });
            phrase_start = i + 1;
            previous.clear();
        }
    }
    let tracks: Vec<_> = tracks
        .into_values()
        .map(|keys| {
            let first = &keys[0].draw;
            if matches!(
                first.semantic.as_str(),
                "curve"
                    | "field"
                    | "contour_basis"
                    | "region_fill"
                    | "point"
                    | "grid"
                    | "axis"
                    | "axis_tick_label"
                    | "vector"
                    | "arrowhead"
                    | "trace"
                    | "callout_leader"
                    | "callout_text"
                    | "mesh"
            ) && keys.windows(2).any(|p| p[0].draw != p[1].draw)
            {
                motion.linear.insert(first.id.instance_path.clone());
            }
            Track {
                keys: compact(keys),
            }
        })
        .collect();
    let mut seen = BTreeSet::new();
    diagnostics.retain(|d| seen.insert(format!("{:?}{:?}", d.beat_id, d.metrics)));
    let captions = captions::compile(scene, &beats, &cues, viewport, &mut assets)?;
    let mut entities: BTreeMap<_, _> = scene
        .world
        .iter()
        .map(|(id, entity)| {
            let kind = match &entity.value {
                Value::Parameter(_) => MeasurementKind::Parameter,
                Value::Readout(_) => MeasurementKind::Readout,
                Value::Vector(_) => MeasurementKind::Vector,
                Value::Geometry(GeometryRecipe::Secant { .. } | GeometryRecipe::Tangent { .. }) => {
                    MeasurementKind::Chord
                }
                Value::Discrete(DiscreteRecipe::Pointer { .. }) => MeasurementKind::Pointer,
                Value::Geometry(GeometryRecipe::Axes { .. }) => MeasurementKind::Axes,
                Value::Geometry(
                    GeometryRecipe::Plot { .. }
                    | GeometryRecipe::Parametric { .. }
                    | GeometryRecipe::Area { .. }
                    | GeometryRecipe::Stroke { .. }
                    | GeometryRecipe::PolygonSet { .. },
                )
                | Value::Polyline(_)
                | Value::CurveBundle(_) => MeasurementKind::Curve,
                _ => MeasurementKind::Entity,
            };
            (
                id.clone(),
                FrameEntity {
                    kind,
                    views: BTreeSet::new(),
                },
            )
        })
        .collect();
    for (panels, _, _) in &designs {
        for panel in panels {
            for id in &panel.items {
                let id = id.strip_prefix("!index_of:").unwrap_or(id);
                if let Some(entity) = entities.get_mut(id) {
                    entity.views.insert(panel.name.clone());
                }
            }
        }
    }
    for m in measures.iter().filter(|m| !m.verified) {
        let mut d = Diagnostic::error(
            "W_RATIO_UNVERIFIED",
            "Pass1_Math",
            format!("No matrix transformation binds @{} in {}.", m.vector, m.cue),
        );
        d.beat_id = Some(m.beat.clone());
        d.severity = "Warning".into();
        diagnostics.push(d);
    }
    let frame_semantics = Some(FrameSemantics {
        measures,
        readouts: scene
            .world
            .iter()
            .filter_map(|(id, e)| {
                if let Value::Readout(p) = &e.value {
                    Some((id.clone(), p.clone()))
                } else {
                    None
                }
            })
            .collect(),
        entities,
        ticks: std::mem::take(&mut assets.tick_bindings),
    });
    if let Some(e) = &edit {
        e.restore(&mut assets);
    }
    let mut scene_out = ResolvedScene {
        frame_semantics,
        ir_schema_version: 1,
        dsl_version: scene.dsl_version.clone(),
        name: scene.name.clone(),
        seed: scene.seed,
        content_hash: String::new(),
        font_manifest_sha256: noema_math_layout::font_manifest_sha256(),
        viewport,
        background: palette(scene, "background"),
        duration: beats.last().unwrap().end,
        beats,
        cues,
        phrase_barriers: barriers,
        camera_track,
        assets: assets.finish(&tracks, &captions),
        captions,
        tracks,
        diagnostics,
        parameters,
        motion,
    };
    let hints = subject::hints(scene, &scene_out);
    scene_out.diagnostics.extend(hints);
    noema_ir::seal(&mut scene_out)?;
    if let Some(e) = edit {
        e.commit(&scene_out);
    }
    Ok(scene_out)
}
