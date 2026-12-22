use super::*;
mod compact;
use crate::project::{self, Project};
pub(super) use compact::Compact;
use serde_json::Value as Json;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Build {
    /// Guide topic author. Example {plot:"x^2",sweep:[0,2],expect:4}.
    project: Option<Json>,
    /// Reuse saved project.
    job_id: Option<String>,
    /// Inline DSL.
    source: Option<String>,
    /// Rooted .noema or .noema.json.
    path: Option<PathBuf>,
    /// Plan object or true for sibling .plan.json.
    plan: Option<Json>,
    /// Rooted .plan.json.
    plan_path: Option<PathBuf>,
    video: Option<bool>,
    width: Option<u32>,
    fps: Option<u32>,
    auto_repair: Option<bool>,
    detail: Option<Detail>,
}
#[derive(Deserialize, schemars::JsonSchema, Clone, Copy, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
enum Detail {
    #[default]
    Minimal,
    #[serde(skip)]
    Compact,
    Diagnostic,
    Review,
    Full,
}
#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Patch {
    job_id: String,
    /// Default lesson.
    chapter: Option<String>,
    /// Map chapter ids to fields or [[find,replace],...].
    changes: Option<Json>,
    /// Entire chapter, same id.
    replacement: Option<Json>,
    /// Fields for sketch or component.
    set: Option<Json>,
    find: Option<String>,
    replace: Option<String>,
    video: Option<bool>,
    background: Option<bool>,
    detail: Option<Detail>,
}
#[derive(Deserialize, schemars::JsonSchema, Default)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
enum Action {
    #[default]
    Read,
    Cancel,
    Resume,
    List,
}
#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Status {
    /// Required unless listing.
    job_id: Option<String>,
    action: Option<Action>,
    /// Focus on checks or error.
    chapter: Option<String>,
    /// Up to 120 s.
    wait_seconds: Option<u32>,
    detail: Option<Detail>,
}
#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Review {
    job_id: String,
    /// One chapter strip.
    chapter: Option<String>,
    /// 12 per page.
    offset: Option<usize>,
    detail: Option<Detail>,
}
fn root(local: &Local) -> EngineResult<&Path> {
    local
        .output
        .first()
        .map(|v| v.as_path())
        .ok_or_else(|| invalid("Production requires --output-dir"))
}
fn input(local: &Local, b: Build, background: bool) -> EngineResult<Project> {
    if b.plan_path.is_some() && b.plan.is_some() {
        return Err(invalid("use plan or plan_path"));
    }
    let is_manifest = b
        .path
        .as_ref()
        .is_some_and(|a| a.to_string_lossy().ends_with(".noema.json"));
    let mut v = if let Some(id) = b.job_id {
        if b.source.is_some()
            || b.project.is_some()
            || b.path.is_some()
            || b.plan.is_some()
            || b.plan_path.is_some()
        {
            return Err(invalid("job_id is an alternative to project/source/path"));
        }
        project::read_json(&project::job(root(local)?, &id)?.join("project.json"))?
    } else if b.project.is_some() || is_manifest {
        if b.source.is_some()
            || b.plan.is_some()
            || b.plan_path.is_some()
            || b.path.is_some() && b.project.is_some()
        {
            return Err(invalid("Use a project or one DSL source, not both"));
        }
        if let Some(v) = b.project {
            v
        } else {
            let base = local
                .root
                .as_ref()
                .ok_or_else(|| invalid("path input disabled"))?;
            let p = base
                .join(b.path.unwrap())
                .canonicalize()
                .map_err(io_error)?;
            if !p.starts_with(base) || !p.to_string_lossy().ends_with(".noema.json") {
                return Err(invalid("project path outside root or wrong extension"));
            }
            project::read_json(&p)?
        }
    } else {
        let sibling = if b.plan == Some(Json::Bool(true)) {
            Some(project::author::sibling(b.path.as_deref())?)
        } else {
            None
        };
        let source = local.source(Compile {
            source: b.source,
            path: b.path,
            patch: None,
            brief: None,
            mode: None,
        })?;
        let mut c = json!({"id":"lesson","source":source});
        if let Some(path) = b.plan_path.or(sibling) {
            c["plan_path"] = json!(path)
        } else if let Some(plan) = b.plan {
            c["plan"] = plan
        }
        json!({"chapters":[c]})
    };
    if !v.is_object() {
        return Err(invalid("project must be an object"));
    }
    if let Some(a) = b.video.or(if background { Some(true) } else { None }) {
        v["video"] = json!(a)
    }
    if let Some(a) = b.width {
        v["width"] = json!(a)
    }
    if let Some(a) = b.fps {
        v["fps"] = json!(a)
    }
    if let Some(a) = b.auto_repair {
        v["auto_repair"] = json!(a)
    }
    Project::resolve(v, local.root.as_deref())
}
fn launch(dir: &Path) -> EngineResult<()> {
    let mut cmd = Command::new(std::env::current_exe().map_err(io_error)?);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd
        .arg("project-run")
        .arg(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(io_error)?;
    // Reap if the MCP process stays up; the worker has its own process group and no stdio dependency.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
fn brief(s: &Json, level: Detail) -> Json {
    if level == Detail::Full {
        return s.clone();
    }
    let mut v = json!({});
    for field in [
        "job_id",
        "status",
        "completed",
        "total",
        "frames",
        "unverified",
        "reused",
        "reused_video",
        "video",
        "error",
    ] {
        if !s[field].is_null() {
            v[field] = s[field].clone()
        }
    }
    if let Some(msg) = v["error"]["message"].as_str() {
        let m: String = msg.chars().take(320).collect();
        v["error"]["message"] = json!(m);
    }
    if let Some(ch) = s["chapters"]
        .as_array()
        .and_then(|a| a.iter().find(|c| !c["error"].is_null()))
    {
        v["failed_chapter"] = ch["id"].clone()
    }
    if v["error"].to_string().len() > 1800 {
        let e = &v["error"];
        let hint = if level == Detail::Compact {
            "inspect full=true"
        } else {
            "status detail=full"
        };
        v["error"] =
            json!({"message":e["message"],"code":e["code"],"line":e["line"],"details":hint});
    }
    if let Some(arr) = s["chapters"].as_array() {
        let repairs = arr
            .iter()
            .filter(|c| !c["verification"]["repair"].is_null())
            .count();
        if repairs > 0 {
            v["repaired"] = json!(repairs)
        }
    }
    if let Some(warnings) = s["warnings"].as_array().filter(|a| !a.is_empty()) {
        v["warnings"] = json!(warnings)
    }
    if matches!(level, Detail::Compact | Detail::Minimal) {
        if let Some(error) = v.get_mut("error").and_then(Json::as_object_mut) {
            error.retain(|_, x| {
                !x.is_null()
                    && !x.as_array().is_some_and(Vec::is_empty)
                    && !x.as_object().is_some_and(serde_json::Map::is_empty)
            });
        }
        if v["status"] == "done" {
            let fields = v.as_object_mut().unwrap();
            fields.remove("completed");
            if s["total"] == 1 {
                fields.remove("total");
            }
            if level == Detail::Compact && s["reused"] == 0 {
                fields.remove("reused");
            }
        }
        return v;
    }
    if level != Detail::Minimal {
        for field in ["directory", "elapsed_ms", "decoded", "fps", "active"] {
            if !s[field].is_null() {
                v[field] = s[field].clone()
            }
        }
        if let Some(arr) = s["chapters"].as_array() {
            v["repairs"] = json!(arr
                .iter()
                .filter(|c| !c["verification"]["repair"].is_null())
                .take(4)
                .map(|a| &a["id"])
                .collect::<Vec<_>>());
            v["failures"] = json!(arr
                .iter()
                .filter(|c| !c["error"].is_null())
                .take(4)
                .map(|a| &a["id"])
                .collect::<Vec<_>>());
        }
    }
    v
}
fn response(d: &Path, level: Detail, offset: usize, chapter: Option<&str>) -> EngineResult<Reply> {
    let s = project::state(d)?;
    let mut v = brief(&s, level);
    let mut image = None;
    if level == Detail::Review || chapter.is_some() {
        let p = Project::parse(project::read_json(&d.join("project.json"))?)?;
        let start = if let Some(name) = chapter {
            p.chapters
                .iter()
                .position(|c| c.id == name)
                .ok_or_else(|| invalid("unknown chapter"))?
        } else {
            offset
        };
        if start >= p.chapters.len() {
            return Err(invalid("offset exceeds chapter count"));
        }
        if chapter.is_some() || s["status"] == "failed" {
            let last = if chapter.is_some() {
                start + 1
            } else {
                p.chapters.len()
            };
            for i in start..last {
                let path = d.join(format!("risk-{i}.png"));
                if !s["chapters"][i]["error"].is_null()
                    && path
                        .symlink_metadata()
                        .is_ok_and(|m| m.is_file() && m.len() < 6000000)
                {
                    v["risk_chapter"] = json!(p.chapters[i].id);
                    let mut reply = Reply::structured_error(v);
                    reply.content.push(ContentBlock::image(
                        STANDARD.encode(fs::read(path).map_err(io_error)?),
                        "image/png",
                    ));
                    return Ok(reply);
                }
            }
        }
        let end = (start + if chapter.is_some() { 1 } else { 12 }).min(p.chapters.len());
        let columns = 3;
        let rows = if chapter.is_some() {
            1
        } else {
            (end - start).div_ceil(3)
        };
        let mut sheet = tiny_skia::Pixmap::new(columns * 400, 225 * rows as u32).unwrap();
        let mut names = vec![];
        let mut any = false;
        for i in start..end {
            let mut key = format!("proof-{i}.png");
            let is_final = s["status"] == "done" && p.video;
            if is_final {
                key = format!("decoded-{i}.png")
            }
            let f = d.join(&key);
            let mut entry = json!({"id":p.chapters[i].id,"available":false});
            if f.symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= 4_000_000)
            {
                let mut pic = tiny_skia::Pixmap::load_png(f).map_err(|e| invalid(e.to_string()))?;
                if chapter.is_none() {
                    let times = s["chapters"][i]["proof_times"].as_array();
                    let mid = s["chapters"][i]["frames"].as_u64().unwrap_or(0) / 2;
                    let k = times
                        .and_then(|ts| ts.iter().position(|a| a.as_u64() == Some(mid)))
                        .unwrap_or(0);
                    pic = pic
                        .clone_rect(
                            tiny_skia::IntRect::from_xywh(400 * k as i32, 0, 400, 225).unwrap(),
                        )
                        .ok_or_else(|| invalid("invalid preview"))?;
                }
                let j = (i - start) as i32;
                sheet.draw_pixmap(
                    (j % 3) * 400,
                    (j / 3) * 225,
                    pic.as_ref(),
                    &Default::default(),
                    Default::default(),
                    None,
                );
                entry["available"] = json!(true);
                entry["decoded"] = json!(is_final);
                any = true;
                if chapter.is_some() {
                    entry["frames"] = s["chapters"][i]["proof_times"].clone();
                }
            }
            names.push(entry)
        }
        v["tiles"] = json!(names);
        if end < p.chapters.len() {
            v["next_offset"] = json!(end)
        }
        if any {
            image = Some(sheet.encode_png().map_err(|e| invalid(e.to_string()))?)
        }
    }
    let mut result = if s["status"] == "failed" {
        Reply::structured_error(v)
    } else {
        Reply::structured(v)
    };
    if let Some(img) = image {
        result
            .content
            .push(ContentBlock::image(STANDARD.encode(img), "image/png"))
    }
    Ok(result)
}
fn start(
    local: &Local,
    p: Project,
    parent: Option<&Path>,
    background: bool,
    detail: Detail,
) -> EngineResult<Reply> {
    if local.binary_stamp != binary_stamp() {
        return Err(invalid(
            "Noema executable changed, reconnect MCP before creating a new job",
        ));
    }
    let dir = project::create(root(local)?, &p)?;
    if let Some(old) = parent {
        project::inherit(old, &dir, &p)?
    }
    if background {
        launch(&dir)?;
    } else {
        project::run(&dir)?;
    }
    response(&dir, detail, 0, None)
}
pub(super) fn build(local: &Local, b: Build, bg: bool) -> EngineResult<Reply> {
    let detail = b.detail.unwrap_or_default();
    let parent = b
        .job_id
        .as_deref()
        .map(|id| project::job(root(local)?, id))
        .transpose()?;
    start(local, input(local, b, bg)?, parent.as_deref(), bg, detail)
}
pub(super) fn patch(local: &Local, b: Patch) -> EngineResult<Reply> {
    let dir = project::job(root(local)?, &b.job_id)?;
    let mut raw = project::read_json(&dir.join("project.json"))?;
    let chapters = raw["chapters"]
        .as_array_mut()
        .ok_or_else(|| invalid("invalid project snapshot"))?;
    let edit = |id: &str, change: Json, chapters: &mut [Json]| -> EngineResult<()> {
        let item = chapters
            .iter_mut()
            .find(|c| c["id"] == id)
            .ok_or_else(|| invalid(format!("unknown chapter {id}")))?;
        project::author::apply(item, change).map_err(|e| invalid(format!("{id}: {}", e.message)))
    };
    // All operations modify a private copy. Only start() below creates a
    // child, after resolving every edit and validating the complete manifest.
    match (b.changes, b.replacement, b.find, b.replace, b.set) {
        (Some(Json::Object(edits)), None, None, None, None)
            if b.chapter.is_none() && !edits.is_empty() =>
        {
            for (id, change) in edits {
                edit(&id, change, chapters)?
            }
        }
        (None, None, None, None, Some(change)) => {
            edit(b.chapter.as_deref().unwrap_or("lesson"), change, chapters)?
        }
        (None, None, Some(find), Some(replace), None) => edit(
            b.chapter.as_deref().unwrap_or("lesson"),
            json!([[find, replace]]),
            chapters,
        )?,
        (None, Some(new), None, None, None) => {
            let id = b.chapter.as_deref().unwrap_or("lesson");
            if new["id"] != id {
                return Err(invalid("replacement must keep chapter id"));
            }
            let item = chapters
                .iter_mut()
                .find(|c| c["id"] == id)
                .ok_or_else(|| invalid("unknown chapter"))?;
            *item = new;
        }
        _ => {
            return Err(invalid(
                "use changes alone or one chapter with set, replacement or find and replace",
            ))
        }
    }
    if let Some(v) = b.video {
        raw["video"] = json!(v)
    }
    start(
        local,
        Project::resolve(raw, local.root.as_deref())?,
        Some(&dir),
        b.background.unwrap_or(false),
        b.detail.unwrap_or_default(),
    )
}
pub(super) fn review(local: &Local, b: Review) -> EngineResult<Reply> {
    let d = project::job(root(local)?, &b.job_id)?;
    response(
        &d,
        b.detail.unwrap_or(Detail::Review),
        b.offset.unwrap_or(0),
        b.chapter.as_deref(),
    )
}
/// Focused reads never trigger a render or deserialize full evidence traces.
fn chapter_brief(dir: &Path, id: &str) -> EngineResult<Reply> {
    let state = project::state(dir)?;
    let item = state["chapters"]
        .as_array()
        .and_then(|list| list.iter().find(|r| r["id"] == id));
    let mut chapter = json!({"id":id});
    if let Some(row) = item {
        for key in ["frames", "duration", "reused", "reused_video"] {
            if !row[key].is_null() && row[key] != false {
                chapter[key] = row[key].clone()
            }
        }
        let verification = &row["verification"];
        for key in ["math", "layout", "samples", "repair"] {
            if !verification[key].is_null() {
                chapter[key] = verification[key].clone()
            }
        }
        if let Some(checks) = verification["checks"].as_array() {
            chapter["checks"] = json!(checks.len());
        }
        if !row["error"].is_null() {
            chapter["error"] =
                brief(&json!({"error":row["error"]}), Detail::Minimal)["error"].clone();
        }
    } else {
        let project = project::read_json(&dir.join("project.json"))?;
        if !project["chapters"]
            .as_array()
            .is_some_and(|v| v.iter().any(|c| c["id"] == id))
        {
            return Err(invalid("unknown chapter"));
        }
        chapter["checked"] = json!(false);
    }
    let mut output = json!({"status":state["status"],"chapter":chapter});
    for key in ["unverified", "warnings"] {
        if !state[key].is_null() {
            output[key] = state[key].clone()
        }
    }
    if state["status"] == "failed" {
        let summary = brief(&state, Detail::Minimal);
        if summary["failed_chapter"] != id {
            output["failed_chapter"] = summary["failed_chapter"].clone();
            output["error"] = summary["error"].clone();
        }
        Ok(Reply::structured_error(output))
    } else {
        Ok(Reply::structured(output))
    }
}
pub(super) fn status(local: &Local, b: Status) -> EngineResult<Reply> {
    let root = root(local)?;
    let action = b.action.unwrap_or_default();
    if b.chapter.is_some()
        && (!matches!(action, Action::Read)
            || matches!(
                b.detail,
                Some(Detail::Full | Detail::Review | Detail::Diagnostic)
            ))
    {
        return Err(invalid("chapter selects a brief read only"));
    }
    if matches!(action, Action::List) {
        let mut recent = fs::read_dir(root)
            .map_err(io_error)?
            .flatten()
            .filter_map(|entry| {
                let id = entry.file_name().into_string().ok()?;
                let dir = project::job(root, &id).ok()?;
                let time = dir
                    .join("state.json")
                    .symlink_metadata()
                    .ok()?
                    .modified()
                    .ok()?;
                Some((time, dir))
            })
            .collect::<Vec<_>>();
        recent.sort_unstable_by(|a, b| b.cmp(a));
        let jobs=recent.into_iter().take(5).filter_map(|(_,d)|project::state(&d).ok()).map(|s|json!({"job_id":s["job_id"],"status":s["status"],"completed":s["completed"],"total":s["total"]})).collect::<Vec<_>>();
        return Ok(Reply::structured(json!({"jobs":jobs})));
    }
    let dir = project::job(
        root,
        b.job_id
            .as_deref()
            .ok_or_else(|| invalid("job_id required"))?,
    )?;
    match action {
        Action::List => unreachable!(),
        Action::Read => (),
        Action::Cancel => {
            if matches!(
                project::state(&dir)?["status"].as_str(),
                Some("running" | "queued")
            ) {
                if let Err(e) = fs::File::create_new(dir.join("cancel")) {
                    if e.kind() != io::ErrorKind::AlreadyExists {
                        return Err(io_error(e));
                    }
                }
            }
        }
        Action::Resume => {
            let lock = project::lock(&dir).or_else(|e| {
                if matches!(
                    project::state(&dir)?["status"].as_str(),
                    Some("failed" | "cancelled" | "done")
                ) {
                    std::thread::sleep(Duration::from_millis(20));
                    project::lock(&dir)
                } else {
                    Err(e)
                }
            })?;
            let mut s = project::read_json(&dir.join("state.json"))?;
            if s["status"] != "done" {
                if dir.join("cancel").exists() {
                    fs::remove_file(dir.join("cancel")).map_err(io_error)?
                }
                s = json!({"status":"queued","completed":0,"total":s["total"]});
                project::store(&dir, "state.json", &s)?;
                drop(lock);
                launch(&dir)?;
            }
        }
    }
    let limit = Duration::from_secs(b.wait_seconds.unwrap_or(0).min(120) as u64);
    let start = Instant::now();
    while start.elapsed() < limit
        && matches!(
            project::state(&dir)?["status"].as_str(),
            Some("queued" | "running")
        )
    {
        std::thread::sleep(Duration::from_millis(150))
    }
    if let Some(id) = b.chapter {
        return chapter_brief(&dir, &id);
    }
    response(&dir, b.detail.unwrap_or_default(), 0, None)
}
pub(super) async fn blocking(f: impl FnOnce() -> EngineResult<Reply> + Send + 'static) -> Reply {
    match tokio::task::spawn_blocking(f).await {
        Ok(Ok(reply)) => reply,
        Ok(Err(e)) => Reply::structured_error(json!(e)),
        Err(e) => Reply::structured_error(json!(invalid(e.to_string()))),
    }
}
