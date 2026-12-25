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

use noema_cli::layout_cache::{beat_key, dependencies, feed};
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
    let version = project::engine_id();
    let ir = compiled(&src, cache_dir.as_deref(), version)?;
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
        dependencies(&ir, version, fps)?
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
