//! Resolve the entire sheet before opening any program or decoder. Group by
//! chapter and displayed frame, even for non-adjacent crops in the request.
use super::*;
struct Tile {
    request: usize,
    slot: usize,
    rect: [u32; 4],
    crop: Option<[u32; 4]>,
}
type Tiles = BTreeMap<usize, BTreeMap<usize, Vec<Tile>>>;
fn blit(out: &mut Pixmap, src: &Pixmap, tiles: &[Tile]) -> Result<()> {
    let thumb = std::cell::OnceCell::new();
    for tile in tiles {
        // Always scale a proof at the origin. Baking a sheet offset into the
        // transform changes rounding by a level on some fractional scales.
        if tile.crop.is_none() && tile.rect[2..] == [media::W, media::H] {
            let pix = thumb.get_or_init(|| native::Shot::scale(src));
            noema_render::preview_blit(out, pix, tile.rect, Some([0, 0, media::W, media::H]))
                .map_err(err)?;
            continue;
        }
        noema_render::preview_blit(out, src, tile.rect, tile.crop).map_err(err)?;
    }
    Ok(())
}
pub(super) enum Mode {
    Single,
    Batch,
    Supplement,
    File,
}
pub(super) fn view(
    dir: &Path,
    s: &Json,
    rows: &[Json],
    mut meta: Json,
    shots: &[Shot],
    image: bool,
    mode: Mode,
) -> Result<View> {
    let single = matches!(mode, Mode::Single);
    let (limit, max_h) = if matches!(mode, Mode::File) {
        (FILE_TILES, 4500)
    } else {
        (6, 900)
    };
    let mut p = Project::snapshot(read_json(&dir.join("project.json"))?)?;
    let decoded = s["status"] == "done" && s["video"].is_string();
    let mut groups = Tiles::new();
    let mut offsets = vec![0usize];
    if decoded {
        for row in rows {
            let frames = row["frames"]
                .as_u64()
                .ok_or_else(|| err("missing frame count"))? as usize;
            offsets.push(
                offsets
                    .last()
                    .unwrap()
                    .checked_add(frames)
                    .ok_or_else(|| err("frame offset overflow"))?,
            );
        }
        if s["decoded"]["frames"] != json!(offsets.last()) {
            return Err(err("inconsistent delivery frame count"));
        }
    }
    let (mut x, mut y, mut row_h, mut width) = (0, 0, 0, 0);
    let mut layout = Vec::new();
    for (request, shot) in shots.iter().enumerate() {
        if decoded && !shot.metrics.is_empty() {
            return Err(err(
                "measurements are available on draft_id only, a movie contains pixels",
            ));
        }
        let id = &shot.chapter;
        let i = rows
            .iter()
            .position(|r| r["id"].as_str() == Some(id))
            .ok_or_else(|| err(format!("unknown or unfinished chapter {id}")))?;
        if p.chapters.get(i).is_none_or(|c| &c.id != id)
            || !rows[i]["error"].is_null()
            || rows[i]["blocked_by"].is_array()
        {
            return Err(err(format!("inspect the issue in {id} first")));
        }
        let clock = FrameClock::new(
            rows[i]["duration"]
                .as_f64()
                .ok_or_else(|| err("missing duration"))?,
            p.fps,
        )
        .map_err(err)?;
        if rows[i]["frames"] != clock.frames {
            return Err(err("inconsistent chapter timing"));
        }
        let mut times = [0.; 3];
        for (i, moment) in shot.at.iter().enumerate() {
            times[i] = match *moment {
                Moment::Seconds(t) => t,
                Moment::Frame { frame } => clock.time(frame).ok_or_else(|| {
                    err(format!(
                        "chapter {id} frame {frame} outside 0..{}",
                        clock.frames
                    ))
                })?,
            };
        }
        let (frames, mut size) = noema_render::preview_layout(
            clock,
            p.width,
            p.height(),
            &times[..shot.at.len()],
            shot.crop,
        )
        .map_err(err)?;
        if (shots.len() > 1 || matches!(mode, Mode::Supplement))
            && shot.crop.is_none()
            && size[0] > 400
        {
            size = [
                400,
                ((400. * p.height() as f64 / p.width as f64).round() as u32).max(1),
            ];
        }
        let [w, h] = size;
        if single {
            meta["chapter"] = json!(id);
            meta["frames"] = json!(frames);
            if decoded {
                meta["movie_frames"] =
                    json!(frames.iter().map(|&k| offsets[i] + k).collect::<Vec<_>>());
            }
            meta["tile"] = json!(size);
            if let Some(r) = shot.crop {
                meta["crop"] = json!(r);
            }
        }
        for k in frames {
            if x + w > 1440 {
                x = 0;
                y += row_h;
                row_h = 0;
            }
            if y + h > max_h || layout.len() >= limit {
                return Err(err(format!(
                    "fit up to {limit} tiles in 1440x{max_h}, reduce crop area or split shots"
                )));
            }
            let rect = [x, y, w, h];
            let mut tile = json!({"chapter":id,"frame":k,"rect":rect});
            if let Some(crop) = shot.crop {
                tile["crop"] = json!(crop);
            }
            if decoded {
                tile["movie_frame"] = json!(offsets[i] + k);
            }
            layout.push(tile);
            groups
                .entry(i)
                .or_default()
                .entry(k)
                .or_default()
                .push(Tile {
                    request,
                    slot: layout.len() - 1,
                    rect,
                    crop: shot.crop,
                });
            x += w;
            width = width.max(x);
            row_h = row_h.max(h);
        }
    }
    meta["source"] = json!(if decoded { "decoded_movie" } else { "scene" });
    meta["fps"] = json!(p.fps);
    meta["canvas"] = json!([p.width, p.height()]);
    if !image && !shots.iter().any(|r| !r.metrics.is_empty()) {
        if !single {
            meta["tiles"] = Json::Array(layout);
        }
        return Ok(View { meta, png: None });
    }
    let mut out = Pixmap::new(width, y + row_h).ok_or_else(|| err("invalid preview sheet"))?;
    let dimensions = (p.width, p.height());
    let canvas = || Pixmap::new(dimensions.0, dimensions.1).ok_or_else(|| err("invalid canvas"));
    if decoded {
        let mut raw = canvas()?;
        let mut requests = BTreeMap::new();
        for (i, group) in groups {
            for (k, tiles) in group {
                requests.insert(offsets[i] + k, tiles);
            }
        }
        media::selected(
            dir,
            s,
            p.fps,
            requests.keys().copied().collect(),
            &mut raw,
            |frame, src| blit(&mut out, src, &requests[&frame]),
        )?;
    } else {
        let standalone = native::engine().is_none();
        let mut raw = None;
        let mut reused = 0;
        let build = native::build().or_else(|| s["native_build"].as_str());
        let mut metrics = BTreeMap::new();
        for (i, group) in groups {
            let saved = read_json(&dir.join(format!("cache-{i}.json")))?;
            let report = format!("report-{i}.json");
            let custom = p.chapters[i].custom.is_some();
            let archived = custom && standalone;
            let result = &saved["result"];
            let checked = custom && layers::valid(&saved);
            if archived {
                // The immutable draft records the exact callback fingerprint.
                // Only its checked pixels and measurements may be read here.
                if !checked
                    || result["visual"] != rows[i]["visual"]
                    || result["id"] != rows[i]["id"]
                {
                    return Err(err("invalid native preview record"));
                }
                p.chapters[i].dependency_key = result["visual"]
                    .as_str()
                    .ok_or_else(|| err("missing visual key"))?
                    .to_owned();
            }
            if saved["key"] != chapter_key(&p, i, build)? {
                return Err(err(if standalone && build.is_some() {
                    "native dependency or engine changed, use noema native DIR preview --shots JSON"
                } else {
                    "chapter or engine changed, refresh draft"
                }));
            }
            if saved["files"][&report] != digest(&dir.join(&report))? {
                return Err(err("chapter report changed, refresh draft"));
            }
            let mut source = None;
            let strip = std::cell::OnceCell::new();
            for (k, tiles) in group {
                let need_metrics =
                    single || tiles.iter().any(|t| !shots[t.request].metrics.is_empty());
                if !image && !need_metrics {
                    continue;
                }
                // Only native proofs are downsampled from the delivery canvas.
                // Never substitute a proof for a crop or a higher resolution.
                let cached = (|| -> Option<native::Measurements> {
                    if !checked
                        || (image
                            && tiles
                                .iter()
                                .any(|t| t.crop.is_some() || t.rect[2..] != [media::W, media::H]))
                    {
                        return None;
                    }
                    let values = if need_metrics {
                        serde_json::from_value(result["sample_values"][k.to_string()].clone())
                            .ok()?
                    } else {
                        native::Measurements::new()
                    };
                    if image {
                        let file = format!("proof-{i}.png");
                        let sheet = strip
                            .get_or_init(|| {
                                layers::Strip::open(
                                    &dir.join(&file),
                                    &saved["files"][&file],
                                    &result["proof_times"],
                                    &result["focus_frames"],
                                )
                            })
                            .as_ref()?;
                        for t in &tiles {
                            sheet.blit(k, &mut out, t.rect)?;
                        }
                    }
                    Some(values)
                })();
                let values = if let Some(values) = cached {
                    reused += tiles.len();
                    values
                } else {
                    if archived {
                        return Err(err("use noema native DIR preview --shots JSON for uncached local drawings and crops"));
                    }
                    if source.is_none() {
                        let (program, duration) = source::reopen(&p, dir, i, &rows[i], build)?;
                        source = Some((
                            program,
                            duration,
                            FrameClock::new(duration, p.fps).map_err(err)?,
                        ));
                    }
                    let (program, duration, clock) = source.as_ref().unwrap();
                    if raw.is_none() {
                        raw = Some(canvas()?);
                    }
                    let raw = raw.as_mut().unwrap();
                    let values = program.frame(
                        clock.time(k).ok_or_else(|| err("invalid frame"))?,
                        *duration,
                        p.width,
                        p.height(),
                        raw.data_mut(),
                    )?;
                    if image {
                        blit(&mut out, raw, &tiles)?;
                    }
                    values
                };
                for tile in &tiles {
                    let keys = &shots[tile.request].metrics;
                    if keys.is_empty() {
                        continue;
                    }
                    let info = &mut layout[tile.slot];
                    let selected = keys
                        .iter()
                        .filter_map(|k| values.get(k).map(|v| (k, v)))
                        .collect::<BTreeMap<_, _>>();
                    if keys.iter().any(|k| !values.contains_key(k)) {
                        info["available"] = json!(values
                            .keys()
                            .take(8)
                            .map(|k| k.chars().take(48).collect::<String>())
                            .collect::<Vec<_>>());
                    }
                    info["metrics"] = json!(selected);
                }
                if single && !values.is_empty() {
                    metrics.insert(k, values.into_iter().take(8).collect::<BTreeMap<_, _>>());
                }
            }
        }
        if reused > 0 {
            meta["reused_tiles"] = json!(reused);
            if reused == layout.len() {
                meta["source"] = json!("proof");
            }
        }
        if !metrics.is_empty() {
            meta["metrics"] = json!(layout
                .iter()
                .filter_map(|t| metrics.get(&(t["frame"].as_u64()? as usize)))
                .collect::<Vec<_>>());
        }
    }
    if !single {
        meta["tiles"] = Json::Array(layout);
    }
    Ok(View {
        meta,
        png: if image {
            Some(out.encode_png().map_err(err)?)
        } else {
            None
        },
    })
}
