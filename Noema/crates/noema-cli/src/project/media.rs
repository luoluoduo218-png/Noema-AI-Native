use super::*;
#[cfg(test)]
mod selected_tests;
mod timing;
use std::io::{BufWriter, Write};
use std::process::{Command, Stdio};
use tiny_skia::{Pixmap, PixmapRef};
fn ffmpeg(dir: &Path) -> Command {
    let mut c = Command::new(std::env::var_os("FFMPEG").unwrap_or_else(|| "ffmpeg".into()));
    c.current_dir(dir)
        .args(["-v", "error", "-nostdin", "-xerror"])
        .stdin(Stdio::null());
    c
}
pub(super) const W: u32 = 400;
pub(super) const H: u32 = 225;
const SIZE: usize = (W * H * 4) as usize;
pub(super) fn thumbnail(
    program: &Program,
    clock: FrameClock,
    frame: usize,
    duration: f64,
) -> Result<Vec<u8>> {
    if let Program::Custom(shot) = program {
        return shot.thumbnail(clock, frame);
    }
    let mut raw = vec![0; SIZE];
    let t = clock.time(frame).unwrap();
    if let Program::Native(n) = program {
        n.proof(t / duration, W, H, &mut raw).map_err(err)?;
    } else {
        program.frame(t, duration, W, H, &mut raw)?;
    }
    Ok(raw)
}
pub(super) fn proof(
    dir: &Path,
    i: usize,
    program: &Program,
    clock: FrameClock,
    duration: f64,
    samples: &focus::Samples,
    cached: Option<&layers::Strip>,
) -> Result<(Json, usize)> {
    let mut reused = 0;
    let mut sheet = Pixmap::new(3 * W, if samples.extra.is_empty() { H } else { 2 * H }).unwrap();
    for (j, &k) in (0..).zip(&samples.main).chain((3..).zip(&samples.extra)) {
        let raw = if let Some(tile) = cached.and_then(|c| c.tile(k)) {
            reused += 1;
            tile
        } else {
            thumbnail(program, clock, k, duration).map_err(|e| checks::at_frame(e, clock, k))?
        };
        sheet.draw_pixmap(
            (j % 3) * W as i32,
            (j / 3) * H as i32,
            PixmapRef::from_bytes(&raw, W, H).unwrap(),
            &Default::default(),
            Default::default(),
            None,
        );
    }
    save(
        &dir.join(format!("proof-{i}.png")),
        &sheet.encode_png().map_err(err)?,
    )?;
    let content = adaptive::sample(&sheet.data()[..3 * SIZE], samples.main.len());
    Ok((content, reused))
}
pub(super) fn write_index(
    dir: &Path,
    p: &Project,
    frames: impl IntoIterator<Item = u64>,
) -> Result<PathBuf> {
    let mut markers = String::from(";FFMETADATA1\n");
    let mut offset = 0;
    for (i, n) in frames.into_iter().enumerate() {
        let title = p.chapters[i]
            .id
            .replace(['\n', '\r', '\\', '#', ';', '='], " ");
        markers.push_str(&format!(
            "[CHAPTER]\nTIMEBASE=1/{}\nSTART={offset}\nEND={}\ntitle={title}\n",
            p.fps,
            offset + n
        ));
        offset += n;
    }
    let path = dir.join("chapters.txt");
    save(&path, markers.as_bytes())?;
    Ok(path)
}

pub(super) fn chapter_inputs(
    p: &Project,
    chapters: &[Json],
) -> Result<Vec<noema_render::ChapterInput>> {
    let mut inputs = Vec::with_capacity(chapters.len());
    for row in chapters {
        let clock = FrameClock::new(
            row["duration"]
                .as_f64()
                .ok_or_else(|| err("missing duration"))?,
            p.fps,
        )
        .map_err(err)?;
        if row["frames"].as_u64() != Some(clock.frames as u64) {
            return Err(err("unexpected frame count"));
        }
        let holds = row
            .get("holds")
            .map(|v| serde_json::from_value(v.clone()))
            .transpose()
            .map_err(err)?
            .unwrap_or_default();
        inputs.push(noema_render::ChapterInput { clock, holds });
    }
    Ok(inputs)
}
fn encode(
    dir: &Path,
    p: &Project,
    info: &mut Json,
    path: &Path,
    inputs: &[noema_render::ChapterInput],
    profile: noema_render::VideoProfile,
    trace: bool,
) -> Result<()> {
    let chapters = info["chapters"].as_array().unwrap();
    let markers = write_index(dir, p, inputs.iter().map(|c| c.clock.frames as u64))?;
    let start = Instant::now();
    let problem = std::sync::Mutex::new(None);
    // Capture only submitted frames. Holds keep their real local and global
    // indices. One bounded writer, no shared worker log or per-frame stdout.
    let mut file = trace
        .then(|| fs::File::create_new(dir.join("frames.jsonl")).map(BufWriter::new))
        .transpose()
        .map_err(err)?;
    let mut stats = trace.then(timing::Summary::default);
    let mut offsets = Vec::new();
    if trace {
        let mut base = 0;
        for c in inputs {
            offsets.push(base);
            base += c.clock.frames;
        }
    }
    let mut record = |i: usize, t: noema_render::FrameTiming| -> std::result::Result<(), String> {
        let us = |time: Instant| time.duration_since(start).as_micros();
        let row = json!({"chapter":p.chapters[i].id,"frame":t.frame,"movie_frame":offsets[i]+t.frame,
            "local_s":inputs[i].clock.time(t.frame),"pts_s":(offsets[i]+t.frame) as f64/f64::from(p.fps),
            "start_us":us(t.started),"updated_us":t.updated.map(us),"raster_us":t.raster.map(us),"rendered_us":us(t.rendered),
            "write_us":us(t.writing),"written_us":us(t.written)});
        stats.as_mut().unwrap().record(i, &row);
        writeln!(file.as_mut().unwrap(), "{row}").map_err(|e| e.to_string())
    };
    let cancel_file = dir.join("cancel");
    let streams = noema_render::encode_chapters(
        inputs,
        p.width,
        p.height(),
        path,
        Some(&markers),
        profile,
        if trace {Some(&mut record)}else{None},
        |i| {
            if cancel_file.exists() {
                return Err("cancelled".into());
            }
            let (mut program, seconds) =
                source::reopen(p, dir, i, &chapters[i], native::build()).map_err(|e|{
                    problem.lock().unwrap().get_or_insert_with(|| json!({"stage":"reopen","chapter":p.chapters[i].id,"action":"refresh draft"})); e.message
                })?;
            if let Program::Custom(shot) = &mut program {
                shot.collect_metrics=false;
            }
            let cfg=preflight::stream_config(p,program.scratch_bytes(p.height()))?;
            Ok(((program, seconds, inputs[i].clock, i), cfg))
        },
        |(program, seconds, clock, i), frame, buf| {
            if cancel_file.exists() {
                return Err("cancelled".into());
            }
            program
                .frame(
                    clock.time(frame).ok_or("frame outside chapter")?,
                    *seconds,
                    p.width,
                    p.height(),
                    buf,
                )
                .map(|_| ())
                .map_err(|d| {
                    problem.lock().unwrap().get_or_insert_with(||json!({"stage":"encoding","chapter":p.chapters[*i].id,"frame":frame,"time":clock.time(frame),"action":"inspect and correct this frame"}));
                    format!(
                        "chapter {} frame {frame} at {}s: {}",
                        p.chapters[*i].id,
                        clock.time(frame).unwrap(),
                        d.message
                    )
                })
        },
    )
    .map_err(|msg|{
        let mut e=err(msg);
        e.metrics.insert("first_failure".into(),problem.into_inner().unwrap().unwrap_or_else(||json!({"stage":"encoding","action":"check encoder and output space"})));
        e
    })?;
    if let Some(mut file) = file {
        file.flush().map_err(err)?;
        info["timing_file"] = json!(dir.join("frames.jsonl"));
        if let Some(stats) = stats {
            store(dir, "timing.json", &stats.finish(p, inputs))?;
            info["timing_summary"] = json!(dir.join("timing.json"));
        }
    }
    let rendered = streams.iter().map(|r| r.frames).sum::<usize>();
    let expected = inputs.iter().map(|c| c.clock.frames).sum::<usize>();
    info["encoding"]["skipped_raster_frames"] = json!(expected.saturating_sub(rendered));
    info["encode_s"] = json!(start.elapsed().as_secs_f64());
    for (i, report) in streams.iter().enumerate() {
        info["chapters"][i]["stream"] = report.json();
    }
    Ok(())
}

pub(super) fn matching_settings(p: &Project, rows: &[Json], actual: &Json) -> Result<bool> {
    let inputs = chapter_inputs(p, rows)?;
    let (_, expected) = adaptive::select(p, rows, &inputs);
    Ok(expected
        .as_object()
        .is_some_and(|o| o.iter().all(|(k, v)| actual[k] == *v)))
}
/// Only proven, identical output streams can bypass rasterization and encoding.
/// Author checks and preview samples are verified independently on every revision.
fn stream_key(
    p: &Project,
    rows: &[Json],
    encoder: &Json,
    profile: noema_render::VideoProfile,
) -> Result<String> {
    let mut h = blake3::Hasher::new();
    serde_json::to_writer(
        &mut h,
        &(
            engine_id(),
            encoder,
            profile.settings(p.fps),
            p.width,
            p.fps,
            p.accent,
            p.auto_repair,
        ),
    )
    .map_err(err)?;
    for row in rows {
        let visual = row["visual"]
            .as_str()
            .ok_or_else(|| err("missing frame program identity"))?;
        serde_json::to_writer(
            &mut h,
            &(
                &row["id"],
                visual,
                &row["duration"],
                &row["frames"],
                &row["holds"],
            ),
        )
        .map_err(err)?;
    }
    Ok(h.finalize().to_hex().to_string())
}

fn restore(dir: &Path, key: &str, frames: u64, dest: &Path) -> Option<String> {
    let root = dir.parent()?;
    let record = read_json(&root.join(format!(".media-{key}.json"))).ok()?;
    let from = job(root, record["job_id"].as_str()?).ok()?;
    if from == dir {
        return None;
    }
    let state = state(&from).ok()?;
    let proof = read_json(&from.join("encoded.json")).ok()?;
    let file = from.join("movie.mp4");
    let expected = proof["hash"].as_str()?;
    if state["status"] != "done"
        || state["decoded"]["frames"] != frames
        || proof["stream"] != key
        || proof["frames"] != frames
        || state["movie_hash"] != expected
        || !file.symlink_metadata().ok()?.is_file()
    {
        return None;
    }
    // Keep exported files independently writable. A modified copy is a miss.
    fs::copy(file, dest).ok()?;
    let hash = digest(dest).ok()?;
    (hash == expected).then_some(hash)
}

// Consecutive low-motion transitions start one frame earlier than a run of
// uniform frames. Keep evidence from the winning run, never seek the movie.
#[derive(Default)]
struct Run {
    length: u64,
    longest: u64,
    start: u64,
    pending: Vec<u8>,
    evidence: Vec<u8>,
}
impl Run {
    fn observe(&mut self, matches: bool, frame: u64, raw: &[u8], fps: u64, motion: bool) {
        if !matches {
            self.length = 0;
            self.pending.clear();
            return;
        }
        self.length += 1;
        let start = frame + u64::from(!motion) - self.length;
        let limit = if motion { 4 * fps } else { fps };
        // Copy only two early examples and the first frame past the threshold.
        if motion && (self.length == fps || self.length == 2 * fps) || self.length == limit + 1 {
            self.pending.extend_from_slice(raw);
        }
        if self.length > self.longest {
            self.longest = self.length;
            self.start = start;
            if self.length > limit && !self.pending.is_empty() {
                std::mem::swap(&mut self.evidence, &mut self.pending);
                self.pending.clear();
            }
        }
    }
}

pub(super) fn deliver(dir: &Path, p: &Project, info: &mut Json, expected: u64) -> Result<Json> {
    let chapters = info["chapters"].as_array().unwrap();
    let mut keys = BTreeMap::new();
    let mut offset = 0;
    for (i, v) in chapters.iter().enumerate() {
        for (j, t) in v["proof_times"].as_array().unwrap().iter().enumerate() {
            keys.insert(offset + t.as_u64().unwrap(), (i, j));
        }
        for (j, t) in v["focus_frames"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            keys.entry(offset + t.as_u64().ok_or_else(|| err("invalid focus sample"))?)
                .or_insert((i, 3 + j));
        }
        offset += v["frames"].as_u64().unwrap();
    }
    let temp = tempfile::Builder::new()
        .suffix(".mp4")
        .tempfile_in(dir)
        .map_err(err)?;
    let mut path = temp.path().canonicalize().map_err(err)?;
    let candidate_hash;
    let candidate = dir.join("encoded.mp4");
    let receipt = dir.join("encoded.json");
    let encoder = delivery::encoder_id()?;
    let identity = delivery::identity(p, &encoder)?;
    let inputs = chapter_inputs(p, chapters)?;
    let (profile, settings) = adaptive::select(p, chapters, &inputs);
    let stream = stream_key(p, chapters, &encoder, profile)?;
    let intent = dir.join("delivery.json");
    let intent = read_json(&intent)?;
    let trace = intent["trace"] == true;
    if intent["signature"] != identity {
        return Err(err("encoder or source changed since reservation"));
    }
    let prev = read_json(&receipt).unwrap_or_default();
    let saved = if candidate.exists() {
        candidate.clone()
    } else {
        dir.join("movie.mp4")
    };
    if !trace
        && saved.symlink_metadata().is_ok_and(|m| m.is_file())
        && prev["stream"] == stream
        && prev["signature"] == identity
        && prev["frames"] == expected
        && matching_settings(p, chapters, &prev["encoding"])?
        && prev["hash"] == digest(&saved)?
    {
        info["encoding"] = prev["encoding"].clone();
        info["resumed_verification"] = json!(true);
        candidate_hash = prev["hash"].clone();
        path = saved;
    } else {
        info["encoding"] = settings;
        let cached = if trace {
            None
        } else {
            restore(dir, &stream, expected, &path)
        };
        let hash = if let Some(hash) = cached {
            info["reused_encode"] = json!(true);
            hash
        } else {
            encode(dir, p, info, &path, &inputs, profile, trace)?;
            digest(&path)?
        };
        fs::rename(&path, &candidate).map_err(err)?;
        store(
            dir,
            "encoded.json",
            &json!({"signature":identity,"stream":stream,"frames":expected,"hash":hash,"encoding":info["encoding"]}),
        )?;
        candidate_hash = json!(hash);
        path = candidate;
    }
    // Decode the selected master once, checking all scheduled samples.
    let verification = Instant::now();
    info["phase"] = json!("verifying");
    store(dir, "state.json", info)?;
    progress(dir, info)?;
    let stamp = path.metadata().and_then(|m| m.modified()).map_err(err)?;
    let mut local_risk: Option<Json> = None;
    let mut comparison = Vec::new();
    let mut child = ffmpeg(dir)
        .arg("-i")
        .arg(&path)
        .args([
            "-an",
            "-vf",
            "scale=400:225:flags=area",
            "-fps_mode",
            "passthrough",
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(err)?;
    let mut reference = None;
    let mut count = 0u64;
    let mut raw = vec![0; SIZE];
    let mut previous = vec![0; SIZE];
    let fps = u64::from(p.fps);
    let mut still = Run::default();
    let mut uniform = Run::default();
    let mut worst = 0.0_f64;
    let mut decoded = Pixmap::new(3 * W, H).unwrap();
    // A-B-A luminance spikes within a shot are review hints. Do not treat
    // intentional cuts as flashes, change pixels, or decode a second time.
    let mut flash = None;
    let mut levels = [0_i32; 2];
    let scan = (|| -> Result<()> {
        let mut pipe = child.stdout.take().unwrap();
        loop {
            let read = pipe.read(&mut raw).map_err(err)?;
            if read == 0 {
                break;
            }
            pipe.read_exact(&mut raw[read..]).map_err(err)?;
            if count.is_multiple_of(32u64) && cancelled(dir) {
                return Err(err("cancelled"));
            }
            if flash.is_none() {
                let mut sum = 0i32;
                for k in 0..256 {
                    let offset = (k * 877 % (SIZE / 4)) * 4;
                    sum += i32::from(raw[offset])
                        + 2 * i32::from(raw[offset + 1])
                        + i32::from(raw[offset + 2]);
                }
                let luma = sum / 1024;
                let [a, b] = levels;
                if count > 1
                    && (b - a).abs() >= 48
                    && (luma - b).abs() >= 48
                    && (luma - a).abs() <= 8
                    && ![count - 1, count]
                        .iter()
                        .any(|n| keys.get(n).is_some_and(|&(_, j)| j == 0))
                {
                    noema_render::save_png(&previous, W, H, &dir.join("review-flash.png"))
                        .map_err(err)?;
                    flash = Some(count - 1);
                }
                levels = [b, luma];
            }
            let quiet = count > 0
                && (raw == previous
                    || raw
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .step_by(3)
                        .zip(previous.as_chunks::<4>().0.iter().step_by(3))
                        .filter(|(x, y)| {
                            x[0].abs_diff(y[0]) > 12
                                || x[1].abs_diff(y[1]) > 12
                                || x[2].abs_diff(y[2]) > 12
                        })
                        .take(10)
                        .count()
                        < 10);
            still.observe(quiet, count, &raw, fps, true);
            // A run of spatially uniform frames merits review, including unintended blackouts.
            let blank = !raw
                .as_chunks::<4>()
                .0
                .iter()
                .step_by(7)
                .any(|p| (0..3).any(|k| p[k].abs_diff(raw[k]) > 18));
            uniform.observe(blank, count, &raw, fps, false);
            if let Some(&(i, j)) = keys.get(&count) {
                if j == 0 {
                    reference =
                        Some(Pixmap::load_png(dir.join(format!("proof-{i}.png"))).map_err(err)?);
                    decoded.fill(tiny_skia::Color::TRANSPARENT)
                }
                if j < 3 {
                    decoded.draw_pixmap(
                        j as i32 * W as i32,
                        0,
                        PixmapRef::from_bytes(&raw, W, H).unwrap(),
                        &Default::default(),
                        Default::default(),
                        None,
                    );
                    if j + 1 == info["chapters"][i]["proof_times"].as_array().unwrap().len() {
                        save(
                            &dir.join(format!("decoded-{i}.png")),
                            &decoded.encode_png().map_err(err)?,
                        )?
                    }
                }
                let img = reference
                    .as_ref()
                    .ok_or_else(|| err("missing reference sheet"))?;
                let stride = W as usize * 4;
                if img.width() != 3 * W || img.height() < (j / 3 + 1) as u32 * H {
                    return Err(err("invalid reference strip"));
                }
                let mut sum = 0u64;
                let mut peak = 0u64;
                let mut at = (0, 0);
                let mut blocks = [0u64; 16];
                for (y, (row, actual)) in img
                    .data()
                    .chunks_exact(3 * stride)
                    .skip(j / 3 * H as usize)
                    .take(H as usize)
                    .zip(raw.chunks_exact(stride))
                    .enumerate()
                {
                    let start = j % 3 * stride;
                    for (x, (a, b)) in row[start..start + stride]
                        .as_chunks::<100>()
                        .0
                        .iter()
                        .zip(actual.as_chunks::<100>().0)
                        .enumerate()
                    {
                        let delta = a
                            .iter()
                            .zip(b)
                            .map(|(u, v)| u.abs_diff(*v) as u64)
                            .sum::<u64>();
                        sum += delta;
                        blocks[x] += delta;
                        if y % 15 == 14 {
                            if blocks[x] > peak {
                                peak = blocks[x];
                                at = (x * 25, y - 14)
                            }
                            blocks[x] = 0;
                        }
                    }
                }
                let mae = sum as f64 / SIZE as f64;
                let localized = peak as f64 / (25. * 15. * 3.);
                if localized > 55.
                    && local_risk
                        .as_ref()
                        .is_none_or(|v| v["mae"].as_f64().unwrap_or(0.) < localized)
                {
                    let row = &info["chapters"][i];
                    let frame = if j < 3 {
                        &row["proof_times"][j]
                    } else {
                        &row["focus_frames"][j - 3]
                    };
                    // Keep only the strongest flagged pair in memory. Both
                    // tiles already exist in this comparison, including focus frames.
                    {
                        comparison.clear();
                        let start = j % 3 * stride;
                        for (src, dst) in img
                            .data()
                            .chunks_exact(3 * stride)
                            .skip(j / 3 * H as usize)
                            .zip(raw.chunks_exact(stride))
                        {
                            comparison.extend_from_slice(&src[start..start + stride]);
                            comparison.extend_from_slice(dst);
                        }
                    }
                    local_risk = Some(
                        json!({"issue":"local_difference","chapter":row["id"],"frame":frame,
                        "at":frame.as_u64().unwrap() as f64/p.fps as f64,"thumbnail_rect":[at.0,at.1,25,15],"mae":localized}),
                    );
                }
                worst = worst.max(mae);

                if mae > 30.0 {
                    let row = &info["chapters"][i];
                    let frame = if j < 3 {
                        &row["proof_times"][j]
                    } else {
                        &row["focus_frames"][j - 3]
                    };
                    let mut e = err(format!(
                        "chapter {}: preview and encoded frame differ (MAE {mae:.1})",
                        p.chapters[i].id
                    ));
                    e.metrics.insert("first_failure".into(),json!({"stage":"verifying","chapter":p.chapters[i].id,
                        "frame":frame,"time":frame.as_u64().unwrap() as f64/p.fps as f64,"actual":mae,
                        "action":"check the source frame and encoder before a new delivery"}));
                    return Err(e);
                }
            }
            count += 1;
            std::mem::swap(&mut raw, &mut previous);
        }
        Ok(())
    })();
    if scan.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(err)?;
    scan?;
    if !status.success() || count != expected {
        return Err(err(format!(
            "decoded {count} of {expected} frames, {status}"
        )));
    }
    if uniform.longest == expected {
        return Err(err("no visible foreground detected in decoded video"));
    }
    if cancelled(dir) {
        return Err(err("cancelled"));
    }
    let mut review = Vec::new();
    let mut report = |issue: &str, start: u64, length: u64, frames: &[u64]| {
        let mut local = start;
        for row in info["chapters"].as_array().unwrap() {
            let n = row["frames"].as_u64().unwrap();
            if local < n {
                let mut note = json!({"issue":issue,"chapter":row["id"],"frame":local,"at":local as f64/p.fps as f64,"global_frame":start,"length":length});
                if !frames.is_empty() {
                    note["image_frames"] = json!(frames);
                }
                review.push(note);
                break;
            }
            local -= n;
        }
    };
    if let Some(frame) = flash {
        report("flash", frame, 1, &[frame]);
    }
    for (issue, run) in [("uniform", &uniform), ("low_motion", &still)] {
        if run.evidence.is_empty() {
            continue;
        }
        let start = run.start;
        let frames = [start + fps, start + 2 * fps, start + 4 * fps + 1];
        let rows = run.evidence.len() / SIZE;
        let file = dir.join(format!("review-{issue}.png"));
        let saved = noema_render::save_png(&run.evidence, W, H * rows as u32, &file).is_ok();
        report(
            issue,
            start,
            run.longest,
            if saved { &frames[..rows] } else { &[] },
        );
    }
    if let Some(mut note) = local_risk {
        if comparison.len() == 2 * SIZE
            && noema_render::save_png(&comparison, 2 * W, H, &dir.join("review-local.png")).is_ok()
        {
            note["pair"] = json!(["proof", "decoded"]);
        }
        review.push(note);
    }
    if path.metadata().and_then(|m| m.modified()).map_err(err)? != stamp {
        return Err(err("output changed during verification"));
    }
    let movie = dir.join("movie.mp4");
    if movie != path {
        fs::rename(path, &movie).map_err(err)?;
    }
    info["movie_hash"] = candidate_hash;
    // Publish a hint only after successful decoding. Readers also require a
    // completed job, matching receipt and verified file bytes.
    if let Some(root) = dir.parent().filter(|_| !trace) {
        let _ = store(
            root,
            &format!(".media-{stream}.json"),
            &json!({"job_id":dir.file_name().unwrap().to_str()}),
        );
    }
    let mut decoded = json!({"frames":count,"longest_uniform_frames":uniform.longest,"longest_low_motion_frames":still.longest,"max_thumbnail_mae":worst,"samples":keys.len()});
    if !review.is_empty() {
        decoded["review"] = json!(review);
    }
    info["verification_s"] = json!(verification.elapsed().as_secs_f64());
    Ok(decoded)
}

/// An explicit view reads the verified local movie. The caller groups crops
/// by sorted, unique movie frame and writes opaque tiles to fixed rectangles.
pub(super) fn selected(
    dir: &Path,
    state: &Json,
    project_fps: u32,
    frames: Vec<usize>,
    raw: &mut Pixmap,
    mut accept: impl FnMut(usize, &Pixmap) -> Result<()>,
) -> Result<()> {
    let file = dir.join("movie.mp4");
    if !file.symlink_metadata().is_ok_and(|m| m.is_file())
        || state["video"] != json!(file)
        || state["movie_hash"] != digest(&file)?
        || !(1..=preview::FILE_TILES).contains(&frames.len())
        || !frames.windows(2).all(|pair| pair[0] < pair[1])
    {
        return Err(err("finished movie unavailable or changed"));
    }
    // Noema delivers constant-rate, zero-origin video. Keep nearby samples
    // together. A gap longer than the longest configured software GOP is
    // worth a fresh seek, without running multiple decoders concurrently.
    let fps = state["fps"]
        .as_u64()
        .filter(|&v| v > 0 && v == u64::from(project_fps));
    let groups = frames.chunk_by(|a, b| fps.is_none() || b - a <= 600);
    for mut group in groups {
        if let Some(rate) = fps.filter(|&rate| group[0] as u64 >= rate) {
            let mut delivered = 0;
            let mut tile_failed = false;
            let result = decode_selected(dir, group, Some(rate), raw, &mut |frame, src| {
                let tile = accept(frame, src);
                tile_failed = tile.is_err();
                delivered += 1;
                tile
            });
            if tile_failed || delivered == group.len() {
                result?;
                continue;
            }
            // Retry only the missing suffix, never composite a tile twice.
            group = &group[delivered..];
        }
        decode_selected(dir, group, None, raw, &mut accept)?;
    }
    Ok(())
}

fn decode_selected(
    dir: &Path,
    frames: &[usize],
    seek_fps: Option<u64>,
    raw: &mut Pixmap,
    accept: &mut impl FnMut(usize, &Pixmap) -> Result<()>,
) -> Result<()> {
    let mut cmd = ffmpeg(dir);
    if let Some(rate) = seek_fps {
        // Seek to a whole second at or before the target. Preserve absolute
        // presentation timestamps: n restarts at zero after input seeking.
        cmd.args(["-copyts", "-ss", &(frames[0] as u64 / rate).to_string()]);
    }
    let select = frames
        .iter()
        .enumerate()
        .map(|(i, f)| match seek_fps {
            // Never substitute a later match if a requested timestamp is missing.
            Some(rate) => format!("eq(selected_n\\,{i})*lt(abs(t*{rate}-{f})\\,0.00001)"),
            None => format!("eq(n\\,{f})"),
        })
        .collect::<Vec<_>>()
        .join("+");
    let mut child = cmd
        .args([
            "-protocol_whitelist",
            "file,pipe",
            "-f",
            "mov",
            "-i",
            "movie.mp4",
            "-map",
            "0:v:0",
            "-an",
            "-vf",
            &format!("select={select}"),
            "-frames:v",
            &frames.len().to_string(),
            "-fps_mode",
            "passthrough",
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(err)?;
    let read = (|| {
        let mut pipe = child.stdout.take().unwrap();
        for &frame in frames {
            pipe.read_exact(raw.data_mut()).map_err(err)?;
            accept(frame, raw)?;
        }
        if pipe.read(&mut [0]).map_err(err)? != 0 {
            return Err(err("unexpected frame size"));
        }
        Ok(())
    })();
    if read.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(err)?;
    read?;
    if !status.success() {
        return Err(err("selected movie decode failed"));
    }
    Ok(())
}

#[cfg(test)]
mod interval_tests {
    use super::*;

    #[test]
    fn longest_run_owns_its_samples_even_after_shorter_or_equal_runs() {
        let mut s = Run::default();
        let mut index = 0;
        for length in [8, 9, 16, 10, 16] {
            s.observe(false, index, &[], 2, true);
            for _ in 0..length {
                index += 1;
                s.observe(true, index, &[index as u8], 2, true);
            }
            if length == 8 {
                assert!(s.evidence.is_empty());
            }
            index += 1;
        }
        assert_eq!((s.start, s.longest), (19, 16));
        assert_eq!(s.evidence, [21, 23, 28]);
    }

    #[test]
    fn uniform_counts_frames_not_transitions() {
        let mut u = Run::default();
        for i in 0..10 {
            u.observe(true, i, &[i as u8], 10, false);
        }
        assert!(u.evidence.is_empty());
        u.observe(true, 10, &[10], 10, false);
        assert_eq!((u.start, u.longest), (0, 11));
        assert_eq!(u.evidence, [10]);
    }
}
