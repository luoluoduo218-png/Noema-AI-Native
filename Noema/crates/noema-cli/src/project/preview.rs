//! Bounded AI view. Cached overviews, source frames for drafts, selected
//! decoded frames for finished movies. All requested times are chapter-local.
mod targets;
pub(super) const FILE_TILES: usize = 60;
use rmcp::schemars;

#[derive(Clone, Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
enum Moment {
    Seconds(f64),
    Frame { frame: usize },
}

#[derive(Clone, Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    chapter: String,
    /// Chapter-local seconds or exact zero-based frames, e.g. [0.5, {"frame":16}].
    #[serde(default)]
    at: Vec<Moment>,
    crop: Option<[u32; 4]>,
    /// Draft only. Up to eight measurement names per tile.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    metrics: Vec<String>,
}
use super::*;
use tiny_skia::Pixmap;

#[derive(clap::Args)]
pub struct Options {
    /// Job directory returned by the project worker.
    directory: PathBuf,
    #[command(flatten)]
    selection: Selection,
}

#[derive(Clone)]
struct Shots(Vec<Shot>);
fn parse_shots(s: &str) -> std::result::Result<Shots, String> {
    serde_json::from_str(s)
        .map(Shots)
        .map_err(|e| format!("expected a JSON array of shots ({e})"))
}
fn parse_crop(s: &str) -> std::result::Result<[u32; 4], String> {
    s.split(',')
        .map(|v| v.trim().parse::<u32>())
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| "expected nonnegative crop coordinates")?
        .try_into()
        .map_err(|_| "crop requires x,y,width,height".into())
}
#[derive(clap::Args, Default)]
pub(super) struct Selection {
    #[arg(skip)]
    pub(super) automatic: bool,
    /// JSON array of {chapter,at,crop,metrics}. Use seconds or {"frame":0} in at. Up to 6 tiles, or 60 with explicit -o.
    #[arg(long,value_parser=parse_shots)]
    shots: Option<Shots>,
    #[arg(long)]
    chapter: Option<String>,
    /// Up to three chapter-local seconds separated by commas.
    #[arg(long, value_delimiter = ',')]
    at: Vec<f64>,
    /// Exact delivery pixels: x,y,width,height.
    #[arg(long,value_parser=parse_crop)]
    crop: Option<[u32; 4]>,
    /// Skip this many ranked chapters.
    #[arg(long, default_value_t = 0)]
    offset: usize,
    /// Save the single image. Without this, print metadata only.
    #[arg(short, long)]
    pub(super) output: Option<PathBuf>,
}

#[derive(Default)]
pub struct Query {
    pub shots: Option<Vec<Shot>>,
    pub chapter: Option<String>,
    pub at: Vec<f64>,
    pub crop: Option<[u32; 4]>,
    pub offset: usize,
    pub reused_draft: bool,
    pub delivery_summary: bool,
    pub automatic: bool,
    pub file_sheet: bool,
}

pub struct View {
    pub meta: Json,
    pub png: Option<Vec<u8>>,
}

fn read_png(file: &Path, strip: bool) -> Result<Vec<u8>> {
    if !file
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 4_000_000)
    {
        return Err(err("preview unavailable or too large"));
    }
    let b = fs::read(file).map_err(err)?;
    if b.len() < 24 || &b[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err(err("invalid preview"));
    }
    let w = u32::from_be_bytes(b[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(b[20..24].try_into().unwrap());
    if w == 0 || h == 0 || w > 1200 || h > 900 || strip && (w != 1200 || !matches!(h, 225 | 450)) {
        return Err(err("unexpected preview dimensions"));
    }
    Ok(b)
}

fn problem(row: &Json) -> Json {
    let e = &row["error"];
    let mut m = json!({"chapter":row["id"],"code":e["code"],"message":e["message"].as_str().unwrap_or("").chars().take(320).collect::<String>()});
    let f = &e["metrics"]["first_failure"];
    if let Some(code) = f["code"].as_str() {
        m["finding"] = json!(code.chars().take(80).collect::<String>());
    }
    if let Some(detail) = f["detail"].as_str() {
        m["detail"] = json!(detail.chars().take(200).collect::<String>());
    }
    for key in [
        "time",
        "frame",
        "at",
        "region",
        "beat",
        "metric",
        "actual",
        "expected",
        "goal",
        "reason",
        "minimum_mib",
        "available_mib",
        "chapter",
        "field",
        "tolerance",
        "conflicts_with",
        "available",
        "stage",
        "action",
        "clearance_vu",
        "direction",
    ] {
        let value = f.get(key).or_else(|| f["first_failure"].get(key));
        if let Some(v) = value.filter(|v| v.to_string().len() <= 160) {
            m[key] = v.clone();
        }
    }
    for field in ["line", "col", "beat_id"] {
        if !e[field].is_null() {
            m[field] = e[field].clone();
        }
    }
    for field in [
        "required_seconds",
        "maximum_seconds",
        "failed_samples",
        "control",
        "preview_error",
    ] {
        if let Some(value) = e["metrics"]
            .get(field)
            .filter(|v| v.to_string().len() <= 200)
        {
            m[field] = value.clone();
        }
    }
    if let Some(also) = e["metrics"]["also"].as_array() {
        let more: Vec<_> = also
            .iter()
            .filter(|f| f.to_string().len() <= 540)
            .take(3)
            .collect();
        if !more.is_empty() {
            m["also"] = json!(more);
        }
    }
    let code = m["finding"]
        .as_str()
        .or_else(|| m["code"].as_str())
        .unwrap_or("");
    let hint = match code {
        "section_sample" => "Check the analytic domain and mesh resolution at this sample.",
        "stream_budget" => "Compare minimum_mib with the permitted budget. Keep the cap unless a change is authorized.",
        "E_VIEWPORT" => "Fit camera or redistribute panels. Keep labels visible.",
        "E_TIME_INFEASIBLE" => "Increase cue slack within the narration bounds.",
        "E_READOUT_DOMAIN" => "Check the mathematical domain at the indicated time.",
        _ if m.get("conflicts_with").is_some() => {
            "Incompatible values on one displayed frame. Check timing before editing geometry."
        }
        _ if m.get("available").is_some() => {
            "Check metric names and expression domains against the supplied measurements."
        }
        _ if m.get("actual").is_some() && m.get("at").is_some() => {
            "Use the displayed frame time for this off-grid check. Keep targets and tolerance fixed."
        }
        _ if m.get("actual").is_some() => "Check motion and units against the fixed expectation.",
        _ if code.contains("OVERLAP") || code.contains("COLLISION") => {
            "Separate the named labels or change panel weights."
        }
        _ => "Edit the failing chapter and retain checks.",
    };
    m["hint"] = json!(hint);
    if let Some(a) = f["entities"].as_array() {
        m["objects"] = json!(a
            .iter()
            .take(4)
            .filter_map(|e| e["math_id"].as_str())
            .map(|v| v.chars().take(80).collect::<String>())
            .collect::<Vec<_>>());
    }
    m
}

fn diagnostics(rows: &[Json], meta: &mut Json) {
    let mut groups = Vec::<Json>::new();
    let mut count = 0;
    let mut blocked = Vec::new();
    for row in rows {
        if let Some(by) = row["blocked_by"].as_array() {
            blocked.push(json!({"id":row["id"],"by":by.iter().take(3).collect::<Vec<_>>()}));
        }
        if row["error"].is_null() {
            continue;
        }
        count += 1;
        let mut item = problem(row);
        let id = item.as_object_mut().unwrap().remove("chapter").unwrap();
        if let Some(group) = groups.iter_mut().find(|g| g["issue"] == item) {
            group["chapters"].as_array_mut().unwrap().push(id);
        } else {
            groups.push(json!({"chapters":[id],"issue":item}));
        }
    }
    if count == 1 && meta.get("issue").is_none() && meta["error"].get("details").is_some() {
        meta["issue"] = groups[0]["issue"].clone();
        meta["issue"]["chapter"] = groups[0]["chapters"][0].clone();
    }
    if count > 1 || !blocked.is_empty() {
        meta["failure_count"] = json!(count);
        meta["groups"] = json!(groups.len());
        groups.truncate(8);
        for g in &mut groups {
            g["chapters"].as_array_mut().unwrap().truncate(12);
        }
        meta["issues"] = json!(groups);
        if !blocked.is_empty() {
            meta["blocked_count"] = json!(blocked.len());
            blocked.truncate(8);
            meta["blocked"] = json!(blocked);
        }
    }
}

fn encoding_summary(s: &Json, meta: &mut Json) {
    if let Some(policy) = s["encoding"].get("adaptive") {
        meta["adaptive"] = json!({"strategy":policy["strategy"],"reason":policy["reason"],"skipped_raster_frames":s["encoding"]["skipped_raster_frames"]});
    }
}

pub(super) fn review_image(dir: &Path, meta: &Json) -> Option<(PathBuf, &'static str)> {
    let mut interval = None;
    for issue in meta["review"].as_array()? {
        let (name, source) = match issue["issue"].as_str() {
            Some("flash") => ("review-flash.png", "decoded_flash"),
            Some("local_difference") if issue["pair"].is_array() => {
                ("review-local.png", "proof_vs_decoded")
            }
            Some("uniform") if issue["image_frames"].is_array() => {
                ("review-uniform.png", "decoded_uniform")
            }
            Some("low_motion") if issue["image_frames"].is_array() => {
                ("review-low_motion.png", "decoded_low_motion")
            }
            _ => continue,
        };
        let file = dir.join(name);
        if file.symlink_metadata().is_ok_and(|m| m.is_file()) {
            if matches!(source, "decoded_flash" | "proof_vs_decoded") {
                return Some((file, source));
            }
            interval.get_or_insert((file, source));
        }
    }
    interval
}
pub fn view(dir: &Path, q: Query, include_image: bool) -> Result<View> {
    // The draft is already committed. A bad preview selection must not force
    // a second submission or hide a successful edit behind a tool error.
    let fallback = q.automatic
        && (q.shots.is_some()
            || q.chapter.is_some()
            || !q.at.is_empty()
            || q.crop.is_some()
            || q.offset > 0);
    let reused_draft = q.reused_draft;
    match view_inner(dir, q, include_image) {
        Err(e) if fallback => {
            let mut v = view_inner(
                dir,
                Query {
                    automatic: true,
                    reused_draft,
                    ..Default::default()
                },
                include_image && !reused_draft,
            )?;
            v.meta["preview_error"] = json!(e.message);
            v.meta["preview_retry"] = json!("keep job_id and correct only the preview selection");
            Ok(v)
        }
        other => other,
    }
}

fn view_inner(dir: &Path, mut q: Query, include_image: bool) -> Result<View> {
    let s = state(dir)?;
    // A finished delivery needs a decision, not a repeat of the draft report.
    // Detailed telemetry remains available through inspect and state.json.
    let decoded = s["status"] == "done" && s["video"].is_string();
    let receipt = decoded
        && q.delivery_summary
        && q.chapter.is_none()
        && q.shots.is_none()
        && q.offset == 0
        && q.at.is_empty()
        && q.crop.is_none();
    let brief = receipt && s["timing_file"].is_null();
    let mut meta = json!({"job_id":s["job_id"],"status":s["status"]});
    for key in [
        "draft_id",
        "phase",
        "completed",
        "frames",
        "total",
        "unverified",
        "warnings",
        "reused",
        "video",
        "bytes",
        "reused_encode",
        "resumed_verification",
        "timing_file",
        "timing_summary",
    ] {
        if brief && matches!(key, "completed" | "total" | "reused") {
            continue;
        }
        if !s[key].is_null() && (key != "reused" || s[key] != 0) {
            meta[if key == "frames" { "total_frames" } else { key }] = s[key].clone();
        }
    }
    if s["status"] == "done" && meta["completed"] == meta["total"] {
        meta.as_object_mut().unwrap().remove("completed");
    }
    if q.reused_draft {
        meta["reused_draft"] = json!(true);
        meta["reused"] = s["total"].clone();
    }
    if let Some(warnings) = s["decoded"].get("review") {
        meta["review"] = warnings.clone();
    }
    if let Some(frames) = s["decoded"].get("frames") {
        meta["decoded_frames"] = frames.clone();
    }
    if !brief {
        if let Some(rate) = s["encoding"]["measured"].get("median_gap_frames") {
            meta["median_gap_frames"] = rate.clone();
        }
        encoding_summary(&s, &mut meta);
        preflight::summary(&s, &mut meta, q.chapter.as_deref());
    }
    if q.automatic && s["status"] == "failed" {
        q = Query {
            automatic: true,
            ..Default::default()
        };
    }
    let targeted = !q.at.is_empty() || q.crop.is_some();
    if let Some(shots) = &q.shots {
        if shots.iter().any(|s| {
            s.chapter.is_empty()
                || s.chapter.len() > 96
                || s.at.len() > 3
                || s.metrics.len() > 8
                || s.metrics.iter().any(|k| k.is_empty() || k.len() > 128)
        }) {
            return Err(err(
                "each shot needs a chapter, up to 3 times and up to 8 short measurement names",
            ));
        }
        let max = if q.file_sheet { FILE_TILES } else { 6 };
        if targeted || q.chapter.is_some() || q.offset > 0 || shots.is_empty() || shots.len() > max
        {
            return Err(err(format!(
                "use 1..{max} shots without chapter, at, crop or offset"
            )));
        }
    }
    if q.at.len() > 3 || q.chapter.is_some() && q.offset > 0 || targeted && q.chapter.is_none() {
        return Err(err(
            "use chapter with up to 3 local times or crop, or page with offset",
        ));
    }
    // Do not parse large pixel grids to return an existing overview.
    let rows = s["chapters"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    meta["action"] = json!(if s["video"].is_string() || s["delivery"] == true {
        "delivery"
    } else {
        "draft"
    });
    if matches!(s["status"].as_str(), Some("queued" | "running")) {
        meta["next"] = json!("inspect with wait_seconds");
    }
    if s["status"] == "interrupted" {
        meta["next"] = json!("resume this stopped job");
    }
    if s["delivery"] != true
        && s["status"] == "done"
        && !q.reused_draft
        && s["reused"].as_u64().unwrap_or(0) > 0
    {
        let changed = rows
            .iter()
            .filter(|r| r["reused"] != true)
            .map(|r| &r["id"])
            .take(8)
            .collect::<Vec<_>>();
        if !changed.is_empty() {
            meta["changed"] = json!(changed);
        }
    }
    let n: usize = rows
        .iter()
        .filter(|r| r["reused"] != true)
        .filter_map(|r| r["verification"]["reused_beats"].as_u64())
        .map(|n| n as usize)
        .sum();
    if n > 0 {
        meta["reused_beats"] = json!(n);
    }
    let repaired = rows
        .iter()
        .filter(|r| r["reused"] != true && !r["verification"]["repair"].is_null())
        .take(6)
        .map(|r| &r["id"])
        .collect::<Vec<_>>();
    if !repaired.is_empty() && !q.reused_draft {
        meta["repaired"] = json!(repaired);
    }
    let consistency = rows
        .iter()
        .filter(|r| r["verification"]["math_scope"] == "consistency_only")
        .map(|r| &r["id"])
        .collect::<Vec<_>>();
    if !consistency.is_empty() {
        meta["consistency_only"] = json!(consistency.iter().take(8).collect::<Vec<_>>());
        meta["consistency_count"] = json!(consistency.len());
    }
    if receipt {
        let needs_review = meta["unverified"] != 0
            || !consistency.is_empty()
            || !meta["warnings"].is_null()
            || !meta["review"].is_null()
            || !meta["decoded_frames"].is_number()
            || meta["decoded_frames"] != meta["total_frames"];
        meta["next"] = json!(if needs_review { "review" } else { "deliver" });
        if meta["unverified"] != 0 {
            meta["unverified_chapters"] = json!(rows
                .iter()
                .filter(|row| row["verification"]["math"] == "unverified")
                .take(8)
                .map(|row| &row["id"])
                .collect::<Vec<_>>());
        }
    }
    let controls = rows
        .iter()
        .filter(|r| r["control"]["caught"] == true)
        .count();
    if controls > 0 {
        meta["controls_caught"] = json!(controls);
    }
    let failure = rows.iter().position(|r| !r["error"].is_null());
    if let Some(i) = failure {
        meta["failed_chapter"] = rows[i]["id"].clone();
        meta["issue"] = problem(&rows[i]);
        diagnostics(rows, &mut meta);
    } else if let Some(e) = s.get("error") {
        meta["issue"] = problem(&json!({"error":e}));
    }
    let unchanged = q.automatic
        && !q.file_sheet
        && s["delivery"] != true
        && s["status"] == "done"
        && s["reused"].is_number()
        && s["reused"] == s["total"]
        && q.chapter.is_none()
        && q.shots.is_none()
        && q.offset == 0
        && s["cuts"].as_array().is_none_or(Vec::is_empty);
    if unchanged
        || (!include_image
            && q.chapter.is_none()
            && q.shots.is_none()
            && q.offset == 0
            && s["status"] == "done"
            && (q.reused_draft || s["video"].is_string()))
        || rows.is_empty()
        || s["status"] == "queued"
        || (s["status"] == "running" && q.chapter.is_none())
    {
        return Ok(View { meta, png: None });
    }
    if let Some(shots) = q.shots.filter(|_| !q.automatic || failure.is_none()) {
        let mode = if q.file_sheet {
            targets::Mode::File
        } else {
            targets::Mode::Batch
        };
        return targets::view(dir, &s, rows, meta, &shots, include_image, mode);
    }
    let index = if let Some(id) = q.chapter.as_deref() {
        match rows.iter().position(|r| r["id"] == id) {
            Some(i) => Some(i),
            None => {
                let p = Project::snapshot(read_json(&dir.join("project.json"))?)?;
                if !p.chapters.iter().any(|c| c.id == id) {
                    return Err(err("unknown chapter"));
                }
                meta["pending"] = json!(id);
                return Ok(View { meta, png: None });
            }
        }
    } else {
        failure.filter(|_| q.offset == 0)
    };
    if let Some(i) = index {
        if !rows[i]["blocked_by"].is_null() {
            meta["blocked_by"] = rows[i]["blocked_by"].clone();
            return Ok(View { meta, png: None });
        }
        if !rows[i]["error"].is_null() {
            if Some(i) != failure {
                meta["issue"] = problem(&rows[i]);
            }
            meta["source"] = json!("failure");
            meta["risk_chapter"] = rows[i]["id"].clone();
            if q.chapter.is_none() && include_image {
                let mut pics = Vec::new();
                let mut height = 0;
                for (j, row) in rows.iter().enumerate() {
                    let path = dir.join(format!("risk-{j}.png"));
                    if row["error"].is_null() || !path.is_file() {
                        continue;
                    }
                    let pic = Pixmap::decode_png(&read_png(&path, false)?).map_err(err)?;
                    if height + pic.height() > 900 {
                        continue;
                    }
                    height += pic.height();
                    pics.push((&row["id"], pic));
                    if pics.len() == 3 {
                        break;
                    }
                }
                if !pics.is_empty() {
                    let width = pics.iter().map(|(_, p)| p.width()).max().unwrap();
                    let mut sheet = Pixmap::new(width, height).unwrap();
                    let mut y = 0;
                    let mut tiles = vec![];
                    for (id, pic) in pics {
                        sheet.draw_pixmap(
                            0,
                            y,
                            pic.as_ref(),
                            &Default::default(),
                            Default::default(),
                            None,
                        );
                        tiles.push(json!({"chapter":id,"top":y,"height":pic.height()}));
                        y += pic.height() as i32;
                    }
                    meta["risk_tiles"] = json!(tiles);
                    return Ok(View {
                        meta,
                        png: Some(sheet.encode_png().map_err(err)?),
                    });
                }
            }
            let f = dir.join(format!("risk-{i}.png"));
            let png = if include_image && f.is_file() {
                Some(read_png(&f, false)?)
            } else {
                None
            };
            return Ok(View { meta, png });
        }
        if let Some(plan) = rows[i]["verification"].get("camera").filter(|_| !targeted) {
            meta["camera"] = plan.clone();
        }
        if targeted {
            let shot = Shot {
                chapter: q.chapter.expect("required for exact previews"),
                at: q.at.into_iter().map(Moment::Seconds).collect(),
                crop: q.crop,
                metrics: Vec::new(),
            };
            return targets::view(
                dir,
                &s,
                rows,
                meta,
                &[shot],
                include_image,
                targets::Mode::Single,
            );
        }
    }
    if q.offset >= rows.len() {
        return Err(err("offset exceeds chapter count"));
    }
    if decoded && index.is_none() && q.offset == 0 {
        if let Some((path, source)) = review_image(dir, &meta) {
            meta["source"] = json!(source);
            return Ok(View {
                meta,
                png: include_image.then(|| read_png(&path, false)).transpose()?,
            });
        }
        if q.delivery_summary {
            return Ok(View { meta, png: None });
        }
    }
    let prefix = if decoded { "decoded" } else { "proof" };
    let mut near = std::collections::BTreeSet::new();
    if !decoded && index.is_none() {
        if let Some(cuts) = s["cuts"].as_array() {
            for pair in cuts {
                for end in [0, 1] {
                    if let Some(id) = pair[end].as_str() {
                        near.insert(id);
                    }
                }
            }
            meta["new_cuts"] = json!(cuts.iter().take(6).collect::<Vec<_>>());
        }
    }
    // Always use the same order, including when a client asks for the next page.
    // Surface a warning or changed cut without requiring an acknowledgement.
    let warnings = s["preflight"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|note| note["chapter"].as_str())
        .collect::<std::collections::BTreeSet<_>>();
    let mut ids = (0..rows.len())
        .filter(|&i| index.is_none_or(|j| i == j) && !rows[i]["frames"].is_null())
        .collect::<Vec<_>>();
    let rank = |i: usize| {
        let row = &rows[i];
        let id = row["id"].as_str().unwrap_or_default();
        let camera = &row["verification"]["camera"];
        let risk = warnings.contains(id)
            || ["probe_risk_samples", "section_risk_samples"]
                .iter()
                .any(|&k| camera[k].as_u64().unwrap_or_default() > 0);
        let priority = row["focus"]["priority"].as_u64().unwrap_or(0);
        let group = match (!decoded && row["reused"] != true, risk, near.contains(id)) {
            (true, true, _) => 0,
            (true, false, _) => 1,
            (_, true, _) => 2,
            (_, _, true) => 3,
            _ => 4,
        };
        (group, std::cmp::Reverse(priority))
    };
    ids.sort_by_key(|&i| rank(i));
    // A single edit need not resend unrelated cached rows. Explicit offsets
    // and targeted reads still reach the entire storyboard.
    let limited =
        !decoded && index.is_none() && q.offset == 0 && ids.first().is_some_and(|&i| rank(i).0 < 4);

    let mut ids = ids.into_iter().skip(q.offset).collect::<Vec<_>>();
    // A requested local sheet can reuse up to 60 cached tiles in one pass.
    // Keep the small inline limit for MCP and avoid paging through old edits.
    let max_rows = if q.file_sheet && !decoded {
        FILE_TILES / 3
    } else {
        3
    };
    let extra = |i: usize| !decoded && rows[i]["focus_frames"].is_array();
    let mut height = 0;
    for (offset, &i) in ids.iter().enumerate() {
        let lines = 1 + usize::from(extra(i));
        if height + lines > max_rows || (limited && rank(i).0 == 4) {
            meta["next_offset"] = json!(q.offset + offset);
            ids.truncate(offset);
            break;
        }
        height += lines;
    }
    {
        if !ids.is_empty() {
            preflight::page(&s, &mut meta, &ids, rows);
            let mut fields = BTreeMap::new();
            for &i in &ids {
                let r = &rows[i];
                if let Some(items) = r["verification"]["repair"].as_object() {
                    fields.insert(
                        r["id"].as_str().unwrap_or_default(),
                        items.keys().take(8).collect::<Vec<_>>(),
                    );
                }
            }
            if !fields.is_empty() {
                meta["repaired_fields"] = json!(fields);
            }
        }
        let focus: Vec<_> = ids
            .iter()
            .filter_map(|&i| {
                let r = &rows[i];
                let reason = r["focus"]["reason"].as_str().unwrap_or("overview");
                let frame = &r["focus"]["frame"];
                let present = ["proof_times", "focus_frames"]
                    .iter()
                    .any(|k| r[*k].as_array().is_some_and(|a| a.contains(frame)));
                // Automatic replies already list every sampled frame on its tile.
                if q.automatic
                    && (reason == "overview"
                        || (present && matches!(reason, "probe" | "camera_fit" | "appearance")))
                {
                    return None;
                }
                Some(json!({"chapter":r["id"],"reason":reason,"frame":frame,"shown":present}))
            })
            .collect();
        if !focus.is_empty() {
            meta["focus"] = Json::Array(focus);
        }
    }
    meta["source"] = json!(prefix);
    meta["fps"] = s["fps"].clone();
    let risks: Vec<_> = ids
        .iter()
        .filter_map(|&i| {
            let row = &rows[i];
            let plan = &row["verification"]["camera"];
            (["probe_risk_samples", "section_risk_samples"]
                .iter()
                .any(|&k| plan[k].as_u64().unwrap_or(0) > 0))
            .then(|| row["id"].clone())
        })
        .collect();
    if !risks.is_empty() {
        meta["review_occlusion"] = json!(risks);
    }
    if !decoded {
        let targets = ids
            .iter()
            .filter_map(|&i| rows[i]["verification"].get("zoom"))
            .collect::<Vec<_>>();
        if !targets.is_empty() {
            meta["zoom"] = json!(targets);
        }
    }
    meta["tiles"] = json!(ids
        .iter()
        .map(|&i| {
            let mut tile = json!({"chapter":rows[i]["id"],"frames":rows[i]["proof_times"]});
            if q.chapter.is_some() {
                tile["timing"] = rows[i]["timing"].clone();
            }
            if !rows[i]["verification"]["label_at"].is_null() {
                tile["label_at"] = rows[i]["verification"]["label_at"].clone();
            }
            if extra(i) {
                tile["focus_frames"] = rows[i]["focus_frames"].clone();
            }
            tile
        })
        .collect::<Vec<_>>());
    if !include_image || ids.is_empty() {
        return Ok(View { meta, png: None });
    }
    let strip = |i: usize| -> Result<Vec<u8>> {
        let bytes = read_png(&dir.join(format!("{prefix}-{i}.png")), true)?;
        let expected: u32 = if extra(i) { 450 } else { 225 };
        if bytes[20..24] != expected.to_be_bytes() {
            return Err(err("preview row mismatch"));
        }
        Ok(bytes)
    };
    // Fill one unused row with the highest-priority detail. Preserve explicit
    // requests and all outstanding warnings if a redraw cannot be performed.
    let mut detail = None;
    if height < max_rows && !decoded && q.chapter.is_none() {
        let top = height as u32 * media::H;
        if let Some(target) = meta["zoom"].get(0).cloned() {
            let query = Query {
                chapter: target["chapter"].as_str().map(str::to_owned),
                at: serde_json::from_value(target["at"].clone()).map_err(err)?,
                crop: Some(serde_json::from_value(target["crop"].clone()).map_err(err)?),
                ..Default::default()
            };
            if let Ok(View {
                png: Some(bytes), ..
            }) = view(dir, query, true)
            {
                detail = Some(Pixmap::decode_png(&bytes).map_err(err)?);
                meta["zoom"][0]["included_at_y"] = json!(top);
            }
        } else if q.automatic && !q.reused_draft {
            detail = supplement(dir, &s, rows, &mut meta, top);
        }
    }
    let png = if ids.len() == 1 && detail.is_none() {
        strip(ids[0])?
    } else {
        let top = media::H * height as u32;
        let mut sheet = Pixmap::new(
            3 * media::W,
            top + detail.as_ref().map_or(0, Pixmap::height),
        )
        .ok_or_else(|| err("invalid sheet"))?;
        let mut offset = 0;
        for &i in &ids {
            let pic = Pixmap::decode_png(&strip(i)?).map_err(err)?;
            let end = offset + pic.data().len();
            sheet.data_mut()[offset..end].copy_from_slice(pic.data());
            offset = end;
        }
        if let Some(pic) = detail {
            sheet.draw_pixmap(
                0,
                top as i32,
                pic.as_ref(),
                &Default::default(),
                Default::default(),
                None,
            );
        }
        sheet.encode_png().map_err(err)?
    };
    Ok(View {
        meta,
        png: Some(png),
    })
}

// Resolve one bounded batch, without a recursive overview or a second job.
// Use the same delivery-resolution painter and grouping as explicit shots.
fn supplement(
    dir: &Path,
    state: &Json,
    rows: &[Json],
    meta: &mut Json,
    top: u32,
) -> Option<Pixmap> {
    let notes = meta.get("preflight")?.as_array()?;
    let mut shots = Vec::new();
    let mut indices = Vec::new();
    let mut free = 3;
    for (i, n) in notes.iter().enumerate() {
        if !matches!(
            n["code"].as_str(),
            Some("label_outside_strip" | "unshown_focus")
        ) {
            continue;
        }
        let at: Vec<Moment> = serde_json::from_value(n["at"].clone()).ok()?;
        if at.is_empty()
            || at.len() > free
            || n["count"].as_u64().is_some_and(|k| k > at.len() as u64)
        {
            continue;
        }
        free -= at.len();
        shots.push(Shot {
            chapter: n["chapter"].as_str()?.into(),
            at,
            crop: None,
            metrics: vec![],
        });
        indices.push(i);
    }
    if shots.is_empty() {
        return None;
    }
    let view = targets::view(
        dir,
        state,
        rows,
        json!({}),
        &shots,
        true,
        targets::Mode::Supplement,
    )
    .ok()?;
    let tile = Pixmap::decode_png(&view.png?).ok()?;
    if tile.height() > media::H || tile.width() > 3 * media::W {
        return None;
    }
    let mut tiles = view.meta["tiles"].clone();
    for tile in tiles.as_array_mut()? {
        tile["rect"][1] = json!(top);
    }
    for i in indices {
        meta["preflight"][i]["included_at_y"] = json!(top);
    }
    meta["supplement"] = tiles;
    Some(tile)
}

pub fn cli(opts: Options) -> Result<bool> {
    let dir = opts.directory.canonicalize().map_err(err)?;
    show(&dir, opts.selection, false, None)?;
    Ok(true)
}

pub(super) fn show(
    dir: &Path,
    opts: Selection,
    reused_draft: bool,
    default_output: Option<PathBuf>,
) -> Result<()> {
    let file_sheet = opts.output.is_some();
    let mut shots = opts.shots.map(|x| x.0);
    if file_sheet
        && shots
            .as_ref()
            .is_some_and(|s| s.iter().any(|r| r.at.len() > 3))
    {
        let mut groups = Vec::new();
        for mut r in shots.take().unwrap() {
            if groups.len() >= FILE_TILES
                || r.at.len() > FILE_TILES
                || r.metrics.len() > 8
                || r.metrics.iter().any(|k| k.len() > 128)
                || r.chapter.len() > 96
            {
                return Err(err(format!(
                    "check names and metrics, file sheets accept up to {FILE_TILES} tiles"
                )));
            }
            if r.at.len() <= 3 {
                groups.push(r);
                continue;
            }
            let times = std::mem::take(&mut r.at);
            groups.extend(times.chunks(3).map(|t| Shot {
                at: t.to_vec(),
                ..r.clone()
            }));
        }
        shots = Some(groups);
    }
    let crop = opts.crop;
    let skip = reused_draft
        && shots.is_none()
        && opts.chapter.is_none()
        && opts.offset == 0
        && opts.output.is_none();
    let q = Query {
        automatic: opts.automatic,
        file_sheet,
        shots,
        chapter: opts.chapter,
        at: opts.at,
        crop,
        offset: opts.offset,
        reused_draft,
        ..Default::default()
    };
    let output = opts.output.or(default_output);
    let mut result = view(dir, q, output.is_some() && !skip)?;
    result.meta["directory"] = json!(dir);
    if let (Some(path), Some(png)) = (output, result.png) {
        if !path.extension().is_some_and(|x| x == "png") {
            return Err(err("expected .png output"));
        }
        if path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .canonicalize()
            .is_ok_and(|d| d == dir)
        {
            return Err(err("write previews outside the immutable job"));
        }
        save(&path, &png)?;
        result.meta["image"] = json!(path);
    }
    println!("{}", result.meta);
    Ok(())
}
