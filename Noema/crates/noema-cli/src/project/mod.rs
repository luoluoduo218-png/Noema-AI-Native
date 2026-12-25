//! Persistent production jobs. A job owns an immutable, self-contained manifest.
//! Rooted references are resolved before dispatch. Workers never open author paths.
mod adaptive;
pub mod author;
mod autofix;
mod checks;
mod components;
mod controls;
pub mod delivery;
mod progress;
use progress::{interrupted, progress};
pub use progress::{queue, stopped, working};
mod focus;
mod layers;
mod media;
pub mod native;
mod preflight;
pub mod preview;
pub mod recipe;
mod repair;
pub mod revision;
mod schema;
pub fn guard(dir: &Path, name: &str) -> Result<fs::File> {
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(name))
        .map_err(err)?;
    lock.lock().map_err(err)?;
    Ok(lock)
}
mod sketch;
mod source;
use crate::save;
use components::{Component, Native};
use noema_ir::{Diagnostic, FrameClock, ResolvedScene, Result};
use noema_render::{CpuRenderer, RendererBackend};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::Instant,
};
fn err(e: impl ToString) -> Diagnostic {
    Diagnostic::error("E_PROJECT", "Project", e.to_string())
}
fn width() -> u32 {
    1920
}
fn fps() -> u32 {
    30
}
fn seconds() -> f64 {
    5.
}
fn enabled() -> bool {
    true
}
fn one() -> usize {
    1
}
#[derive(Deserialize, Serialize, Clone, Copy, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Encoder {
    H264,
    #[default]
    Adaptive,
    Hardware,
}
impl Encoder {
    fn profile(self) -> noema_render::VideoProfile {
        match self {
            Self::H264 | Self::Adaptive => noema_render::VideoProfile::H264,
            Self::Hardware => noema_render::VideoProfile::H264Hardware,
        }
    }
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Project {
    #[serde(skip)]
    recipe: Option<Json>,
    #[serde(skip)]
    adjustments: BTreeMap<String, Json>,
    #[serde(default = "width")]
    pub width: u32,
    #[serde(default = "fps")]
    pub fps: u32,
    #[serde(default)]
    pub encoder: Encoder,
    #[serde(default = "enabled")]
    pub auto_repair: bool,
    #[serde(default)]
    pub require_evidence: bool,
    #[serde(default = "one")]
    pub workers: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_budget_mib: Option<usize>,
    #[serde(default)]
    pub accent: Option<[u8; 3]>,
    pub chapters: Vec<Chapter>,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Chapter {
    pub id: String,
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sketch: Option<Json>,
    pub component: Option<Component>,
    /// A callback linked into a local Rust project. Never a command or path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    custom: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    params: Option<Json>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    depends_on: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scratch_mib: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    focus: Vec<f64>,
    #[serde(skip)]
    dependency_key: String,
    #[serde(default = "seconds")]
    seconds: f64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    caption: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    pub plan: Option<Json>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    contrast: Option<Json>,
    #[serde(default)]
    checks: Vec<Probe>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    invariants: Vec<(String, f64, f64)>,
}
#[derive(Deserialize, Serialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
struct Probe {
    at: f64,
    metric: String,
    value: f64,
    tolerance: f64,
}
impl Project {
    /// Resolve author files just once. Workers only receive immutable copies.
    pub fn resolve(mut input: Json, root: Option<&Path>) -> Result<Self> {
        author::single(&mut input);
        recipe::diagnose(&input)?;
        let style = recipe::templates(&mut input)?;
        let mut total = 0;
        let root = root.map(Path::canonicalize).transpose().map_err(err)?;
        let rooted = |value: &Json, suffix: &str| -> Result<PathBuf> {
            let base = root.as_deref().ok_or_else(|| err("path input disabled"))?;
            let file = base
                .join(value.as_str().ok_or_else(|| err("invalid path"))?)
                .canonicalize()
                .map_err(err)?;
            if !file.starts_with(base)
                || !file.to_string_lossy().ends_with(suffix)
                || !file.is_file()
            {
                return Err(err(format!("expected {suffix} under root")));
            }
            Ok(file)
        };
        if let Some(chapters) = input.get_mut("chapters").and_then(|x| x.as_array_mut()) {
            for i in 0..chapters.len() {
                let (earlier, rest) = chapters.split_at_mut(i);
                let c = &mut rest[0];
                author::expand(c, earlier, &mut total)?;
                // Apply defaults once, after resolving templates, variants and shorthand.
                if (c["component"].is_object() || c["custom"].is_string())
                    && c.get("seconds").is_none()
                {
                    if let Some(d) = style.get("seconds") {
                        c["seconds"] = d.clone();
                    }
                }
                if c["component"]["kind"] == "parametric" && c["component"].get("camera").is_none()
                {
                    c["component"]["camera"] = style
                        .get("camera")
                        .cloned()
                        .unwrap_or_else(|| json!("auto"));
                }
                if c["plan"] == true {
                    if c.get("plan_path").is_some() {
                        return Err(err("use plan or plan_path"));
                    }
                    let path = author::sibling(c["path"].as_str().map(Path::new))?;
                    c.as_object_mut().unwrap().remove("plan");
                    c["plan_path"] = json!(path);
                }
                if let Some(path) = c.as_object_mut().and_then(|v| v.remove("plan_path")) {
                    if c.get("plan").is_some() {
                        return Err(err("use plan or plan_path"));
                    }
                    let file = rooted(&path, ".plan.json")?;
                    total += file.metadata().map_err(err)?.len() as usize;
                    if total > 32 * 1024 * 1024 {
                        return Err(err("expanded project too large"));
                    }
                    let plan = read_json(&file)?;
                    if !plan.is_object() {
                        return Err(err("expected a verification plan object in .plan.json"));
                    }
                    c["plan"] = plan;
                }
                if let Some(path) = c
                    .get_mut("component")
                    .and_then(|v| v.as_object_mut())
                    .and_then(|o| o.remove("png"))
                {
                    let a = &mut c["component"];
                    if a["kind"] != "image" || a.get("pixels").is_some() || a.get("grid").is_some()
                    {
                        return Err(err("png replaces grid and pixels for image"));
                    }
                    let file = rooted(&path, ".png")?;
                    if file.metadata().map_err(err)?.len() > 8 * 1024 * 1024 {
                        return Err(err("image exceeds 8 MiB"));
                    }
                    let bytes = fs::read(file).map_err(err)?;
                    if bytes.len() < 24 || bytes[16..20] != bytes[20..24] {
                        return Err(err("expected square PNG"));
                    }
                    let n = u32::from_be_bytes(bytes[16..20].try_into().unwrap()) as usize;
                    if !n.is_power_of_two() || !(2..=1024).contains(&n) {
                        return Err(err("expected dyadic PNG 2..1024"));
                    }
                    total += n * n * 23;
                    if total > 32 * 1024 * 1024 {
                        return Err(err("expanded project too large"));
                    }
                    let pix = tiny_skia::Pixmap::decode_png(&bytes).map_err(err)?;
                    let gray = pix
                        .data()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|p| {
                            (0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64)
                                / 255.
                        })
                        .collect::<Vec<_>>();
                    a["pixels"] = json!(gray);
                    a["grid"] = json!(n);
                }
                if let Some(path) = c.as_object_mut().and_then(|v| v.remove("path")) {
                    if c.get("source").is_some() {
                        return Err(err("use path or source, not both"));
                    }
                    let file = rooted(&path, ".noema")?;
                    let mut text = String::new();
                    fs::File::open(file)
                        .map_err(err)?
                        .take(1048577)
                        .read_to_string(&mut text)
                        .map_err(err)?;
                    total += text.len();
                    if text.len() > 1048576 || total > 32 * 1024 * 1024 {
                        return Err(err("chapter or project too large"));
                    }
                    c["source"] = json!(text)
                }
            }
        }
        let mut edits = BTreeMap::new();
        let recipe = recipe::bind(&mut input, &mut edits)?;
        let mut p = Self::parse(input)?;
        p.recipe = recipe;
        p.adjustments = edits;
        Ok(p)
    }

    pub fn parse(input: Json) -> Result<Self> {
        let p = Self::snapshot(input)?;
        for name in p.chapters.iter().filter_map(|c| c.custom.as_deref()) {
            native::lookup(name)?;
        }
        Ok(p)
    }

    // An old chapter may refer to a callback removed from this build. Read its
    // evidence without opening a frame program or requiring it to be linked.
    fn snapshot(input: Json) -> Result<Self> {
        let mut p = preflight::parse(input)?;
        // Resolve direct and transitive input dependencies once, in chapter order.
        // A reference always names an earlier chapter, so cycles are impossible.
        if p.chapters
            .iter()
            .any(|c| !c.depends_on.is_empty() || c.custom.is_some())
        {
            let mut keys = BTreeMap::new();
            for c in &mut p.chapters {
                let mut h = blake3::Hasher::new();
                // Focus selects inspection frames only. It is not an input to
                // callbacks or downstream chapters. Keep all model evidence bound.
                if let Some(name) = &c.custom {
                    serde_json::to_writer(
                        &mut h,
                        &(
                            &c.id,
                            name,
                            &c.params,
                            c.seconds,
                            &c.title,
                            &c.caption,
                            &c.label,
                            &c.depends_on,
                        ),
                    )
                    .map_err(err)?;
                    if let Some(shared) = native::engine() {
                        h.update(shared.as_bytes());
                    }
                    if let Some(key) = native::key(name) {
                        h.update(key.as_bytes());
                    }
                } else {
                    serde_json::to_writer(
                        &mut h,
                        &(
                            &c.id,
                            &c.source,
                            &c.sketch,
                            &c.plan,
                            &c.component,
                            &c.checks,
                            &c.invariants,
                            c.seconds,
                            &c.depends_on,
                            &c.contrast,
                        ),
                    )
                    .map_err(err)?;
                }
                for id in &c.depends_on {
                    let key: &String = keys.get(id).ok_or_else(|| {
                        err(format!("{} depends on missing or later chapter {id}", c.id))
                    })?;
                    h.update(key.as_bytes());
                }
                let key = h.finalize().to_hex().to_string();
                if c.custom.is_some() || !c.depends_on.is_empty() {
                    c.dependency_key = key.clone();
                }
                keys.insert(c.id.clone(), key);
            }
        }
        Ok(p)
    }
    pub fn height(&self) -> u32 {
        (self.width as f64 * 9. / 32.).round() as u32 * 2
    }
}
pub fn read_json(file: &Path) -> Result<Json> {
    let m = file.symlink_metadata().map_err(err)?;
    if !m.is_file() || m.len() > 32 * 1024 * 1024 {
        return Err(err("expected regular project file <=32 MiB"));
    }
    serde_json::from_slice(&fs::read(file).map_err(err)?).map_err(err)
}
pub fn store(dir: &Path, key: &str, v: &impl Serialize) -> Result<()> {
    save(&dir.join(key), &serde_json::to_vec(v).map_err(err)?)
}
fn create(root: &Path, project: &Project) -> Result<PathBuf> {
    fn snapshot(dir: &Path, name: &str, data: &impl Serialize) -> Result<()> {
        let bytes = serde_json::to_vec(data).map_err(err)?;
        if bytes.len() > 32 << 20 {
            return Err(err(format!("{name} exceeds 32 MiB")));
        }
        save(&dir.join(name), &bytes)
    }
    let tmp = tempfile::Builder::new()
        .prefix("noema-job-")
        .rand_bytes(18)
        .tempdir_in(root)
        .map_err(err)?;
    snapshot(tmp.path(), "project.json", project)?;
    if !project.adjustments.is_empty() {
        store(tmp.path(), "adjustments.json", &project.adjustments)?;
    }
    if let Some(recipe) = &project.recipe {
        snapshot(tmp.path(), "recipe.json", recipe)?;
    }
    queue(tmp.path(), project.chapters.len())?;
    fs::File::create_new(tmp.path().join("worker.lock")).map_err(err)?;
    Ok(tmp.keep())
}
pub fn job(root: &Path, id: &str) -> Result<PathBuf> {
    if !id
        .strip_prefix("noema-job-")
        .is_some_and(|s| s.len() == 18 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return Err(err("invalid job_id"));
    }
    let d = root.join(id);
    if !d.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err(err("unknown job_id"));
    }
    Ok(d)
}
pub fn lock(dir: &Path) -> Result<fs::File> {
    let p = dir.join("worker.lock");
    if !p.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(err("bad lock"));
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(p)
        .map_err(err)?;
    file.try_lock().map_err(|_| err("job running"))?;
    Ok(file)
}
pub fn state(dir: &Path) -> Result<Json> {
    let mut s = read_json(&dir.join("state.json"))?;
    if s["status"] == "running" {
        if let Ok(v) = read_json(&dir.join("progress.json")) {
            if v["status"] == "running" {
                for key in ["phase", "active", "completed", "total"] {
                    if !v[key].is_null() {
                        s[key] = v[key].clone();
                    }
                }
            }
        }
    }
    if interrupted(dir, &s) {
        s["status"] = json!("interrupted")
    }
    s["job_id"] = json!(dir.file_name().and_then(|v| v.to_str()));
    s["directory"] = json!(dir);
    Ok(s)
}
fn cancelled(dir: &Path) -> bool {
    dir.join("cancel").exists()
}
fn final_state(dir: &Path, mut info: Json, r: Result<()>) -> Result<bool> {
    info.as_object_mut().unwrap().remove("active");
    let ok = r.is_ok();
    if let Err(e) = r {
        info["status"] = json!(if cancelled(dir) {
            "cancelled"
        } else {
            "failed"
        });
        info["error"] = json!(e);
    } else {
        info["status"] = json!("done")
    }
    store(dir, "state.json", &info)?;
    progress(dir, &info)?;
    Ok(ok)
}
pub fn run(dir: &Path) -> Result<bool> {
    let _lock = lock(dir)?;
    let old = read_json(&dir.join("state.json"))?;
    if old["status"] == "done" {
        return Ok(true);
    }
    let mut info = json!({"status":"running","completed":0,"reused":0});
    if let Ok(cuts) = read_json(&dir.join("cuts.json")) {
        info["cuts"] = cuts;
    }
    info["phase"] = json!("checking");
    store(dir, "state.json", &info)?;
    progress(dir, &info)?;
    let t = Instant::now();
    let r = execute(dir, &mut info);
    if r.is_ok() {
        info.as_object_mut().unwrap().remove("phase");
    }
    info["elapsed_ms"] = json!(t.elapsed().as_millis());
    final_state(dir, info, r)
}
enum Program {
    Lesson(Box<ResolvedScene>, CpuRenderer),
    Native(Native),
    Custom(native::Shot),
}
impl Program {
    fn scratch_bytes(&self, height: u32) -> usize {
        match self {
            Self::Native(n) => n.scratch_bytes(height),
            Self::Custom(s) => s.scratch,
            Self::Lesson(..) => 0,
        }
    }
    fn frame(
        &self,
        t: f64,
        duration: f64,
        w: u32,
        h: u32,
        pixels: &mut [u8],
    ) -> Result<BTreeMap<String, f64>> {
        match self {
            Self::Lesson(ir, cpu) => {
                cpu.render_frame(&noema_ir::eval(ir, t), w, h, pixels)
                    .map_err(err)?;
                Ok(BTreeMap::new())
            }
            Self::Native(native) => native.render(t / duration, w, h, pixels).map_err(err),
            Self::Custom(shot) => shot.paint(t, w, h, pixels),
        }
    }
}
fn prepare(
    p: &Project,
    c: &Chapter,
    dir: &Path,
    index: usize,
    cached: &mut layers::Layer,
) -> Result<(Program, f64, Json)> {
    let detail = |v: &Json| store(dir, &format!("report-{index}.json"), v);
    let generated = c.sketch.as_ref().map(sketch::expand).transpose()?;
    if let Some((source, plan)) = &generated {
        save(
            &dir.join(format!("source-{index}.noema")),
            source.as_bytes(),
        )?;
        store(dir, &format!("plan-{index}.plan.json"), plan)?;
    }
    if let Some(src) = c
        .source
        .as_ref()
        .or_else(|| generated.as_ref().map(|(src, _)| src))
    {
        let (scene, mut ir, mut repair) = source::lesson(p, src)?;
        if (ir.viewport[0] / ir.viewport[1] - 16. / 9.).abs() > 0.001 {
            return Err(err("project requires 16:9 chapters"));
        }
        let plan = c
            .plan
            .clone()
            .or_else(|| generated.map(|(_, plan)| plan))
            .map(serde_json::from_value::<noema_checker::evidence::Plan>)
            .transpose()
            .map_err(err)?;
        let evidence = |ir: &ResolvedScene| {
            plan.as_ref()
                .map(|a| noema_checker::evidence::evaluate(ir, a, p.fps))
                .transpose()
        };
        let mut layout = repair::BeatChecks::new(c, dir, index, &ir);
        let mut report = layout.check(&ir)?;
        let mut accepted_evidence = None;
        if p.auto_repair && !report.passed() {
            if let Some((accepted, check, patches)) =
                repair::fit(&scene, &ir, &report, &mut layout, |candidate| {
                    if let Ok(ev) = evidence(candidate) {
                        if ev.as_ref().is_none_or(|e| e.passed) {
                            accepted_evidence = Some(ev);
                            return true;
                        }
                    }
                    false
                })?
            {
                let changes = repair.get_or_insert_with(|| json!({}));
                changes["panels"] = json!(patches);
                ir = accepted;
                report = check;
            }
        }
        let reused_beats = layout.persist(dir, index);
        let ev = match accepted_evidence {
            Some(v) => v,
            None => evidence(&ir)?,
        };
        let passed = report.passed() && ev.as_ref().is_none_or(|e| e.passed);
        detail(&json!({"layout":report,"evidence":ev,"repair":repair,"hash":ir.content_hash}))?;
        if !passed {
            let mut risks = report
                .hard_errors
                .iter()
                .take(3)
                .map(|f| (f.time, Some(f.region)))
                .collect::<Vec<_>>();
            if risks.is_empty() {
                if let Some(ev) = &ev {
                    risks.extend(
                        ev.results
                            .iter()
                            .filter_map(|r| r["first_failure"]["time"].as_f64().map(|t| (t, None)))
                            .take(3),
                    )
                }
            }
            let mut failure = checks::lesson_error(c, &report, ev.as_ref());
            if !risks.is_empty() {
                if let Err(e) =
                    crate::contact::evidence(&ir, &risks, &dir.join(format!("risk-{index}.png")))
                {
                    failure
                        .metrics
                        .insert("preview_error".into(), json!(e.message));
                }
            }
            return Err(failure);
        }
        let mut meta = json!({"layout":"passed","reused_beats":reused_beats,"repair":repair,"math":if ev.is_some(){"passed"}else{"unverified"},"samples":report.checked_times,"layout_metrics":report.layout_metrics});
        if c.sketch.as_ref().is_some_and(|s| !s["expect"].is_number()) {
            meta["math_scope"] = json!("consistency_only");
        }
        let duration = ir.duration;
        let cpu = CpuRenderer::new(&ir);
        Ok((Program::Lesson(Box::new(ir), cpu), duration, meta))
    } else {
        if c.component.is_some() && cached.probes.is_none() {
            checks::compatible(p, c)?;
        }
        let mut program = source::component(p, c)?;
        if let Program::Custom(shot) = &mut program {
            shot.expected = std::mem::take(&mut cached.sample_values);
            shot.intervals = std::mem::take(&mut cached.intervals);
        }
        let checks::Observations { probes, failure } =
            if let Some(probes) = cached.probes.take().filter(|_| c.component.is_some()) {
                checks::Observations {
                    probes,
                    failure: None,
                }
            } else {
                checks::verify(p, c, &mut program)?
            };
        if let Some((mut failure, frame)) = failure {
            detail(&json!({"checks":probes}))?;
            let clock = FrameClock::new(c.seconds, p.fps).map_err(err)?;
            // A broken drawing must not hide the numerical diagnosis.
            if let Err(e) = media::thumbnail(&program, clock, frame, c.seconds).and_then(|pixels| {
                noema_render::save_png(
                    &pixels,
                    media::W,
                    media::H,
                    &dir.join(format!("risk-{index}.png")),
                )
                .map_err(err)
            }) {
                failure
                    .metrics
                    .insert("preview_error".into(), json!(e.message));
            }
            return Err(failure);
        }
        let mut meta = json!({"math":if probes.is_empty(){"unverified"}else{"passed"},"layout":if c.custom.is_some(){"manual_review"}else{"safe_lanes"},"checks":probes});
        if let Program::Native(n) = &program {
            let clock = FrameClock::new(c.seconds, p.fps).map_err(err)?;
            if let Some(frame) = n.label_frame(c.seconds, clock).map_err(err)? {
                meta["label_frame"] = json!(frame);
            }
            if !n.repair.is_null() {
                meta["repair"] = n.repair.clone();
            }
            let aliases = meta["checks"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|v| v.get("resolved_metric").is_some())
                .count();
            if aliases > 0 {
                meta["repair"]["metric_aliases"] = json!(aliases);
            }
            {
                let notes = n.review(c.seconds, clock, p.width);
                if !notes.is_empty() {
                    meta["review"] = Json::Array(notes);
                }
            }
            if let Some(plan) = n.camera_plan() {
                meta["camera"] = plan;
            }
        }
        detail(&meta)?;
        Ok((program, c.seconds, meta))
    }
}

pub fn digest(path: &Path) -> Result<String> {
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(err("expected regular artifact"));
    }
    Ok(blake3::Hasher::new()
        .update_reader(fs::File::open(path).map_err(err)?)
        .map_err(err)?
        .finalize()
        .to_hex()
        .to_string())
}
fn files(i: usize, ch: &Chapter) -> Vec<String> {
    let mut v = vec![format!("report-{i}.json"), format!("proof-{i}.png")];
    if ch.sketch.is_some() {
        v.extend([format!("source-{i}.noema"), format!("plan-{i}.plan.json")]);
    }
    v
}
fn link_or_copy(src: &Path, dest: &Path) -> Result<()> {
    if fs::hard_link(src, dest).is_err() {
        fs::copy(src, dest).map_err(err)?;
    }
    Ok(())
}
fn inherit_from(from: &Path, to: &Path, p: &Project, prev: &Project) -> Result<()> {
    if p.width != prev.width
        || p.fps != prev.fps
        || p.accent != prev.accent
        || p.require_evidence != prev.require_evidence
        || p.auto_repair != prev.auto_repair
    {
        return Ok(());
    }
    // Edits to order alone change the cut, even when both pictures are cached.
    {
        let cuts = |film: &Project| {
            film.chapters
                .windows(2)
                .map(|w| (w[0].id.clone(), w[1].id.clone()))
                .collect::<std::collections::BTreeSet<_>>()
        };
        let old = cuts(prev);
        let new = cuts(p);
        let mut added = new.difference(&old).collect::<Vec<_>>();
        // Revisit a cut when a previously shown endpoint changes visually.
        // A different sampling request by itself cannot alter either endpoint.
        let mut changed = std::collections::BTreeSet::new();
        if !new.is_empty() {
            let visual = |c: &Chapter| -> Result<_> {
                let mut h = blake3::Hasher::new();
                serde_json::to_writer(
                    &mut h,
                    &(
                        &c.source,
                        &c.sketch,
                        &c.component,
                        &c.custom,
                        &c.params,
                        c.seconds,
                        &c.title,
                        &c.caption,
                        &c.label,
                        &c.plan,
                        &c.dependency_key,
                    ),
                )
                .map_err(err)?;
                Ok(h.finalize())
            };
            for c in &p.chapters {
                if let Some((j, old)) = prev.chapters.iter().enumerate().find(|(_, v)| v.id == c.id)
                {
                    // Re-parsing an older native snapshot resolves the currently
                    // linked callback. Its stored key is the historical evidence.
                    let changed_module = if old.custom.is_some() || !old.depends_on.is_empty() {
                        let key = cache_key(prev, j)?;
                        !read_json(&from.join(format!("cache-{j}.json")))
                            .is_ok_and(|r| r["key"] == key)
                    } else {
                        false
                    };
                    if changed_module || visual(old)? != visual(c)? {
                        changed.insert(c.id.as_str());
                    }
                }
            }
        }
        added.extend(
            new.intersection(&old)
                .filter(|(a, b)| changed.contains(a.as_str()) || changed.contains(b.as_str())),
        );
        if !added.is_empty() {
            store(to, "cuts.json", &added)?;
        }
    }
    // Logical IDs survive insertions and reordering. A cache key and every
    // referenced artifact are still checked by chapter() before reuse.
    for (i, ch) in p.chapters.iter().enumerate() {
        let Some(j) = prev.chapters.iter().position(|old| old.id == ch.id) else {
            continue;
        };
        if ch.depends_on.is_empty() && (ch.source.is_some() || ch.sketch.is_some()) {
            let src = from.join(format!("beats-{j}.json"));
            if src
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= 8 << 20)
            {
                let dest = to.join(format!("beats-{i}.json"));
                let _ = link_or_copy(&src, &dest);
            }
        }
        let Ok(mut record) = read_json(&from.join(format!("cache-{j}.json"))) else {
            continue;
        };
        if record["key"] != cache_key(p, i)? {
            // Fall back to a fresh calculation on a stale optional layer.
            let _ = layers::write(from, to, prev, p, j, i, &record);
            continue;
        }
        if !layers::valid(&record) {
            continue;
        }
        let mut entries = BTreeMap::new();
        for (src, dst) in files(j, ch).into_iter().zip(files(i, ch)) {
            let path = from.join(&src);
            if path.symlink_metadata().is_ok_and(|m| m.is_file()) {
                let dest = to.join(&dst);
                link_or_copy(&path, &dest)?;
                entries.insert(dst, record["files"][&src].clone());
            }
        }
        record["files"] = json!(entries);
        store(to, &format!("cache-{i}.json"), &record)?;
    }
    Ok(())
}
/// Documentation, MCP schemas and command routing do not change rendered pixels.
pub fn engine_id() -> &'static str {
    native::engine().unwrap_or(env!("NOEMA_ENGINE_ID"))
}

fn cache_key(p: &Project, i: usize) -> Result<String> {
    chapter_key(p, i, native::build())
}

// Only a read-only preview of a built-in may use a recorded native build.
// The local library fingerprint and all transitive inputs are still required.
fn chapter_key(p: &Project, i: usize, build: Option<&str>) -> Result<String> {
    revision::hash(&(
        env!("NOEMA_ENGINE_ID"),
        build,
        &p.chapters[i],
        &p.chapters[i].dependency_key,
        p.width,
        p.fps,
        p.accent,
        p.auto_repair,
        p.require_evidence,
    ))
}

fn cached_result(dir: &Path, p: &Project, i: usize) -> Result<Json> {
    let record = read_json(&dir.join(format!("cache-{i}.json")))?;
    let ch = &p.chapters[i];
    if record["key"] != cache_key(p, i)?
        || !layers::valid(&record)
        || record["result"]["id"] != ch.id
        || files(i, ch)
            .iter()
            .any(|name| !digest(&dir.join(name)).is_ok_and(|hash| record["files"][name] == hash))
    {
        return Err(err(format!("{} changed, refresh the draft", ch.id)));
    }
    Ok(record)
}

fn chapter(p: &Project, i: usize, dir: &Path, delivery: bool) -> Result<Json> {
    let ch = &p.chapters[i];
    let cache_key = || cache_key(p, i);
    let record = format!("cache-{i}.json");
    match cached_result(dir, p, i) {
        Ok(mut verified) => {
            let mut meta = verified["result"].take();
            meta["reused"] = json!(true);
            return Ok(meta);
        }
        Err(e) if delivery => return Err(e),
        Err(_) => {}
    }
    if p.require_evidence
        && ch.plan.is_none()
        && ch.sketch.is_none()
        && ch.checks.is_empty()
        && ch.invariants.is_empty()
    {
        return Err(err("chapter lacks required plan/checks"));
    }
    let mut layer = if ch.component.is_some() || ch.custom.is_some() {
        layers::load(dir, p, i).unwrap_or_default()
    } else {
        layers::Layer::default()
    };
    let reused_measurements = layer.probes.as_ref().map_or(0, Vec::len);
    let reused_control = layer.control.is_some();
    let (mut program, duration, mut meta) = prepare(p, ch, dir, i, &mut layer)?;
    let control = if let Some(control) = layer.control {
        Some(control)
    } else {
        ch.contrast
            .as_ref()
            .map(|v| controls::check(p, ch, v))
            .transpose()?
    };
    let clock = FrameClock::new(duration, p.fps).map_err(err)?;
    if clock.frames > 216000 {
        return Err(err("chapter exceeds 216000 frames"));
    }
    for (j, &at) in ch.focus.iter().enumerate() {
        if clock.sample_at(at).is_some() {
            continue;
        }
        let last = clock.frames - 1;
        if p.auto_repair && at == duration {
            // The terminal instant isn't a sample. The final frame is
            // already mandatory. This never applies to numerical evidence.
            meta["repair"]["focus_end"] = json!(last);
        } else {
            return Err(err(format!(
                "focus[{j}] at {at}s outside [0,{duration}). Last sample at {}s",
                clock.time(last).unwrap()
            )));
        }
    }
    let (choice, extra, thumb, content, reused_tiles) = loop {
        let samples = match &mut program {
            Program::Custom(shot) => shot
                .planned
                .take()
                .ok_or_else(|| err("missing custom sample plan"))?,
            _ => focus::plan(p, ch, &program, clock, &mut meta),
        };
        let sampled = (|| {
            if let Program::Native(native) = &program {
                native
                    .check_sweep(clock, duration, &samples.main)
                    .map_err(|(frame, reason)| {
                        let mut e = checks::at_frame(err(reason), clock, frame);
                        e.metrics.get_mut("first_failure").unwrap()["code"] =
                            json!("section_sample");
                        e
                    })?;
            }
            // Six authored samples can all fall outside the fade-in.
            // Keep those samples and audit one visible label without a new strip.
            if !meta["label_at"].is_null() {
                if let Some(k) = meta["label_frame"].as_u64() {
                    media::thumbnail(&program, clock, k as usize, duration)
                        .map_err(|e| checks::at_frame(e, clock, k as usize))?;
                }
            }
            media::proof(
                dir,
                i,
                &program,
                clock,
                duration,
                &samples,
                layer.strip.as_ref(),
            )
        })();
        match sampled {
            Ok((content, tiles)) => {
                break (samples.pick, samples.extra, samples.main, content, tiles)
            }
            Err(mut failure) => {
                if !Native::section_drift(&failure.message) {
                    return Err(failure);
                }
                let Some(sample) = failure.metrics.get_mut("first_failure") else {
                    return Err(failure);
                };
                sample["code"] = json!("section_sample");
                let Some(frame) = sample["frame"].as_u64() else {
                    return Err(failure);
                };
                let (Program::Native(n), Some(c)) = (&mut program, ch.component.as_ref()) else {
                    return Err(failure);
                };
                if !p.auto_repair
                    || !meta["repair"]["section_mesh"].is_null()
                    || n.repair_section(c, clock.time(frame as usize).unwrap() / duration)
                        .is_err()
                {
                    return Err(failure);
                }
                layer.strip = None;
                // Measurements remain analytic. Require identical evidence before
                // attempting the ordinary sweep and proof one final time.
                if let Some(plan) = n.camera_plan() {
                    meta["camera"] = plan;
                }
                let observations = checks::verify(p, ch, &mut program)?;
                if observations.failure.is_some()
                    || meta["checks"] != Json::Array(observations.probes)
                {
                    return Err(failure);
                }
                meta["repair"]["section_mesh"] = json!({"frame":frame});
            }
        }
    };
    if !extra.is_empty() && !ch.focus.is_empty() {
        meta["repair"]["focus_added"] = json!(extra.len());
    }
    if let Program::Native(model) = &program {
        if !extra.is_empty()
            || !meta["repair"]["section_mesh"].is_null()
            || !meta["repair"]["focus_end"].is_null()
        {
            if let Some(plan) = model.mesh_plan() {
                meta["mesh_plan"] = plan;
            }
            store(dir, &format!("report-{i}.json"), &meta)?;
            meta.as_object_mut().unwrap().remove("mesh_plan");
        }
    }
    // Capture the accepted program after layout and mesh repair. Focus and
    // evidence are inputs to verification, not the built-in frame function.
    let visual = match &program {
        Program::Lesson(ir, _) => ir.content_hash.clone(),
        Program::Native(n) => {
            let mut h = blake3::Hasher::new();
            serde_json::to_writer(
                &mut h,
                &(
                    &ch.component,
                    &ch.title,
                    &ch.caption,
                    &ch.label,
                    &n.repair["text_fit"],
                    &n.repair["section_mesh"],
                    n.mesh_plan(),
                ),
            )
            .map_err(err)?;
            h.finalize().to_hex().to_string()
        }
        // The callback can observe exactly the Frame fields and linked code.
        // Global dimensions, frame rate and engine are bound by the stream key.
        Program::Custom(_) => ch.dependency_key.clone(),
    };
    let mut hashes = BTreeMap::new();
    for name in files(i, ch) {
        hashes.insert(name.clone(), digest(&dir.join(name))?);
    }
    let mut result = json!({"id":ch.id,"visual":visual,"frames":clock.frames,"duration":duration,"proof_times":thumb,"content":content,"verification":meta,"reused":false});
    if !extra.is_empty() {
        result["focus_frames"] = json!(extra);
    }
    if let Program::Custom(shot) = &program {
        if !shot.expected.is_empty()
            && shot
                .expected
                .values()
                .all(|v| v.len() <= 64 && v.keys().all(|k| k.len() <= 96))
        {
            result["sample_values"] = json!(shot.expected);
            if !shot.intervals.is_empty() {
                result["intervals"] = json!(shot.intervals);
            }
        }
    }
    if reused_measurements > 0 {
        result["reused_measurements"] = json!(reused_measurements);
    }
    if reused_control {
        result["reused_control"] = json!(true);
    }
    if reused_tiles > 0 {
        result["reused_tiles"] = json!(reused_tiles);
    }
    if let Some(control) = control {
        result["control"] = control;
    }
    let motion = match &ch.component {
        Some(Component::Parametric(p)) => duration * p.travel.unwrap_or(1.),
        _ if ch.sketch.is_some() => duration - 1.,
        _ => duration,
    };
    result["timing"] = json!({"motion":motion,"hold":duration-motion,"frames":clock.frames,"last":clock.time(clock.frames-1)});
    result["scratch_bytes"] = json!(program.scratch_bytes(p.height()));
    result["min_stream_mib"] = json!(noema_render::StreamConfig::minimum_mib(
        p.width,
        p.height(),
        program.scratch_bytes(p.height())
    )
    .map_err(err)?);
    if let Some(pick) = choice {
        result["focus"] = json!(pick);
    }
    if let Program::Lesson(ir, _) = &program {
        result["holds"] = json!(noema_render::hold_ranges(ir, clock));
    }
    store(
        dir,
        &record,
        &json!({"key":cache_key()?,"files":hashes,"result_hash":layers::result_hash(&result)?,"result":result}),
    )?;
    Ok(result)
}
fn execute(dir: &Path, info: &mut Json) -> Result<()> {
    let p = Project::parse(read_json(&dir.join("project.json"))?)?;
    // Input provenance belongs to this recipe, not a cached frame program.
    let edits = dir.join("adjustments.json");
    let edits = if edits.exists() {
        read_json(&edits)?
    } else {
        Json::Null
    };
    let n = p.chapters.len();
    let delivery = dir.join("delivery.json").exists();
    info["delivery"] = json!(delivery);
    if delivery {
        info["draft_id"] = read_json(&dir.join("delivery.json"))?["draft"].take();
    }
    info["total"] = json!(n);
    info["fps"] = json!(p.fps);

    info["chapters"] = json!(vec![Json::Null; n]);
    store(dir, "state.json", info)?;
    let mut frames = 0u64;
    let mut missing = 0;
    let mut reused = 0;
    let mut done = 0usize;
    // Check independent drafts even after a failed shot. Never start a
    // consumer in the same batch as one of its declared inputs.
    let mut failures = std::collections::BTreeSet::<&str>::new();
    let mut error = None;
    let mut start = 0;
    while start < n {
        if cancelled(dir) {
            return Err(err("cancelled"));
        }
        let mut batch = Vec::<usize>::new();
        while start < n && batch.len() < p.workers {
            let c = &p.chapters[start];
            if !delivery
                && c.depends_on
                    .iter()
                    .any(|id| batch.iter().any(|&j| p.chapters[j].id == *id))
            {
                break;
            }
            if !delivery && c.depends_on.iter().any(|id| failures.contains(id.as_str())) {
                let deps = c
                    .depends_on
                    .iter()
                    .filter(|id| failures.contains(id.as_str()))
                    .collect::<Vec<_>>();
                info["chapters"][start] = json!({"id":c.id,"blocked_by":deps});
                failures.insert(&c.id);
            } else {
                batch.push(start);
            }
            start += 1;
        }
        if batch.is_empty() {
            continue;
        }
        info["active"] = json!(batch.iter().map(|&j| &p.chapters[j].id).collect::<Vec<_>>());
        progress(dir, info)?;
        std::thread::scope(|scope| -> Result<()> {
            let (tx, rx) = std::sync::mpsc::channel();
            for i in batch {
                let tx = tx.clone();
                let p = &p;

                std::thread::Builder::new()
                    .stack_size(12 * 1024 * 1024)
                    .spawn_scoped(scope, move || {
                        let r = std::panic::catch_unwind(|| chapter(p, i, dir, delivery))
                            .unwrap_or_else(|_| Err(err("chapter panicked")));
                        let _ = tx.send((i, r));
                    })
                    .map_err(err)?;
            }
            drop(tx);
            for (i, r) in rx {
                match r {
                    Ok(mut v) => {
                        if let Some(log) = edits.get(&p.chapters[i].id) {
                            v["verification"]["repair"]["inputs"] = log.clone();
                        }
                        frames += v["frames"]
                            .as_u64()
                            .ok_or_else(|| err("invalid frame cache"))?;
                        if v["verification"]["math"] == "unverified" {
                            missing += 1
                        }
                        if v["reused"] == true {
                            reused += 1
                        }
                        done += 1;
                        // Probes stay in the hashed chapter report and cache.
                        // Polling and ordinary previews need only their count.
                        if let Some(checks) = v["verification"]
                            .as_object_mut()
                            .and_then(|m| m.remove("checks"))
                        {
                            v["verification"]["check_count"] =
                                json!(checks.as_array().map_or(0, Vec::len));
                        }
                        v.as_object_mut().unwrap().remove("sample_values");
                        v.as_object_mut().unwrap().remove("intervals");
                        info["chapters"][i] = v;
                        info["completed"] = json!(done);
                        info["reused"] = json!(reused);
                    }
                    Err(e) => {
                        info["chapters"][i] = json!({"id":p.chapters[i].id,"error":e});
                        failures.insert(&p.chapters[i].id);
                        if error.as_ref().is_none_or(|(j, _)| i < *j) {
                            error = Some((i, e));
                        }
                    }
                }
                progress(dir, info)?;
                if n <= 8 || done.is_multiple_of(8) || done == n || error.is_some() {
                    store(dir, "state.json", info)?;
                }
            }
            Ok(())
        })?;
        if delivery && error.is_some() {
            break;
        }
    }
    let admission = preflight::review(&p, info);
    if let Some((_, e)) = error {
        info["blocked"] = json!(info["chapters"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| !r["blocked_by"].is_null())
            .count());
        info["failed"] = json!(info["chapters"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| !r["error"].is_null())
            .count());
        return Err(e);
    }
    if cancelled(dir) {
        return Err(err("cancelled"));
    }
    admission?;
    info.as_object_mut().unwrap().remove("active");
    info["engine"] = json!(engine_id());
    if let Some(build) = native::build() {
        info["native_build"] = json!(build);
    }
    info["unverified"] = json!(missing);
    info["frames"] = json!(frames);
    info["fps"] = json!(p.fps);
    if delivery {
        info["phase"] = json!("encoding");
        store(dir, "state.json", info)?;
        progress(dir, info)?;
        let decoded = media::deliver(dir, &p, info, frames)?;
        info.as_object_mut().unwrap().remove("phase");
        let measured = noema_render::movie_stats(&dir.join("movie.mp4"), frames as usize, p.fps)
            .map_err(err)?;
        info["bytes"] = measured["bytes"].clone();
        info["encoding"]["measured"] = measured;
        let mut warnings: Vec<_> = decoded["review"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| match row["issue"].as_str()? {
                "flash" => Some("review_flash"),
                "uniform" => Some("review_uniform_frames"),
                "low_motion" => Some("review_low_motion"),
                _ => None,
            })
            .collect();
        if frames >= p.fps as u64 * 4
            && info["encoding"]["measured"]["median_gap_frames"]
                .as_f64()
                .is_some_and(|gap| gap < p.fps as f64)
        {
            warnings.push("frequent_sync_frames");
        }
        if !warnings.is_empty() {
            info["warnings"] = json!(warnings)
        }

        info["video"] = json!(dir.join("movie.mp4"));
        info["decoded"] = json!(decoded);
    }
    Ok(())
}

#[cfg(test)]
mod revision_tests {
    use super::*;

    #[test]
    fn transitive_rechecks_leave_unrelated_chapters_reusable() {
        let mut input = json!({"chapters":[
            {"id":"base","plot":"x^2"},
            {"id":"detail","kind":"rotation","turns":1,"depends_on":["base"]},
            {"id":"recap","source":"snapshot","depends_on":["detail"]},
            {"id":"other","plot":"x"}
        ]});
        let before = Project::resolve(input.clone(), None).unwrap();
        input["chapters"][0]["plot"] = json!("x^3");
        let after = Project::resolve(input.clone(), None).unwrap();
        for i in 0..3 {
            assert_ne!(
                cache_key(&before, i).unwrap(),
                cache_key(&after, i).unwrap()
            );
        }
        assert_eq!(
            cache_key(&before, 3).unwrap(),
            cache_key(&after, 3).unwrap()
        );
        input["chapters"][0]["depends_on"] = json!(["recap"]);
        assert!(Project::resolve(input, None).is_err());
    }

    #[test]
    fn custom_sample_reuse_requires_the_same_visual_inputs_and_verified_bytes() {
        let snapshot = |gain, focus| {
            Project::snapshot(json!({"chapters":[{
                "id":"a","custom":"draw","params":{"gain":gain},"focus":[focus]
            }]}))
            .unwrap()
        };
        let old = snapshot(2, 1);
        let revised = snapshot(2, 2);
        let changed = snapshot(3, 2);
        let root = tempfile::tempdir().unwrap();
        let a = create(root.path(), &old).unwrap();
        let b = create(root.path(), &revised).unwrap();
        let c = create(root.path(), &changed).unwrap();
        let proof = a.join("proof-0.png");
        let report = a.join("report-0.json");
        tiny_skia::Pixmap::new(1200, 225)
            .unwrap()
            .save_png(&proof)
            .unwrap();
        save(&report, b"{}").unwrap();
        let result = json!({"id":"a","proof_times":[0,30,149],"sample_values":{"0":{"x":0.25}}});
        store(&a,"cache-0.json",&json!({"key":cache_key(&old,0).unwrap(),
            "files":{"report-0.json":digest(&report).unwrap(),"proof-0.png":digest(&proof).unwrap()},
            "result_hash":layers::result_hash(&result).unwrap(),"result":result})).unwrap();
        inherit_from(&a, &b, &revised, &old).unwrap();
        let reused = layers::load(&b, &revised, 0).unwrap();
        assert_eq!(reused.sample_values[&0]["x"], 0.25);
        assert!(reused.probes.is_none());
        assert!(reused.strip.unwrap().tile(60).is_none());
        inherit_from(&a, &c, &changed, &old).unwrap();
        assert!(layers::load(&c, &changed, 0).is_none());
        save(&b.join("tiles-0.png"), b"bad").unwrap();
        let invalid = layers::load(&b, &revised, 0).unwrap();
        assert!(invalid.strip.is_none() && invalid.sample_values.is_empty());
    }

    #[test]
    fn insertion_reindexes_artifacts_and_keeps_original_key() {
        let base =
            Project::resolve(json!({"chapters":[{"id":"stable","source":"input"}]}), None).unwrap();
        let next = Project::resolve(
            json!({"chapters":[
                {"id":"intro","source":"other"},
                {"id":"stable","source":"input"},
                {"id":"later","source":"related","depends_on":["stable"]}
            ]}),
            None,
        )
        .unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let old = create(tmp.path(), &base).unwrap();
        let new = create(tmp.path(), &next).unwrap();
        let mut hashes = json!({});
        for name in files(0, &base.chapters[0]) {
            let file = old.join(&name);
            save(&file, name.as_bytes()).unwrap();
            hashes[name] = json!(digest(&file).unwrap());
        }
        store(
            &old,
            "cache-0.json",
            &json!({"key":cache_key(&base,0).unwrap(),"files":hashes,"result":null,"result_hash":layers::result_hash(&Json::Null).unwrap()}),
        )
        .unwrap();
        inherit_from(&old, &new, &next, &base).unwrap();
        let record = read_json(&new.join("cache-1.json")).unwrap();
        assert_eq!(record["key"], cache_key(&next, 1).unwrap());
        for name in files(1, &next.chapters[1]) {
            assert_eq!(record["files"][&name], digest(&new.join(name)).unwrap());
        }
        assert!(!new.join("cache-0.json").exists());
    }

    #[test]
    fn manifests_cannot_load_local_code() {
        let project = json!({"chapters":[{"id":"one","custom":"intro"}]});
        assert!(Project::resolve(project, None).is_err());
    }
}
