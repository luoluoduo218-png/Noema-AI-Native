//! Local, explicitly compiled Rust films share the production job engine.
//! MCP never invokes Cargo or loads callbacks from an input manifest.
use super::*;
mod camera;
mod drawing;
mod launch;
pub use camera::CameraPlan;
use clap::Parser;
pub use drawing::{Canvas, LabelPlan, Labels, Surface, View};
pub use noema_render::{Image, PointBatch, Sampling};

type Resources = OnceLock<std::result::Result<Box<dyn std::any::Any + Send + Sync>, String>>;
use std::{ffi::OsString, sync::OnceLock};

type Pictures = BTreeMap<PathBuf, Picture>;
struct Picture {
    path: PathBuf,
    digest: String,
    decoded: OnceLock<std::result::Result<Image, String>>,
}

pub type Measurements = BTreeMap<String, f64>;
pub struct Frame<'a> {
    pub id: &'a str,
    pub time: f64,
    pub seconds: f64,
    pub q: f64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub params: &'a Json,
    pub title: &'a str,
    collect_metrics: bool,
    resources: &'a Resources,
    // Set only while sampling the mandatory first frame of a new drawing.
    intervals: Option<&'a std::sync::Mutex<Vec<[f64; 2]>>>,
    pictures: &'a Pictures,
    pub caption: &'a str,
    pub label: &'a str,
}
impl Frame<'_> {
    /// Defer only evidence calculations. Rendered geometry and validation
    /// of its inputs must stay outside the closure.
    pub fn measurements(&self, collect: impl FnOnce() -> Measurements) -> Measurements {
        if self.collect_metrics {
            collect()
        } else {
            Measurements::new()
        }
    }

    /// Build one immutable, typed bundle per loaded chapter. The constructor
    /// receives only constant parameters: no frame time or worker identity.
    pub fn resources<T: 'static + Send + Sync>(
        &self,
        make: impl FnOnce(&Json) -> std::result::Result<T, String>,
    ) -> std::result::Result<&T, String> {
        self.resources
            .get_or_init(|| make(self.params).map(|v| Box::new(v) as _))
            .as_ref()
            .map_err(Clone::clone)?
            .downcast_ref::<T>()
            .ok_or_else(|| "use one resource bundle type per chapter".into())
    }
    /// A registered file under assets/<module>/, decoded on first use
    /// and released when the chapter closes. No I/O on subsequent frames.
    pub fn png(&self, name: &str) -> std::result::Result<&Image, String> {
        let picture = self
            .pictures
            .get(Path::new(name))
            .ok_or_else(|| format!("expected {name} under assets/<module>/"))?;
        picture
            .decoded
            .get_or_init(|| {
                if !picture
                    .path
                    .symlink_metadata()
                    .is_ok_and(|m| m.is_file() && m.len() <= 32 << 20)
                {
                    return Err(format!("expected regular PNG {name} up to 32 MiB"));
                }
                let bytes = fs::read(&picture.path).map_err(|e| e.to_string())?;
                if blake3::hash(&bytes).to_hex().as_str() != picture.digest {
                    return Err(format!("{name} changed, refresh draft"));
                }
                Image::png(&bytes)
            })
            .as_ref()
            .map_err(Clone::clone)
    }
    /// Mark the end of the numerical update during an explicit timing run.
    pub fn updated(&self) {
        noema_render::mark_updated();
    }
    pub fn param(&self, key: &str) -> std::result::Result<f64, String> {
        self.params
            .get(key)
            .and_then(Json::as_f64)
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("{}.params.{key} needs a finite number", self.id))
    }
}
pub type Paint = fn(&Frame<'_>, &mut [u8]) -> std::result::Result<Measurements, String>;
pub type Measure = fn(&Frame<'_>) -> std::result::Result<Measurements, String>;
static ANALYTIC: OnceLock<BTreeMap<&'static str, Measure>> = OnceLock::new();
pub fn measured_entry(root: &str, scenes: &[Module], measures: &[(&'static str, Measure)]) {
    ANALYTIC
        .set(measures.iter().copied().collect())
        .expect("duplicate measure registry");
    entry(root, scenes)
}
type Module = (&'static str, &'static [u8], Paint);
struct Registry {
    root: PathBuf,
    pictures: BTreeMap<PathBuf, String>,
    build: String,
    shared: String,
    modules: BTreeMap<String, (String, Paint)>,
}
static LINKED: OnceLock<Registry> = OnceLock::new();

pub(super) fn build() -> Option<&'static str> {
    LINKED.get().map(|r| r.build.as_str())
}
pub(super) fn engine() -> Option<&'static str> {
    LINKED.get().map(|r| r.shared.as_str())
}
pub(super) fn key(name: &str) -> Option<&'static str> {
    LINKED.get()?.modules.get(name).map(|(key, _)| key.as_str())
}
pub(super) fn lookup(name: &str) -> Result<Paint> {
    LINKED
        .get()
        .and_then(|r| r.modules.get(name))
        .map(|(_, f)| *f)
        .ok_or_else(|| {
            err(format!(
                "unknown local scene {name}. Register it in film! and use noema native DIR draft"
            ))
        })
}

pub(super) struct Shot {
    chapter: Box<Chapter>,
    resources: Resources,
    pictures: Pictures,
    paint: Paint,
    analytic: Option<Measure>,
    last: Option<(usize, tiny_skia::Pixmap)>,
    pub(super) expected: BTreeMap<usize, Measurements>,
    pub(super) planned: Option<focus::Samples>,
    pub(super) intervals: Vec<[f64; 2]>,
    fps: u32,
    canvas: (u32, u32),
    samples: BTreeMap<usize, Vec<u8>>,
    pub scratch: usize,
    pub(super) collect_metrics: bool,
}
impl Shot {
    pub fn new(p: &Project, c: &Chapter, name: &str) -> Result<Self> {
        Ok(Self {
            chapter: Box::new(c.clone()),
            collect_metrics: true,
            resources: OnceLock::new(),
            pictures: LINKED
                .get()
                .into_iter()
                .flat_map(|r| {
                    let prefix = Path::new("assets").join(name);
                    r.pictures.iter().filter_map(move |(file, hash)| {
                        let key = file.strip_prefix(&prefix).ok()?;
                        Some((
                            key.to_owned(),
                            Picture {
                                path: r.root.join(file),
                                digest: hash.clone(),
                                decoded: OnceLock::new(),
                            },
                        ))
                    })
                })
                .collect(),
            paint: lookup(name)?,
            analytic: ANALYTIC.get().and_then(|r| r.get(name)).copied(),
            expected: BTreeMap::new(),
            planned: None,
            intervals: vec![],
            last: None,
            fps: p.fps,
            canvas: (p.width, p.height()),
            samples: BTreeMap::new(),
            scratch: c
                .scratch_mib
                .unwrap_or(0)
                .checked_mul(1 << 20)
                .ok_or_else(|| err("invalid scratch budget"))?,
        })
    }
    // Custom drawing can be pixel-sensitive. Sample on the delivery canvas
    // even for a small proof, sharing the three thumbnails with numeric probes.
    fn sample(&self, clock: FrameClock, frame: usize) -> Result<(Measurements, tiny_skia::Pixmap)> {
        let (w, h) = self.canvas;
        let mut pic = tiny_skia::Pixmap::new(w, h).ok_or_else(|| err("invalid canvas"))?;
        let t = clock
            .time(frame)
            .ok_or_else(|| err("frame outside chapter"))?;
        let values = self.paint(t, w, h, pic.data_mut())?;
        Ok((values, pic))
    }
    pub(super) fn scale(source: &tiny_skia::Pixmap) -> tiny_skia::Pixmap {
        use tiny_skia::{FilterQuality, PixmapPaint, Transform};
        let mut tile = tiny_skia::Pixmap::new(media::W, media::H).unwrap();
        let transform = Transform::from_scale(
            media::W as f32 / source.width() as f32,
            media::H as f32 / source.height() as f32,
        );
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };
        tile.draw_pixmap(0, 0, source.as_ref(), &paint, transform, None);
        tile
    }
    fn measure(&self, clock: FrameClock, k: usize, f: Measure) -> Result<Measurements> {
        let values =
            f(&self.frame(clock.time(k).unwrap(), self.canvas.0, self.canvas.1)).map_err(err)?;
        if values.values().any(|v| !v.is_finite()) {
            return Err(err("non-finite analytic measurement"));
        }
        Ok(values)
    }
    pub(super) fn plan(
        &mut self,
        clock: FrameClock,
        mut samples: focus::Samples,
        automatic: bool,
    ) -> Result<()> {
        if automatic {
            if !self.expected.contains_key(&0) {
                let (w, h) = self.canvas;
                let mut pic = tiny_skia::Pixmap::new(w, h).ok_or_else(|| err("invalid canvas"))?;
                let intervals = std::sync::Mutex::new(Vec::new());
                let mut f = self.frame(0., w, h);
                f.intervals = Some(&intervals);
                let actual = self
                    .paint_frame(&f, pic.data_mut())
                    .map_err(|d| checks::at_frame(d, clock, 0))?;
                self.intervals = intervals
                    .into_inner()
                    .map_err(|_| err("invalid progress intervals"))?;
                self.expected.insert(0, actual);
                self.samples.insert(0, Self::scale(&pic).take());
            }
            samples.cover_intervals(&self.intervals, clock);
        }
        let Some(f) = self.analytic else {
            self.planned = Some(samples);
            return Ok(());
        };
        self.expected
            .retain(|k, _| samples.frames().any(|i| i == *k));
        for k in samples.frames() {
            if let Some(actual) = self.expected.get(&k) {
                if &self.measure(clock, k, f)? != actual {
                    return Err(checks::at_frame(
                        err("analytic callback disagrees with checked draw"),
                        clock,
                        k,
                    ));
                }
                continue;
            }
            let (actual, pic) = self
                .sample(clock, k)
                .map_err(|d| checks::at_frame(d, clock, k))?;
            if self.measure(clock, k, f)? != actual {
                return Err(checks::at_frame(
                    err("analytic callback disagrees with draw"),
                    clock,
                    k,
                ));
            }
            self.expected.insert(k, actual);
            self.samples.insert(k, Self::scale(&pic).take());
        }
        self.planned = Some(samples);
        Ok(())
    }
    pub fn probe(&mut self, clock: FrameClock, frame: usize) -> Result<Measurements> {
        self.last = None;
        if let Some(values) = self.expected.get(&frame) {
            return Ok(values.clone());
        }
        if let Some(f) = self.analytic {
            return self.measure(clock, frame, f);
        }
        let (metrics, pic) = self.sample(clock, frame)?;
        if self
            .planned
            .as_ref()
            .is_some_and(|plan| plan.frames().any(|k| k == frame))
        {
            self.samples.insert(frame, Self::scale(&pic).take());
            self.expected.insert(frame, metrics.clone());
        } else {
            self.last = Some((frame, pic));
        }
        Ok(metrics)
    }
    pub fn settle(&mut self, failure: Option<usize>) {
        if let Some((k, pic)) = self.last.take() {
            if failure == Some(k) {
                self.samples.insert(k, Self::scale(&pic).take());
            }
        }
    }
    pub fn thumbnail(&self, clock: FrameClock, frame: usize) -> Result<Vec<u8>> {
        if let Some(tile) = self.samples.get(&frame) {
            return Ok(tile.clone());
        }
        Ok(Self::scale(&self.sample(clock, frame)?.1).take())
    }
    fn frame(&self, t: f64, w: u32, h: u32) -> Frame<'_> {
        let c = &self.chapter;
        Frame {
            resources: &self.resources,
            intervals: None,
            pictures: &self.pictures,
            id: &c.id,
            time: t,
            seconds: c.seconds,
            q: t / c.seconds,
            width: w,
            height: h,
            fps: self.fps,
            params: c.params.as_ref().unwrap_or(&Json::Null),
            title: &c.title,
            collect_metrics: self.collect_metrics,
            caption: &c.caption,
            label: &c.label,
        }
    }
    pub fn paint(&self, t: f64, w: u32, h: u32, buf: &mut [u8]) -> Result<Measurements> {
        self.paint_frame(&self.frame(t, w, h), buf)
    }
    fn paint_frame(&self, f: &Frame<'_>, buf: &mut [u8]) -> Result<Measurements> {
        let values = (self.paint)(f, buf).map_err(err)?;
        if values.values().any(|v| !v.is_finite()) {
            return Err(err("non-finite native measurement"));
        }
        Ok(values)
    }
}

fn init(dir: &Path) -> Result<bool> {
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR"));
    if !sdk.join("Cargo.toml").is_file() {
        return Err(err(
            "native projects require the local Noema source checkout",
        ));
    }
    let root = sdk.parent().unwrap().parent().unwrap();
    // Create a new directory only. Never replace existing project files.
    fs::create_dir(dir).map_err(err)?;
    let (_, manifest) = launch::manifest(&dir.canonicalize().map_err(err)?);
    fs::create_dir(dir.join("src")).map_err(err)?;
    fs::create_dir_all(dir.join("assets/intro")).map_err(err)?;
    for (file, body) in [
        ("Cargo.toml", manifest.as_str()),
        ("src/main.rs", include_str!("../../examples/native/main.rs")),
        (
            "src/intro.rs",
            include_str!("../../examples/native/intro.rs"),
        ),
        ("film.json", include_str!("../../examples/native/film.json")),
        (".gitignore", "/.noema/\n/target/\n"),
    ] {
        save(&dir.join(file), body.as_bytes())?;
    }
    fs::copy(root.join("Cargo.lock"), dir.join("Cargo.lock")).map_err(err)?;
    fs::copy(
        root.join("rust-toolchain.toml"),
        dir.join("rust-toolchain.toml"),
    )
    .map_err(err)?;
    println!(
        "{}",
        json!({"directory":dir,"edit":["film.json","src/intro.rs"],"next":"noema native DIR draft","api":"noema api draw"})
    );
    Ok(true)
}

/// This is only called by an explicit local CLI command. No JSON field may
/// select an executable, module path, build option or extra Cargo argument.
pub fn launch(dir: &Path, args: &[OsString]) -> Result<bool> {
    if args.len() == 1 && args[0] == "init" {
        return init(dir);
    }
    if !matches!(
        args.first().and_then(|s| s.to_str()),
        Some("draft" | "preview" | "finish")
    ) {
        return Err(err("use noema native DIR init|draft|preview|finish"));
    }
    let dir = dir.canonicalize().map_err(err)?;
    if !dir.join("film.json").is_file() || !dir.join("Cargo.toml").is_file() {
        return Err(err(
            "expected a trusted local film, created with noema native DIR init",
        ));
    }
    let program = std::env::var_os("CARGO")
        .map(PathBuf::from)
        .or_else(|| {
            let path = PathBuf::from(std::env::var_os("HOME")?).join(".cargo/bin/cargo");
            path.is_file().then_some(path)
        })
        .unwrap_or_else(|| "cargo".into());
    let cached = launch::Launch::identify(&dir);
    let direct = cached.as_ref().filter(|entry| entry.fresh(&dir));
    let mut cargo = if let Some(entry) = direct {
        std::process::Command::new(&entry.binary)
    } else {
        let mut cmd = std::process::Command::new(program);
        cmd.args([
            "run",
            "--release",
            "--quiet",
            "--message-format=short",
            "--offline",
            "--manifest-path",
            "Cargo.toml",
            "--",
        ]);
        cmd
    };
    cargo
        .current_dir(&dir)
        .arg("--invoked-from")
        .arg(std::env::current_dir().map_err(err)?)
        .args(args)
        .env("NOEMA_FILM_ROOT", &dir)
        .env("NOEMA_FILM_HOST", engine_id())
        .env_remove("NOEMA_FILM_CODE");
    if let Some(entry) = &cached {
        cargo.env("NOEMA_FILM_CODE", &entry.code);
    }
    if std::env::var_os("CARGO_TARGET_DIR").is_none() {
        // Share already compiled release dependencies with the installed CLI.
        cargo.env(
            "CARGO_TARGET_DIR",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"),
        );
    }
    cargo
        .env_remove("NOEMA_API_KEY")
        .env_remove("OPENAI_API_KEY");
    let ok = cargo.status().map_err(err)?.success();
    if ok && direct.is_none() {
        if let Some(entry) = cached {
            entry.remember(&dir);
        }
    }
    Ok(ok)
}

// The application executable changes on every Rust edit. Hash each registered
// module separately and conservatively invalidate all shots on shared changes.
fn inventory(
    dir: &Path,
    base: &Path,
    shared: &mut blake3::Hasher,
    modules: &mut BTreeMap<String, blake3::Hasher>,
    pictures: &mut BTreeMap<PathBuf, String>,
) -> Result<()> {
    let mut paths = fs::read_dir(dir)
        .map_err(err)?
        .map(|e| e.map(|e| e.path()))
        .collect::<std::io::Result<Vec<_>>>()
        .map_err(err)?;
    paths.sort();
    for path in paths {
        let kind = path.symlink_metadata().map_err(err)?.file_type();
        if kind.is_dir() {
            inventory(&path, base, shared, modules, pictures)?;
            continue;
        }
        if !kind.is_file() {
            return Err(err("use regular project source and asset files"));
        }
        let relative = path.strip_prefix(base).map_err(err)?;
        let name = relative
            .iter()
            .nth(1)
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let id = name.strip_suffix(".rs").unwrap_or(name);
        let h = modules.get_mut(id).unwrap_or(shared);
        h.update(relative.as_os_str().as_encoded_bytes());
        let hash = digest(&path)?;
        h.update(hash.as_bytes());
        if relative.starts_with("assets")
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        {
            pictures.insert(relative.to_owned(), hash);
        }
    }
    Ok(())
}
fn register(root: &Path, scenes: &[Module]) -> Result<()> {
    let mut shared = blake3::Hasher::new();
    let host = match std::env::var("NOEMA_FILM_HOST") {
        Ok(s) => s,
        Err(_) => digest(&std::env::current_exe().map_err(err)?)?,
    };
    shared.update(host.as_bytes());
    // Include the actual library as well as the launching CLI. Either may
    // have been updated independently in a path dependency.
    shared.update(env!("NOEMA_ENGINE_ID").as_bytes());
    for file in [
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "build.rs",
        ".cargo/config.toml",
    ] {
        let path = root.join(file);
        if path.exists() {
            shared.update(digest(&path)?.as_bytes());
        }
    }
    // Keep compiler, lockfile and feature changes in every chapter key.
    // Local callback code and assets affect only chapters that consume them.
    let build = shared.finalize().to_hex().to_string();
    let mut hashes = BTreeMap::new();
    for &(name, source, _) in scenes {
        let mut hash = blake3::Hasher::new();
        hash.update(source);
        hashes.insert(name.to_string(), hash);
    }
    let mut pictures = BTreeMap::new();
    for sub in ["src", "assets"] {
        let path = root.join(sub);
        if path.exists() {
            inventory(&path, root, &mut shared, &mut hashes, &mut pictures)?;
        }
    }
    let modules = scenes
        .iter()
        .map(|&(name, _, draw)| {
            (
                name.to_string(),
                (hashes[name].finalize().to_hex().to_string(), draw),
            )
        })
        .collect();
    LINKED
        .set(Registry {
            root: root.to_owned(),
            pictures,
            build,
            shared: shared.finalize().to_hex().to_string(),
            modules,
        })
        .map_err(|_| err("already registered"))?;
    Ok(())
}

#[derive(Parser)]
#[command(name = "noema native DIR")]
struct Args {
    #[arg(long, hide = true)]
    invoked_from: Option<PathBuf>,
    #[command(subcommand)]
    action: Action,
    /// Optional existing MCP output root for sharing cached strips by job_id.
    #[arg(long, global = true)]
    jobs: Option<PathBuf>,
}
#[derive(clap::Subcommand)]
enum Action {
    /// Check only changed shots and return a bounded preview.
    Draft(preview::Selection),
    /// Read the draft or inspect exact times and delivery-pixel crops.
    Preview(preview::Selection),
    /// Encode the checked revision once and validate the decoded master.
    Finish {
        /// Force a fresh video encode and record ordered per-frame times.
        #[arg(long)]
        trace: bool,
    },
}

pub fn film(file: &Path, args: Vec<OsString>) -> Result<bool> {
    let path = file.canonicalize().map_err(err)?;
    let root = path
        .parent()
        .ok_or_else(|| err("expected a manifest file"))?;
    let id = blake3::hash(path.as_os_str().as_encoded_bytes()).to_hex();
    let args = Args::try_parse_from(std::iter::once(OsString::from("noema film FILE")).chain(args))
        .map_err(err)?;
    let parent = args
        .jobs
        .as_deref()
        .unwrap_or(root)
        .canonicalize()
        .map_err(err)?;
    handle(
        root,
        args,
        &path,
        parent.join(format!(".noema-{}", &id[..16])),
    )
}
fn handle(root: &Path, args: Args, path: &Path, work: PathBuf) -> Result<bool> {
    if work.symlink_metadata().is_ok_and(|m| !m.is_dir()) {
        return Err(err("expected a regular film workspace"));
    }

    fs::create_dir_all(&work).map_err(err)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(work.join("film.lock"))
        .map_err(err)?;
    lock.try_lock()
        .map_err(|_| err("this film already has an active command"))?;
    let jobs = if let Some(dir) = args.jobs {
        dir.canonicalize().map_err(err)?
    } else {
        work.clone()
    };
    let p = Project::resolve(read_json(path)?, Some(root))?;
    let image = work.join("view.png");
    if let Action::Draft(mut selection) = args.action {
        selection.automatic = true;
        let (dir, ok, reused) = revision::reserve(&jobs, &p, Some(path), None)?.local()?;
        preview::show(&dir, selection, reused, Some(image))?;
        return Ok(ok);
    }
    let old = revision::current(&jobs, path, &p)?;
    if let Action::Preview(selection) = args.action {
        preview::show(&old, selection, false, Some(image))?;
        return Ok(true);
    }
    let trace = matches!(args.action, Action::Finish { trace: true });
    let (dir, ok, reused) = delivery::reserve_local(&jobs, &old, &p, trace)?.local()?;
    if ok && trace {
        let _ = delivery::remember_trace(&jobs, &dir);
    }
    let mut v = preview::view(
        &dir,
        preview::Query {
            delivery_summary: true,
            ..Default::default()
        },
        false,
    )?
    .meta;
    v["directory"] = json!(dir);
    v["draft_id"] = json!(old.file_name().unwrap().to_str());
    if reused {
        v["reused_master"] = json!(true);
    }
    if ok {
        if let Some((image, source)) = preview::review_image(&dir, &v) {
            v["review_image"] = json!(image);
            v["review_source"] = json!(source);
        }
    }
    println!("{v}");
    Ok(ok)
}
fn check_root(compiled: &Path, requested: &Path) -> Result<()> {
    if compiled.canonicalize().map_err(err)? != requested.canonicalize().map_err(err)? {
        return Err(err(format!("wrong film binary for {} (compiled for {}). Use noema native DIR init in a fresh directory and copy only author files.",requested.display(),compiled.display())));
    }
    Ok(())
}
fn run_native(root: &Path, scenes: &[Module]) -> Result<bool> {
    let mut args = Args::parse();
    if let Some(base) = args.invoked_from.take() {
        // Reject a stale binary before registering assets or touching either job tree.
        let requested = std::env::var_os("NOEMA_FILM_ROOT")
            .ok_or_else(|| err("launch with noema native DIR"))?;
        check_root(root, Path::new(&requested))?;
        args.jobs = args.jobs.map(|p| base.join(p));
        if let Action::Draft(s) | Action::Preview(s) = &mut args.action {
            s.output = s.output.take().map(|p| base.join(p));
        }
    }
    register(root, scenes)?;
    handle(root, args, &root.join("film.json"), root.join(".noema"))
}
pub fn entry(root: &str, scenes: &[Module]) {
    match run_native(Path::new(root), scenes) {
        Ok(true) => (),
        Ok(false) => std::process::exit(2),
        Err(e) => {
            eprintln!("{}", json!(e));
            std::process::exit(1)
        }
    }
}

#[test]
fn fixed_grid_and_inline_grid_match_between_screen_layers() {
    let resources = OnceLock::new();
    let pictures = Pictures::default();
    let intervals = std::sync::Mutex::new(Vec::new());
    let frame = Frame {
        id: "mix",
        time: 0.,
        seconds: 2.,
        q: 0.,
        width: 160,
        height: 90,
        fps: 30,
        params: &Json::Null,
        title: "",
        collect_metrics: true,
        caption: "",
        label: "",
        resources: &resources,
        pictures: &pictures,
        intervals: Some(&intervals),
    };
    assert_eq!(
        frame.measurements(|| Measurements::from([("x".into(), 1.)]))["x"],
        1.
    );
    let output = Frame {
        collect_metrics: false,
        ..frame
    };
    assert!(output
        .measurements(|| panic!("unrequested evidence"))
        .is_empty());
    assert_eq!(frame.progress(0.2, 0.5).unwrap(), 0.);
    frame.progress(0.2, 0.5).unwrap();
    assert_eq!(*intervals.lock().unwrap(), vec![[0.2, 0.5]]);
    let vertex = |i: usize, j: usize| {
        [
            200. + 240. * i as f64,
            100. + 120. * j as f64,
            5. * (i * j) as f64,
        ]
    };
    let tint = [80, 140, 200, 245];
    let fixed = frame
        .resources(|_| Surface::new([5, 5], vertex, tint))
        .unwrap();
    let image = Image::rgba([1, 1], vec![[15, 25, 55, 255]]).unwrap();
    let points = PointBatch::new(30., vec![([540., 420.], [255, 60, 80, 255])]).unwrap();
    let labels = Labels::new(&[], &[]).unwrap();
    for step in 0..8 {
        let paint = |cached: bool| {
            let mut c =
                Canvas::with_labels(View::fit([0., 1600.], [0., 900.], 0.).unwrap(), &labels);
            c.image([0., 0., 1600., 900.], &image, Sampling::Bilinear);
            c.line([0., 500.], [1600., 500.], [200, 90, 80, 250], 10.);
            if cached {
                c.fixed_surface(fixed).unwrap();
            } else {
                c.surface([5, 5], vertex, tint).unwrap();
            }
            if step % 2 == 0 {
                c.shape(
                    noema_ir::Shape::SurfaceCurve {
                        points: vec![[350., 350., -1.], [1200., 350., 100.]],
                        width: 20.,
                        depth_bias: 0.1,
                    },
                    [200, 190, 40, 255],
                );
            }
            c.points(&points);
            let mut buf = vec![0; 160 * 90 * 4];
            c.render(&frame, &mut buf).unwrap();
            buf
        };
        assert_eq!(paint(false), paint(true));
    }
}

#[test]
fn copied_package_must_not_use_the_original_entry() {
    let root = tempfile::tempdir().unwrap();
    let a = root.path().join("a");
    let b = root.path().join("b");
    for dir in [&a, &b] {
        fs::create_dir(dir).unwrap();
    }
    assert!(check_root(&a, &b).is_err());
    assert!(check_root(&a, &a.join(".")).is_ok());
    #[cfg(unix)]
    {
        let link = root.path().join("link");
        std::os::unix::fs::symlink(&a, &link).unwrap();
        check_root(&link, &a).unwrap();
    }
    assert!(!a.join(".noema").exists() && !b.join(".noema").exists());
}
