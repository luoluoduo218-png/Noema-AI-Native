use super::*;
use std::process::{Command, Stdio};
use tiny_skia::{Pixmap, PixmapRef};
fn ffmpeg(dir: &Path) -> Command {
    let mut c = Command::new(std::env::var_os("FFMPEG").unwrap_or_else(|| "ffmpeg".into()));
    c.current_dir(dir)
        .args(["-v", "error", "-nostdin", "-xerror"])
        .stdin(Stdio::null());
    c
}
const W: u32 = 400;
const H: u32 = 225;
const SIZE: usize = (W * H * 4) as usize;
pub(super) fn proof(
    dir: &Path,
    i: usize,
    program: &Program,
    clock: FrameClock,
    duration: f64,
    mut times: Vec<f64>,
) -> Result<Vec<usize>> {
    let mut sheet = Pixmap::new(3 * W, H).unwrap();
    let mut selected = vec![clock.frames / 2];
    if clock.frames > 1 {
        selected.push(clock.frames - 1);
        selected.dedup()
    }
    times.extend([0., duration]);
    for t in times {
        let j = clock.first_at_or_after(t).min(clock.frames - 1);
        if !selected.contains(&j) {
            selected.push(j)
        }
        if selected.len() == 3 {
            break;
        }
    }
    selected.sort_unstable();
    for (j, &k) in selected.iter().enumerate() {
        let mut raw = vec![0; SIZE];
        program.frame(clock.time(k).unwrap(), duration, W, H, &mut raw)?;
        sheet.draw_pixmap(
            j as i32 * W as i32,
            0,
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
    Ok(selected)
}
pub(super) fn write_index(
    dir: &Path,
    p: &Project,
    frames: impl IntoIterator<Item = u64>,
) -> Result<PathBuf> {
    let mut list = String::new();
    let mut markers = String::from(";FFMETADATA1\n");
    let mut offset = 0;
    for (i, n) in frames.into_iter().enumerate() {
        list.push_str(&format!(
            "file 'part-{i}.mp4'\nduration {:.12}\n",
            n as f64 / p.fps as f64
        ));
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
    save(&dir.join("concat.txt"), list.as_bytes())?;
    let path = dir.join("chapters.txt");
    save(&path, markers.as_bytes())?;
    Ok(path)
}

pub(super) fn deliver(dir: &Path, p: &Project, info: &Json, expected: u64) -> Result<Json> {
    let chapters = info["chapters"].as_array().unwrap();
    let mut keys = BTreeMap::new();
    let mut offset = 0;
    for (i, v) in chapters.iter().enumerate() {
        for (j, t) in v["proof_times"].as_array().unwrap().iter().enumerate() {
            keys.insert(offset + t.as_u64().unwrap(), (i, j));
        }
        offset += v["frames"].as_u64().unwrap();
    }
    let temp = tempfile::Builder::new()
        .suffix(".mp4")
        .tempfile_in(dir)
        .map_err(err)?;
    let path = temp.path().canonicalize().map_err(err)?;
    // A freshly encoded single chapter already carries the right markers.
    // Restored clips may belong to a differently named project, so remux them.
    if chapters.len() == 1 && chapters[0]["reused"] == false && chapters[0]["reused_video"] != true
    {
        fs::copy(dir.join("part-0.mp4"), &path).map_err(err)?;
    } else {
        write_index(
            dir,
            p,
            chapters.iter().map(|v| v["frames"].as_u64().unwrap()),
        )?;
        let o = ffmpeg(dir)
            .args([
                "-y",
                "-f",
                "concat",
                "-safe",
                "1",
                "-i",
                "concat.txt",
                "-i",
                "chapters.txt",
                "-map",
                "0:v",
                "-map_chapters",
                "1",
                "-c",
                "copy",
                "-movflags",
                "+faststart",
            ])
            .arg(&path)
            .output()
            .map_err(err)?;
        if !o.status.success() {
            return Err(fail(String::from_utf8_lossy(&o.stderr).to_string()));
        }
    }
    // Decode every frame. Keep only one sample per chapter and a bounded motion summary.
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
    let mut count = 0u64;
    let mut raw = vec![0; SIZE];
    let mut previous = vec![0; SIZE];
    let mut unchanged = 0;
    let mut longest = 0;
    let mut worst = 0.0_f64;
    let mut decoded = Pixmap::new(3 * W, H).unwrap();
    let mut blank = 0;
    let mut max_blank = 0;
    let scan = (|| -> Result<()> {
        let mut pipe = child.stdout.take().unwrap();
        while pipe.read(&mut raw[..1]).map_err(err)? != 0 {
            pipe.read_exact(&mut raw[1..]).map_err(err)?;
            if count.is_multiple_of(32u64) && cancelled(dir) {
                return Err(err("cancelled"));
            }
            if count > 0
                && raw
                    .iter()
                    .step_by(12)
                    .zip(previous.iter().step_by(12))
                    .filter(|(x, y)| x.abs_diff(**y) > 12)
                    .take(10)
                    .count()
                    < 10
            {
                unchanged += 1;
                longest = longest.max(unchanged)
            } else {
                unchanged = 0
            }
            // A run of spatially uniform frames merits review, including unintended blackouts.
            if raw
                .as_chunks::<4>()
                .0
                .iter()
                .step_by(7)
                .any(|p| (0..3).any(|k| p[k].abs_diff(raw[k]) > 18))
            {
                blank = 0
            } else {
                blank += 1;
                max_blank = max_blank.max(blank)
            }
            if let Some(&(i, j)) = keys.get(&count) {
                let img = Pixmap::load_png(dir.join(format!("proof-{i}.png"))).map_err(err)?;
                if j == 0 {
                    decoded.fill(tiny_skia::Color::TRANSPARENT)
                }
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
                let tile = img
                    .clone_rect(
                        tiny_skia::IntRect::from_xywh(j as i32 * W as i32, 0, W, H).unwrap(),
                    )
                    .unwrap();
                let mae = tile
                    .data()
                    .iter()
                    .zip(&raw)
                    .map(|(a, b)| a.abs_diff(*b) as u64)
                    .sum::<u64>() as f64
                    / SIZE as f64;
                worst = worst.max(mae);

                if mae > 30.0 {
                    return Err(err(format!(
                        "chapter {}: preview and encoded frame differ (MAE {mae:.1})",
                        i + 1
                    )));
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
    if max_blank == expected {
        return Err(err("no visible foreground detected in decoded video"));
    }
    temp.persist(dir.join("movie.mp4")).map_err(err)?;
    Ok(
        json!({"frames":count,"longest_uniform_frames":max_blank,"longest_low_motion_frames":longest,"max_thumbnail_mae":worst,"samples":keys.len()}),
    )
}
