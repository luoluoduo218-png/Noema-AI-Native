//! Persistent production jobs. A job owns an immutable, self-contained manifest.
//! Rooted references are resolved before dispatch. Workers never open author paths.
pub(crate) mod author;
mod clips;
mod components;
mod media;
mod repair;
mod sketch;
use crate::{fail, save};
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
pub const ABI: &str = "production-1";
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
fn one() -> usize {
    1
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Project {
    #[serde(default = "width")]
    pub width: u32,
    #[serde(default = "fps")]
    pub fps: u32,
    #[serde(default)]
    pub video: bool,
    #[serde(default)]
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
    #[serde(default)]
    checks: Vec<Probe>,
}
#[derive(Deserialize, Serialize, Clone)]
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
        if let Some(spec) = input.as_object_mut().and_then(|o| o.remove("sketch")) {
            if input.get("chapters").is_some() {
                return Err(err("use sketch or chapters"));
            }
            input["chapters"] = json!([{"id":"lesson","sketch":spec}]);
        }
        let mut total = 0;
        let rooted = |value: &Json, suffix: &str| -> Result<PathBuf> {
            let base = root
                .ok_or_else(|| err("path input disabled"))?
                .canonicalize()
                .map_err(err)?;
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
        let presets = input
            .as_object_mut()
            .and_then(|v| v.remove("components"))
            .unwrap_or(json!({}));
        if !presets.is_object() {
            return Err(err("components must be a named object"));
        }
        if let Some(chapters) = input.get_mut("chapters").and_then(|x| x.as_array_mut()) {
            if chapters.len() > 128 {
                return Err(err("project exceeds 128 chapters"));
            }
            for i in 0..chapters.len() {
                let (earlier, rest) = chapters.split_at_mut(i);
                let c = &mut rest[0];
                author::expand(c, earlier, &mut total)?;
                if let Some(key) = c["component"].as_str() {
                    let item = presets
                        .get(key)
                        .ok_or_else(|| err("unknown named component"))?;
                    total += serde_json::to_vec(item).map_err(err)?.len();
                    if total > 32 * 1024 * 1024 {
                        return Err(err("expanded project too large"));
                    }
                    c["component"] = item.clone();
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
        Self::parse(input)
    }

    pub fn parse(input: Json) -> Result<Self> {
        let p: Self = serde_json::from_value(input).map_err(err)?;
        if p.render_budget_mib.is_some() {
            noema_render::StreamConfig::default()
                .with_budget_mib(p.render_budget_mib)
                .map_err(err)?;
        }
        if p.chapters.is_empty()
            || p.chapters.len() > 128
            || !(1..=4).contains(&p.workers)
            || !(1..=60).contains(&p.fps)
            || !p.width.is_multiple_of(2)
            || !(320..=1920).contains(&p.width)
        {
            return Err(err(
                "expected 1..128 chapters, 1..4 workers, 1..60 fps and even width 320..1920",
            ));
        }
        let mut ids = std::collections::BTreeSet::new();
        for ch in &p.chapters {
            if !ids.insert(&ch.id)
                || ch.id.is_empty()
                || ch.id.len() > 96
                || [
                    ch.source.is_some(),
                    ch.component.is_some(),
                    ch.sketch.is_some(),
                ]
                .into_iter()
                .filter(|v| *v)
                .count()
                    != 1
            {
                return Err(err(
                    "each chapter requires a unique id and exactly one source, sketch or component",
                ));
            }
            if ch.source.is_some() || ch.sketch.is_some() {
                if ch.source.as_ref().is_some_and(|s| s.len() > 1048576)
                    || ch
                        .sketch
                        .as_ref()
                        .is_some_and(|v| ch.plan.is_some() || !v.is_object())
                    || !ch.checks.is_empty()
                    || !ch.caption.is_empty()
                    || !ch.label.is_empty()
                    || !ch.title.is_empty()
                    || ch.seconds != seconds()
                {
                    return Err(err(
                        "use DSL source and optional plan, or a sketch object with its own checks",
                    ));
                }
            } else if !(0.04..=3600.).contains(&ch.seconds)
                || ch.plan.is_some()
                || ch.checks.len() > 64
                || ch
                    .checks
                    .iter()
                    .any(|a| a.at < 0. || a.at >= ch.seconds || a.tolerance < 0.)
            {
                return Err(err(
                    "components use seconds in 0.04..3600 and up to 64 checks within [0,seconds)",
                ));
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
pub fn create(root: &Path, project: &Project) -> Result<PathBuf> {
    if serde_json::to_vec(project).map_err(err)?.len() > 32 * 1024 * 1024 {
        return Err(err("project exceeds 32 MiB"));
    }
    let tmp = tempfile::Builder::new()
        .prefix("noema-job-")
        .rand_bytes(18)
        .tempdir_in(root)
        .map_err(err)?;
    store(tmp.path(), "project.json", project)?;
    store(
        tmp.path(),
        "state.json",
        &json!({"status":"queued","total":project.chapters.len(),"completed":0}),
    )?;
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
    if s["status"] == "running" && lock(dir).is_ok() {
        s["status"] = json!("interrupted")
    }
    s["job_id"] = json!(dir.file_name().and_then(|v| v.to_str()));
    s["directory"] = json!(dir);
    Ok(s)
}
pub fn cancelled(dir: &Path) -> bool {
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
    Ok(ok)
}
pub fn run(dir: &Path) -> Result<bool> {
    let _lock = lock(dir)?;
    let old = read_json(&dir.join("state.json"))?;
    if old["status"] == "done" {
        return Ok(true);
    }
    let mut info = json!({"status":"running","completed":0,"reused":0});
    store(dir, "state.json", &info)?;
    let t = Instant::now();
    let r = execute(dir, &mut info);
    info["elapsed_ms"] = json!(t.elapsed().as_millis());
    final_state(dir, info, r)
}
pub fn cli(manifest: &Path, root: &Path) -> Result<bool> {
    let file = manifest.canonicalize().map_err(err)?;
    let p = Project::resolve(read_json(&file)?, file.parent())?;
    let dir = create(root, &p)?;
    let ok = run(&dir)?;
    println!("{}", state(&dir)?);
    Ok(ok)
}
enum Program {
    Lesson(Box<ResolvedScene>, CpuRenderer),
    Native(Native),
}
impl Program {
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
        }
    }
}
fn prepare(
    p: &Project,
    c: &Chapter,
    dir: &Path,
    index: usize,
) -> Result<(Program, f64, Json, Vec<f64>)> {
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
        let body = if p.auto_repair {
            repair::fenced_lesson(src)
        } else {
            None
        };
        let mut scene = noema_dsl::parse(body.unwrap_or(src))?;
        let (mut ir, mut repair) = repair::solve(&mut scene, p.auto_repair)?;
        if body.is_some() {
            repair.get_or_insert_with(|| json!({}))["removed_fence"] = json!(true);
        }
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
        let mut report = noema_checker::check(&ir, 12.)?;
        if p.auto_repair && !report.passed() {
            // Only change presentation weights. Preserve all cues, parameters and observations.
            if let Some(b) = scene
                .beats
                .iter()
                .find(|b| b.weights.len() == 2 && report.hard_errors.iter().any(|f| f.beat == b.id))
            {
                for delta in [-0.04, 0.04, -0.08, 0.08, -0.12, 0.12] {
                    let x =
                        (b.weights[0] / b.weights.iter().sum::<f64>() + delta).clamp(0.15, 0.85);
                    let patch = noema_checker::SoftPatch {
                        beat: b.id.clone(),
                        weights: vec![x, 1. - x],
                    };
                    let mut candidate = scene.clone();
                    if noema_checker::apply_patch(&mut candidate, patch).is_err() {
                        continue;
                    }
                    let Ok(next) = noema_solver::solve(&candidate, &BTreeMap::new()) else {
                        continue;
                    };
                    let Ok(check) = noema_checker::check(&next, 12.) else {
                        continue;
                    };
                    if check.passed()
                        && noema_checker::patch_passes(&report, &check)
                        && ir.parameters == next.parameters
                        && ir.cues == next.cues
                        && ir.duration == next.duration
                        && evidence(&next)?.is_none_or(|e| e.passed)
                    {
                        let changes = repair.get_or_insert_with(|| json!({}));
                        changes["beat"] = json!(b.id);
                        changes["weights"] = json!([x, 1. - x]);
                        ir = next;
                        report = check;
                        break;
                    }
                }
            }
        }
        let ev = evidence(&ir)?;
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
            if !risks.is_empty() {
                crate::contact::evidence(&ir, &risks, &dir.join(format!("risk-{index}.png")))?;
            }
            let issue = report
                .hard_errors
                .first()
                .map(|v| json!(v))
                .or_else(|| {
                    ev.as_ref()?
                        .results
                        .iter()
                        .find(|a| a["passed"] == false)
                        .cloned()
                })
                .or_else(|| report.diagnostics.first().map(|d| json!(d)));
            let mut d = err(format!("chapter {} did not pass validation", c.id));
            d.metrics.insert("first_failure".into(), json!(issue));
            return Err(d);
        }
        let mut times = vec![ir.duration * 0.5];
        for b in ir.beats.iter().skip(1) {
            times.push(b.start)
        }
        for track in ir.parameters.values() {
            for span in &track.spans {
                times.extend([span.start, span.end])
            }
        }
        let meta = json!({"layout":"passed","repair":repair,"math":if ev.is_some(){"passed"}else{"unverified"},"samples":report.checked_times});
        let duration = ir.duration;
        let cpu = CpuRenderer::new(&ir);
        Ok((Program::Lesson(Box::new(ir), cpu), duration, meta, times))
    } else {
        let [r, g, b] = p.accent.unwrap_or([78, 205, 196]);
        let native = Native::new(
            c.component.as_ref().unwrap(),
            &c.title,
            &c.caption,
            &c.label,
            [r, g, b, 255],
        )
        .map_err(err)?;
        let mut times = vec![c.seconds * 0.5];
        let mut probes = vec![];
        let mut scratch = vec![0; 400 * 225 * 4];
        for a in &c.checks {
            let t = (a.at * p.fps as f64).floor() / p.fps as f64;
            let m = native
                .render(t / c.seconds, 400, 225, &mut scratch)
                .map_err(err)?;
            let actual = m
                .get(&a.metric)
                .ok_or_else(|| err(format!("unknown metric {}", a.metric)))?;
            times.push(t);
            let ok = (*actual - a.value).abs() <= a.tolerance;
            probes.push(json!({"at":t,"actual":actual,"check":a,"passed":ok}));
            if !ok {
                detail(&json!({"checks":probes}))?;
                noema_render::save_png(&scratch, 400, 225, &dir.join(format!("risk-{index}.png")))
                    .map_err(err)?;
                return Err(err(format!(
                    "{} at {}s: actual {}, expected {} ± {}",
                    a.metric, t, actual, a.value, a.tolerance
                )));
            }
        }
        let meta = json!({"math":if probes.is_empty(){"unverified"}else{"passed"},"layout":"safe_lanes","checks":probes});
        detail(&meta)?;
        Ok((Program::Native(native), c.seconds, meta, times))
    }
}

fn digest(path: &Path) -> Result<String> {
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
fn files(i: usize, video: bool, ch: &Chapter) -> Vec<String> {
    let mut v = vec![format!("report-{i}.json"), format!("proof-{i}.png")];
    if ch.sketch.is_some() {
        v.extend([format!("source-{i}.noema"), format!("plan-{i}.plan.json")]);
    }
    if video {
        v.push(format!("part-{i}.mp4"))
    }
    v
}
pub fn inherit(from: &Path, to: &Path, p: &Project) -> Result<()> {
    let prev = Project::parse(read_json(&from.join("project.json"))?)?;
    if p.video != prev.video
        || p.width != prev.width
        || p.fps != prev.fps
        || p.accent != prev.accent
        || p.require_evidence != prev.require_evidence
        || p.auto_repair != prev.auto_repair
    {
        return Ok(());
    }
    for i in 0..p.chapters.len() {
        if i >= prev.chapters.len()
            || serde_json::to_value(&p.chapters[i]).map_err(err)?
                != serde_json::to_value(&prev.chapters[i]).map_err(err)?
        {
            continue;
        }
        for name in files(i, p.video, &p.chapters[i])
            .into_iter()
            .chain([format!("cache-{i}.json")])
        {
            let path = from.join(&name);
            if path.symlink_metadata().is_ok_and(|m| m.is_file()) {
                fs::hard_link(path, to.join(name)).map_err(err)?;
            }
        }
    }
    Ok(())
}
static ENGINE: std::sync::OnceLock<Result<String>> = std::sync::OnceLock::new();

fn engine_id() -> Result<String> {
    ENGINE
        .get_or_init(|| digest(&std::env::current_exe().map_err(err)?))
        .clone()
}

fn chapter(p: &Project, i: usize, dir: &Path, clips: &clips::Clips) -> Result<Json> {
    let ch = &p.chapters[i];
    let video = p.video;
    let cache_key = || -> Result<String> {
        Ok(blake3::hash(
            &serde_json::to_vec(&(
                engine_id()?,
                ch,
                p.width,
                p.fps,
                p.accent,
                p.auto_repair,
                p.require_evidence,
                video,
            ))
            .map_err(err)?,
        )
        .to_hex()
        .to_string())
    };
    let record = format!("cache-{i}.json");
    if let Ok(old) = read_json(&dir.join(&record)) {
        if old["key"] == cache_key()?
            && files(i, video, ch)
                .iter()
                .all(|name| digest(&dir.join(name)).is_ok_and(|s| old["files"][name] == s))
        {
            let mut meta = old["result"].clone();
            meta["reused"] = json!(true);
            if let Some(fields) = meta.as_object_mut() {
                fields.remove("reused_video");
                fields.remove("stream");
            }
            return Ok(meta);
        }
    }
    if p.require_evidence && ch.plan.is_none() && ch.sketch.is_none() && ch.checks.is_empty() {
        return Err(err("chapter lacks required plan/checks"));
    }
    let (program, duration, meta, times) = prepare(p, ch, dir, i)?;
    let clock = FrameClock::new(duration, p.fps).map_err(err)?;
    if clock.frames > 216000 {
        return Err(err("chapter exceeds 216000 frames"));
    }
    let thumb = media::proof(dir, i, &program, clock, duration, times)?;
    let clip = video.then(|| clips::key(p, ch, &program)).transpose()?;
    let file = dir.join(format!("part-{i}.mp4"));
    let reused_video = clip
        .as_ref()
        .is_some_and(|key| clips.restore(key, &file).is_some());
    let mut stream = None;
    if video && !reused_video {
        let active = (p.chapters.len() - i / p.workers * p.workers).min(p.workers);
        let mut config = noema_render::StreamConfig::default()
            .with_budget_mib(p.render_budget_mib)
            .map_err(err)?
            .shared(active);
        if let Program::Native(native) = &program {
            config.scratch_per_worker = native.scratch_bytes(p.height())
        }

        let markers = (p.chapters.len() == 1)
            .then(|| media::write_index(dir, p, [clock.frames as u64]))
            .transpose()?;
        for attempt in 0..2 {
            let scene = match &program {
                Program::Lesson(ir, _) => Some(ir.as_ref()),
                Program::Native(_) => None,
            };
            let encode = noema_render::encode_plan_with_config(
                noema_render::VideoPlan {
                    clock,
                    scene: if attempt == 0 { scene } else { None },
                    chapters: markers.as_deref(),
                },
                p.width,
                p.height(),
                &file,
                None,
                noema_render::VideoProfile::H264,
                config,
                |frame, buf| {
                    if cancelled(dir) {
                        return Err("cancelled".into());
                    }
                    program
                        .frame(
                            clock.time(frame).unwrap(),
                            duration,
                            p.width,
                            p.height(),
                            buf,
                        )
                        .map(|_| ())
                        .map_err(|d| d.message)
                },
            );
            match encode {
                Ok(report) => {
                    let mut metrics = report.json();
                    metrics["attempt"] = json!(attempt + 1);
                    stream = Some(metrics);
                    break;
                }
                Err(e) if attempt == 0 && !cancelled(dir) => {
                    store(dir, &format!("retry-{i}.json"), &e)?
                }
                Err(e) => return Err(err(e)),
            }
        }
    }
    let mut hashes = BTreeMap::new();
    for name in files(i, video, ch) {
        hashes.insert(name.clone(), digest(&dir.join(name))?);
    }
    let mut result = json!({"id":ch.id,"frames":clock.frames,"duration":duration,"proof_times":thumb,"verification":meta,"reused":false});
    if let Some(metrics) = stream {
        result["stream"] = metrics;
    }
    if reused_video {
        result["reused_video"] = json!(true);
    }
    store(
        dir,
        &record,
        &json!({"key":cache_key()?,"clip":clip,"files":hashes,"result":result}),
    )?;
    Ok(result)
}
fn execute(dir: &Path, info: &mut Json) -> Result<()> {
    // Hash the executable concurrently with a fresh lesson. A cache hit must
    // still verify it before opening any artifacts.
    std::thread::scope(|scope| {
        if ENGINE.get().is_none() {
            scope.spawn(engine_id);
        }
        execute_chapters(dir, info)
    })
}

fn execute_chapters(dir: &Path, info: &mut Json) -> Result<()> {
    let p = Project::parse(read_json(&dir.join("project.json"))?)?;
    let n = p.chapters.len();
    info["total"] = json!(n);

    info["chapters"] = json!(vec![Json::Null; n]);
    store(dir, "state.json", info)?;
    let mut frames = 0u64;
    let mut missing = 0;
    let mut reused = 0;
    let mut reused_video = 0;
    let clips = if p.video {
        clips::Clips::recent(dir)
    } else {
        clips::Clips::default()
    };
    let mut done = 0;
    // Bound the number of resident IRs. A failing batch still commits successful siblings.
    for start in (0..n).step_by(p.workers) {
        if cancelled(dir) {
            return Err(err("cancelled"));
        }
        info["active"] = json!(p.chapters[start..n.min(start + p.workers)]
            .iter()
            .map(|ch| &ch.id)
            .collect::<Vec<_>>());
        store(dir, "state.json", info)?;
        let mut error = None;
        std::thread::scope(|scope| -> Result<()> {
            let (tx, rx) = std::sync::mpsc::channel();
            for i in start..n.min(start + p.workers) {
                let tx = tx.clone();
                let p = &p;
                let clips = &clips;

                std::thread::Builder::new()
                    .stack_size(12 * 1024 * 1024)
                    .spawn_scoped(scope, move || {
                        let r = std::panic::catch_unwind(|| chapter(p, i, dir, clips))
                            .unwrap_or_else(|_| Err(err("chapter panicked")));
                        let _ = tx.send((i, r));
                    })
                    .map_err(err)?;
            }
            drop(tx);
            for (i, r) in rx {
                match r {
                    Ok(v) => {
                        frames += v["frames"]
                            .as_u64()
                            .ok_or_else(|| err("invalid frame cache"))?;
                        if v["verification"]["math"] == "unverified" {
                            missing += 1
                        }
                        if v["reused"] == true {
                            reused += 1
                        } else if v["reused_video"] == true {
                            reused_video += 1;
                            info["reused_video"] = json!(reused_video);
                        }
                        done += 1;
                        info["chapters"][i] = v;
                        info["completed"] = json!(done);
                        info["reused"] = json!(reused);
                    }
                    Err(e) => {
                        info["chapters"][i] = json!({"id":p.chapters[i].id,"error":e});
                        error.get_or_insert(e);
                    }
                }
                store(dir, "state.json", info)?;
            }
            Ok(())
        })?;
        if let Some(e) = error {
            return Err(e);
        }
    }
    if cancelled(dir) {
        return Err(err("cancelled"));
    }
    info["engine"] = json!(engine_id()?);
    info["unverified"] = json!(missing);
    info["frames"] = json!(frames);
    info["fps"] = json!(p.fps);
    if p.video {
        let decoded = media::deliver(dir, &p, info, frames)?;
        let mut warnings = vec![];
        if decoded["longest_low_motion_frames"].as_u64().unwrap_or(0) > p.fps as u64 * 4 {
            warnings.push("review_low_motion")
        }
        if decoded["longest_uniform_frames"].as_u64().unwrap_or(0) > p.fps as u64 {
            warnings.push("review_uniform_frames")
        }
        if !warnings.is_empty() {
            info["warnings"] = json!(warnings)
        }
        info["video"] = json!(dir.join("movie.mp4"));
        info["decoded"] = json!(decoded);
    }
    Ok(())
}
