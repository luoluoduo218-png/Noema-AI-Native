//! Focused edit-time checks. Cache entries cover all inputs to evaluation and ink checks.
use super::*;
use noema_checker::Report;
use std::collections::BTreeSet;

#[derive(clap::Args)]
pub struct Options {
    #[command(flatten)]
    src: Input,
    /// Restrict visual checking to this beat. Repeat for a set of shots.
    #[arg(long)]
    beat: Vec<String>,
    /// Report the sampled extrema of a declared scalar parameter.
    #[arg(long, value_delimiter = ',')]
    measure: Vec<String>,
    #[arg(long, default_value_t=EXPORT_FPS)]
    fps: u32,
    /// Reuse compiled inputs and previously checked beat results.
    #[arg(long)]
    cache_dir: Option<PathBuf>,
    #[arg(long, conflicts_with = "cache_dir")]
    no_cache: bool,
    #[arg(long)]
    details: Option<PathBuf>,
    #[arg(long)]
    contact_sheet: Option<PathBuf>,
}

fn feed(hash: &mut blake3::Hasher, value: &impl Serialize) -> Result<()> {
    // Buffer serialization: feeding each punctuation byte separately into
    // BLAKE3 dominates the cost of reviewing a dense sampled curve.
    let mut bytes = io::BufWriter::with_capacity(16384, &mut *hash);
    serde_json::to_writer(&mut bytes, value).map_err(|e| fail(e.to_string()))?;
    bytes.flush().map_err(|e| fail(e.to_string()))?;
    drop(bytes);
    hash.update(b"\n");
    Ok(())
}

fn fingerprint(cache: &Path) -> Result<String> {
    let exe = std::env::current_exe().map_err(|e| fail(e.to_string()))?;
    let file = fs::File::open(exe).map_err(|e| fail(e.to_string()))?;
    // Replacing or modifying the executable changes this identity. Reuse its
    // full digest across reviews without rereading the embedded fonts and WASM.
    #[cfg(unix)]
    let saved = {
        use std::os::unix::fs::MetadataExt;
        let m = file.metadata().map_err(|e| fail(e.to_string()))?;
        let stamp = (m.dev(), m.ino(), m.size(), m.ctime(), m.ctime_nsec());
        let path = cache.join("engine.json");
        if let Ok(data) = fs::read(&path) {
            if let Ok((old, hash)) =
                serde_json::from_slice::<((u64, u64, u64, i64, i64), String)>(&data)
            {
                if stamp == old && blake3::Hash::from_hex(&hash).is_ok() {
                    return Ok(hash);
                }
            }
        }
        (path, stamp)
    };
    #[cfg(not(unix))]
    let _ = cache;
    let mut digest = blake3::Hasher::new();
    digest
        .update_reader(file)
        .map_err(|e| fail(e.to_string()))?;
    let hash = digest.finalize().to_hex().to_string();
    #[cfg(unix)]
    output(&(saved.1, &hash), Some(&saved.0))?;
    Ok(hash)
}

fn default_cache() -> Option<PathBuf> {
    if let Some(root) =
        std::env::var_os("XDG_CACHE_HOME").or_else(|| std::env::var_os("LOCALAPPDATA"))
    {
        return Some(PathBuf::from(root).join("noema/review"));
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(home.join(if cfg!(target_os = "macos") {
        "Library/Caches/Noema/review"
    } else {
        ".cache/noema/review"
    }))
}

#[derive(Deserialize, Serialize)]
struct Entry<T> {
    fingerprint: String,
    data: T,
}

fn compiled(input: &Input, dir: Option<&Path>, version: &str) -> Result<ResolvedScene> {
    let Some(dir) = dir else { return load(input) };
    let source = read(&input.input)?;
    if source.trim_start().starts_with('{') {
        return load(input);
    }
    let anchors = anchors(input)?;
    let mut hash = blake3::Hasher::new();
    feed(
        &mut hash,
        &(
            version,
            &source,
            &anchors,
            noema_math_layout::font_manifest_sha256(),
        ),
    )?;
    let fingerprint = hash.finalize().to_hex().to_string();
    let path = dir.join("scene.json");
    if let Ok(bytes) = fs::read(&path) {
        if let Ok(mut entry) = serde_json::from_slice::<Entry<ResolvedScene>>(&bytes) {
            if entry.fingerprint == fingerprint && verify(&mut entry.data).is_ok() {
                return Ok(entry.data);
            }
        }
    }
    let ir = solve(&noema_dsl::parse(&source)?, &anchors)?;
    save(
        &path,
        &serde_json::to_vec(&Entry {
            fingerprint,
            data: &ir,
        })
        .map_err(|e| fail(e.to_string()))?,
    )?;
    Ok(ir)
}

fn add_keys<T>(items: &[T], start: f64, end: f64, time: impl Fn(&T) -> f64) -> &[T] {
    let lo = items
        .partition_point(|k| time(k) <= start)
        .saturating_sub(1);
    let hi = (items.partition_point(|k| time(k) <= end) + 1).min(items.len());
    &items[lo..hi]
}

fn dependencies<'a>(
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
                ir.frame_semantics.as_ref().map(|s| &s.readouts),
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

fn beat_key(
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

fn probes(ir: &ResolvedScene, b: &BeatTime, clock: FrameClock) -> Vec<f64> {
    let dt = 1. / f64::from(clock.fps);
    let mut times = vec![b.start, b.end, (b.start + b.end) / 2.];
    let mut boundary = |t: f64| {
        // Adjacent actual output frames, including at non-frame-aligned cues.
        let next = clock.first_at_or_after(t) as f64 * dt;
        times.extend([next - dt, t, next]);
    };
    for c in ir.cues.iter().filter(|c| c.beat_id == b.id) {
        boundary(c.start);
        boundary(c.end)
    }
    times.extend(
        ir.camera_track
            .iter()
            .map(|k| k.time)
            .filter(|&t| t >= b.start && t <= b.end),
    );
    for k in ir
        .tracks
        .iter()
        .flat_map(|tr| &tr.keys)
        .filter(|k| k.time >= b.start && k.time <= b.end)
    {
        times.push(k.time)
    }
    // Retain the reference cadence as well as all interpolated intervals' endpoints.
    times.extend(
        ((b.start * 12.).ceil() as u64..(b.end * 12.).ceil() as u64).map(|k| k as f64 / 12.),
    );
    for t in &mut times {
        *t = t.clamp(0., ir.duration);
    }
    times.sort_by(f64::total_cmp);
    times.dedup();
    times
}

pub fn run(opts: Options) -> Result<bool> {
    let Options {
        src,
        beat,
        measure,
        fps,
        cache_dir,
        no_cache,
        details,
        contact_sheet,
    } = opts;
    let origin = fs::canonicalize(&src.input).map_err(|e| fail(e.to_string()))?;
    let cache_dir = if no_cache {
        None
    } else {
        cache_dir.or_else(default_cache).map(|d| {
            d.join(
                blake3::hash(origin.as_os_str().as_encoded_bytes())
                    .to_hex()
                    .as_str(),
            )
        })
    };
    if let Some(dir) = &cache_dir {
        fs::create_dir_all(dir).map_err(|e| fail(e.to_string()))?
    }
    let version = if let Some(dir) = cache_dir.as_deref() {
        fingerprint(dir)?
    } else {
        String::new()
    };
    let ir = compiled(&src, cache_dir.as_deref(), &version)?;
    let clock = FrameClock::new(ir.duration, fps).map_err(fail)?;
    if ir.duration * 12. > 1_000_000. {
        return Err(fail("review timeline exceeds sample budget"));
    }
    for name in &beat {
        if !ir.beats.iter().any(|b| &b.id == name) {
            return Err(fail(format!("unknown beat '{name}'")));
        }
    }
    for id in &measure {
        if !ir.parameters.contains_key(id) {
            return Err(fail(format!("unknown scalar parameter '{id}'")));
        }
    }
    let (global, asset_hashes) = if cache_dir.is_some() {
        dependencies(&ir, &version, fps)?
    } else {
        Default::default()
    };
    let mut reports = Vec::new();
    let mut reused = 0;
    let mut sampled = 0;
    let mut extrema = Vec::new();
    let mut sheet_points = Vec::new();
    for b in ir
        .beats
        .iter()
        .filter(|b| beat.is_empty() || beat.contains(&b.id))
    {
        let times = probes(&ir, b, clock);
        let file = cache_dir.as_ref().map(|dir| {
            dir.join(format!(
                "beat-{}-{fps}.json",
                blake3::hash(b.id.as_bytes()).to_hex()
            ))
        });
        let key = if file.is_some() {
            beat_key(&ir, b, &times, &global, &asset_hashes)?
        } else {
            String::new()
        };
        let cached = file
            .as_ref()
            .and_then(|f| fs::read(f).ok())
            .and_then(|v| serde_json::from_slice::<Entry<Report>>(&v).ok())
            .filter(|e| e.fingerprint == key)
            .map(|e| e.data);
        let mut report = if let Some(r) = cached {
            reused += 1;
            r
        } else {
            sampled += times.len();
            let mut r = noema_checker::check_times(&ir, 12., &times)?;
            r.diagnostics.clear(); // Scene diagnostics are attached from the live IR below.
            if let Some(f) = file {
                output(
                    &Entry {
                        fingerprint: key,
                        data: &r,
                    },
                    Some(&f),
                )?
            }
            r
        };
        report.scene = ir.name.clone();
        for id in &measure {
            let tr = &ir.parameters[id];
            let first = clock.first_at_or_after(b.start);
            let end = clock.first_at_or_after(b.end);
            if first >= end {
                continue;
            }
            // Each supported parameter segment is monotonic. Test the two neighboring
            // output frames at each segment boundary, avoiding an all-frame scan.
            let mut candidates = vec![first, end - 1];
            for s in &tr.spans {
                for t in [s.start, s.end] {
                    let n = (t * f64::from(fps)).floor() as usize;
                    candidates.extend([n, n.saturating_add(1)].map(|x| x.clamp(first, end - 1)));
                }
            }
            candidates.sort_unstable();
            candidates.dedup();
            let values: Vec<_> = candidates
                .iter()
                .map(|&n| {
                    let t = clock.time(n).unwrap();
                    (n, t, tr.at(t))
                })
                .collect();
            let min = values.iter().min_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
            let max = values.iter().max_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
            extrema.push(json!({"beat":b.id,"entity":id,"min":{"frame":min.0,"time":min.1,"value":min.2},"max":{"frame":max.0,"time":max.1,"value":max.2}}));
            sheet_points.extend([(min.1, None), (max.1, None)]);
        }
        let start = clock.first_at_or_after(b.start);
        let end = clock.first_at_or_after(b.end);
        if start < end {
            sheet_points.extend([start, end - 1].map(|n| (clock.time(n).unwrap(), None)));
        }
        reports.push(report);
    }
    let mut seen = BTreeSet::new();
    let findings: Vec<_> = reports
        .iter()
        .flat_map(|r| &r.hard_errors)
        .filter(|f| seen.insert((&f.beat, &f.code, &f.entities)))
        .collect();
    let diagnostics: Vec<_> = ir
        .diagnostics
        .iter()
        .filter(|d| {
            d.severity != "Information"
                && (beat.is_empty() || d.beat_id.as_ref().is_none_or(|id| beat.contains(id)))
        })
        .collect();
    let mut evidence = Vec::new();
    if let Some(path) = contact_sheet {
        let mut points: Vec<_> = findings.iter().map(|f| (f.time, Some(f.region))).collect();
        for d in &diagnostics {
            if let Some(t) = d.metrics.get("sample_time").and_then(|n| n.as_f64()) {
                points.push((t, None))
            }
        }
        // A layout can change sides between keys. Inspect the first output frame
        // on both sides of a new leader's appearance, including its local crop.
        for track in &ir.tracks {
            let Some(first) = track
                .keys
                .iter()
                .find(|k| k.draw.semantic == "callout_leader" && k.draw.opacity > 0.)
            else {
                continue;
            };
            if !beat.is_empty()
                && !ir
                    .beats
                    .iter()
                    .any(|b| beat.contains(&b.id) && first.time >= b.start && first.time <= b.end)
            {
                continue;
            }
            let region = draw_bounds(&ir, &first.draw);
            let n = clock.first_at_or_after(first.time);
            for f in [n.saturating_sub(1), n] {
                if let Some(t) = clock.time(f) {
                    points.push((t, Some(region)));
                }
            }
        }
        points.extend(sheet_points);
        for (i, (t, region)) in contact::evidence(&ir, &points, &path)?
            .into_iter()
            .enumerate()
        {
            evidence.push(json!({"row":i+1, "time":t, "frame":clock.frame_at(t), "region":region}));
        }
    }
    if let Some(path) = details {
        output(
            &json!({"scene_hash":ir.content_hash,"reports":reports,"diagnostics":ir.diagnostics,"measurements":extrema}),
            Some(&path),
        )?;
    }
    let ok = findings.is_empty() && diagnostics.iter().all(|d| d.severity != "Error");
    output(
        &json!({"ok":ok,"checked_beats":reports.len()-reused,"cached_beats":reused,"evaluated_times":sampled,"findings":findings,"diagnostics":diagnostics,"measurements":extrema,"evidence":evidence}),
        None,
    )?;
    Ok(ok)
}

// Same reference clock as check(), partitioned at the right-open beat boundaries.
// Bind cache entries to actual resolved track neighborhoods, not just source text:
// a previous beat can change the next transition even when its DSL is untouched.
#[derive(Default)]
pub struct LayoutCache {
    parts: BTreeMap<String, Report>,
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
                let mut report = noema_checker::check_times(ir, 12., slice)?;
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
