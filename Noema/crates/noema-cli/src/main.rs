use clap::{Parser, Subcommand, ValueEnum};
use noema_ir::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
mod contact;
mod frame;
mod mcp;
mod project;
mod repair;
mod review;
mod web;
#[derive(Parser)]
#[command(
    name = "noema",
    version,
    about = "Compile, inspect and render declarative mathematics lessons"
)]
struct App {
    #[command(subcommand)]
    command: Commands,
}
#[derive(clap::Args)]
struct Input {
    /// Noema DSL or verified Resolved IR JSON
    input: PathBuf,
    /// JSON map from narration_span to {start,end}, in seconds
    #[arg(long)]
    anchors: Option<PathBuf>,
}
#[derive(Subcommand)]
enum Commands {
    /// Serve local AI clients over MCP stdio (no listening port)
    Mcp(mcp::Options),
    /// Validate and optionally render a self-contained project manifest.
    Produce {
        manifest: PathBuf,
        #[arg(short, long)]
        output_dir: PathBuf,
    },
    #[command(hide = true)]
    ProjectRun { directory: PathBuf },
    /// Compile DSL to a canonical, content-addressed scene
    Compile {
        #[command(flatten)]
        src: Input,
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(long)]
        semantic: bool,
        #[arg(long)]
        json_diag: bool,
    },
    /// Analyze keyframes and intermediate samples, confirming possible overlaps locally
    Check {
        #[command(flatten)]
        src: Input,
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(long, default_value_t = 12.)]
        min_text_height: f64,
        #[arg(long)]
        contact_sheet: Option<PathBuf>,
    },
    /// Evaluate lesson observations on actual export frames.
    Evidence {
        #[command(flatten)]
        src: Input,
        #[arg(long)]
        plan: PathBuf,
        #[arg(long,default_value_t=EXPORT_FPS)]
        fps: u32,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Review one beat or reuse unchanged beat checks, and show key evidence.
    Review(review::Options),
    /// Random access frame or interactive, self-contained web player (.html)
    Preview {
        #[command(flatten)]
        src: Input,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, default_value_t = 0.)]
        time: f64,
        #[arg(long, default_value_t = 960)]
        width: u32,
        #[arg(long)]
        height: Option<u32>,
        #[arg(long)]
        gpu: bool,
    },
    /// Render ordered frames and encode a movie with FFmpeg
    Export {
        #[command(flatten)]
        src: Input,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, default_value_t = 1280)]
        width: u32,
        #[arg(long)]
        height: Option<u32>,
        #[arg(long, default_value_t = EXPORT_FPS)]
        fps: u32,
        #[arg(long,value_enum,default_value_t=Profile::H264)]
        profile: Profile,
        #[arg(long)]
        audio: Option<PathBuf>,
        /// Omit the on-screen explanation from the exported movie.
        #[arg(long)]
        no_captions: bool,
        /// MiB for in-flight RGBA buffers, excluding the external encoder.
        #[arg(long)]
        render_budget_mib: Option<usize>,
        /// Save resolved media, sampling settings and stream timings as JSON.
        #[arg(long)]
        manifest: Option<PathBuf>,
    },
    /// Query selected mathematical entities at a frame, time or frame range
    InspectFrame(frame::FrameArgs),
    /// Validate and inspect scene metadata or a single evaluated frame
    InspectIr {
        #[command(flatten)]
        src: Input,
        #[arg(long)]
        time: Option<f64>,
    },
    /// Upgrade DSL versions in one script, or validate all scripts in a corpus
    Migrate {
        input: Option<PathBuf>,
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(long, conflicts_with = "input")]
        corpus: Option<PathBuf>,
    },
    /// Evaluate up to two proposed soft patches and save the accepted scene
    Patch {
        #[command(flatten)]
        src: Input,
        #[arg(long)]
        proposals: Option<PathBuf>,
        /// Generate two column splits for this beat instead of supplying proposals.
        #[arg(
            long,
            conflicts_with = "proposals",
            required_unless_present = "proposals"
        )]
        beat: Option<String>,
        #[arg(long)]
        plan: Option<PathBuf>,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Verify that an externally generated beat split made strict progress
    SkillRepair {
        original: PathBuf,
        candidate: PathBuf,
        #[arg(long)]
        beat: String,
        #[arg(long, value_delimiter = ',')]
        children: Vec<String>,
        #[arg(long)]
        round: Option<u32>,
        /// Repair ledger directory, default .noema-repairs next to the output.
        #[arg(long)]
        session: Option<PathBuf>,
        #[arg(long)]
        plan: Option<PathBuf>,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Serve an interactive preview with full recompilation after matrix edits
    Serve {
        input: PathBuf,
        #[arg(long, default_value_t = 8082)]
        port: u16,
    },
}
#[derive(Clone, Copy, ValueEnum)]
enum Profile {
    H264,
    Hardware,
    H444,
    Prores,
}
fn fail(msg: impl Into<String>) -> Diagnostic {
    Diagnostic::error("E_IO", "CLI", msg)
}
fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|e| fail(format!("{}: {e}", path.display())))
}
fn decode<T: serde::de::DeserializeOwned>(s: &str) -> Result<T> {
    serde_json::from_str(s).map_err(|e| Diagnostic::error("E_JSON", "CLI", e.to_string()))
}
fn pretty<T: Serialize>(t: &T) -> Result<Vec<u8>> {
    serde_json::to_vec_pretty(t).map_err(|e| fail(e.to_string()))
}
fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| fail(e.to_string()))?;
    file.write_all(bytes).map_err(|e| fail(e.to_string()))?;
    file.persist(path).map_err(|e| fail(e.to_string()))?;
    Ok(())
}
fn output<T: Serialize>(v: &T, p: Option<&Path>) -> Result<()> {
    let bytes = pretty(v)?;
    if let Some(p) = p {
        save(p, &bytes)
    } else {
        let mut w = io::stdout().lock();
        w.write_all(&bytes)
            .and_then(|_| w.write_all(b"\n"))
            .map_err(|e| fail(e.to_string()))
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WordSpan {
    id: String,
    first_word: usize,
    last_word: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Alignment {
    words: Vec<AudioAnchor>,
    spans: Vec<WordSpan>,
}
fn anchors(src: &Input) -> Result<BTreeMap<String, AudioAnchor>> {
    let Some(path) = &src.anchors else {
        return Ok(BTreeMap::new());
    };
    let raw = read(path)?;
    let data: serde_json::Value = decode(&raw)?;
    if !data.get("words").is_some_and(|v| v.is_array()) {
        return decode(&raw);
    }
    let aligned: Alignment = decode(&raw)?;
    let mut out = BTreeMap::new();
    let mut prev = 0.;
    for w in &aligned.words {
        if !w.start.is_finite() || !w.end.is_finite() || w.start < prev || w.end <= w.start {
            return Err(fail("invalid or overlapping word timestamps"));
        }
        prev = w.end;
    }
    for s in aligned.spans {
        if s.first_word > s.last_word || s.last_word >= aligned.words.len() {
            return Err(fail("word span index outside alignment"));
        }
        let a = AudioAnchor {
            start: aligned.words[s.first_word].start,
            end: aligned.words[s.last_word].end,
        };
        if out.insert(s.id, a).is_some() {
            return Err(fail("duplicate narration span"));
        }
    }
    Ok(out)
}
fn solve(scene: &SemanticScene, a: &BTreeMap<String, AudioAnchor>) -> Result<ResolvedScene> {
    noema_solver::solve(scene, a)
}
fn load(src: &Input) -> Result<ResolvedScene> {
    let contents = read(&src.input)?;
    if contents.trim_start().starts_with('{') {
        if src.anchors.is_some() {
            return Err(fail("narration re-solve requires the source DSL"));
        }
        let mut ir = decode(&contents)?;
        verify(&mut ir)?;
        Ok(ir)
    } else {
        solve(&noema_dsl::parse(&contents)?, &anchors(src)?)
    }
}
fn dimensions(ir: &ResolvedScene, w: u32, h: Option<u32>) -> Result<(u32, u32)> {
    let h = h.unwrap_or_else(|| {
        (((w as f64 * ir.viewport[1] / ir.viewport[0]) / 2.).round() as u32).max(1) * 2
    });
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 67_108_864 {
        return Err(fail("invalid image dimensions"));
    }
    Ok((w, h))
}
fn time_ok(t: f64, ir: &ResolvedScene) -> Result<()> {
    if t.is_finite() && (0.0..=ir.duration).contains(&t) {
        Ok(())
    } else {
        Err(fail(format!("time must be in [0, {}]", ir.duration)))
    }
}
fn corpus_files(dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir).map_err(|e| fail(e.to_string()))? {
        let entry = entry.map_err(|e| fail(e.to_string()))?;
        let p = entry.path();
        let ty = entry.file_type().map_err(|e| fail(e.to_string()))?;
        if ty.is_dir() {
            corpus_files(&p, files)?
        } else if ty.is_file() && p.extension().is_some_and(|e| e == "noema") {
            files.push(p);
        }
    }
    Ok(())
}
fn run(cmd: Commands) -> Result<bool> {
    match cmd {
        Commands::Produce {
            manifest,
            output_dir,
        } => return project::cli(&manifest, &output_dir),
        Commands::ProjectRun { directory } => return project::run(&directory),
        Commands::Mcp(opts) => mcp::run(opts)?,
        Commands::Review(opts) => return review::run(opts),
        Commands::Compile {
            src,
            output: path,
            semantic,
            json_diag,
        } => {
            let path = path.unwrap_or_else(|| {
                src.input
                    .with_extension(if semantic { "semantic.json" } else { "ir.json" })
            });
            let s = noema_dsl::parse(&read(&src.input)?)?;
            if semantic {
                output(&s, Some(&path))?;
            } else {
                let ir = solve(&s, &anchors(&src)?)?;
                output(&ir, Some(&path))?;
                if json_diag {
                    output(
                        &json!({"ok":true,"content_hash":ir.content_hash,"diagnostics":ir.diagnostics,"output":path}),
                        None,
                    )?
                } else {
                    println!("{}", ir.content_hash);
                }
            }
        }
        Commands::Evidence {
            src,
            plan,
            fps,
            output: p,
        } => {
            let report =
                noema_checker::evidence::evaluate(&load(&src)?, &decode(&read(&plan)?)?, fps)?;
            output(&report, p.as_deref())?;
            return Ok(report.passed);
        }
        Commands::Check {
            src,
            output: path,
            min_text_height,
            contact_sheet,
        } => {
            let ir = load(&src)?;
            let r = noema_checker::check(&ir, min_text_height)?;
            if let Some(p) = contact_sheet {
                contact::save_flagged(&ir, &r, &p)?;
            }
            output(&r, path.as_deref())?;
            return Ok(r.passed());
        }
        Commands::InspectFrame(args) => args.run()?,
        Commands::InspectIr { src, time } => {
            let ir = load(&src)?;
            if let Some(t) = time {
                time_ok(t, &ir)?;
                let f = eval(&ir, t);
                output(&json!({"time":t,"camera":f.camera,"draws":f.draws}), None)?
            } else {
                output(
                    &json!({"schema":ir.ir_schema_version,"scene":ir.name,"duration":ir.duration,"viewport":ir.viewport,"content_hash":ir.content_hash,"font_manifest_sha256":ir.font_manifest_sha256,"beats":ir.beats,"cues":ir.cues,"parameters":ir.parameters,"barriers":ir.phrase_barriers,"assets":ir.assets.len(),"tracks":ir.tracks.len(),"diagnostics":ir.diagnostics}),
                    None,
                )?
            }
        }
        Commands::Preview {
            src,
            output: p,
            time,
            width,
            height,
            gpu,
        } => {
            let ir = load(&src)?;
            time_ok(time, &ir)?;
            let (w, h) = dimensions(&ir, width, height)?;
            if p.extension().is_some_and(|v| v == "html") {
                web::export(&ir, &p)?
            } else if gpu {
                #[cfg(feature = "gpu")]
                noema_render::gpu_png(&ir, time, w, h, &p).map_err(fail)?;
                #[cfg(not(feature = "gpu"))]
                return Err(fail("build with --features gpu to use Vello"));
            } else {
                noema_render::png(&ir, time, w, h, &p).map_err(fail)?;
            }
        }
        Commands::Export {
            src,
            output: p,
            width,
            height,
            fps,
            profile,
            audio,
            no_captions,
            render_budget_mib,
            manifest,
        } => {
            if manifest
                .as_deref()
                .is_some_and(|m| m == p || m == src.input)
            {
                return Err(fail("manifest must use a separate output path"));
            }
            let mut ir = load(&src)?;
            if no_captions {
                ir.captions.clear();
                ir.tracks.retain(|track| {
                    track
                        .keys
                        .first()
                        .is_none_or(|k| k.draw.semantic != "caption")
                });
            }
            let (w, h) = dimensions(&ir, width, height)?;
            use noema_render::VideoProfile::*;
            let profile = match profile {
                Profile::H264 => H264,
                Profile::Hardware => H264Hardware,
                Profile::H444 => H264_444,
                Profile::Prores => ProRes,
            };
            let clock = FrameClock::new(ir.duration, fps).map_err(fail)?;
            let cfg = noema_render::StreamConfig::default()
                .with_budget_mib(render_budget_mib)
                .map_err(fail)?;
            let stream =
                noema_render::video_with_config(&ir, w, h, fps, &p, audio.as_deref(), profile, cfg)
                    .map_err(fail)?;
            output(
                &json!({"scene_hash":ir.content_hash,"fps":fps,"frames":clock.frames,"width":w,"height":h,"scene_duration":ir.duration,"encoded_duration":clock.frames as f64 / f64::from(fps),"captions_enabled":!no_captions,"stream":stream.json()}),
                manifest.as_deref(),
            )?;
        }
        Commands::Migrate {
            input,
            corpus,
            output: path,
        } => {
            if let Some(dir) = corpus {
                if path.is_some() {
                    return Err(fail(
                        "--corpus validates in memory and cannot be combined with --output",
                    ));
                }
                let mut files = vec![];
                corpus_files(&dir, &mut files)?;
                files.sort();
                if files.is_empty() {
                    return Err(fail("no .noema scripts found"));
                }
                for f in &files {
                    noema_dsl::parse(&noema_dsl::migrate(&read(f)?)?)?;
                }
                output(&json!({"validated":files.len()}), None)?;
            } else {
                let p = input.ok_or_else(|| fail("provide a script or --corpus"))?;
                let s = noema_dsl::migrate(&read(&p)?)?;
                if let Some(p) = path {
                    save(&p, s.as_bytes())?;
                } else {
                    print!("{s}");
                }
            }
        }
        Commands::Patch {
            src,
            proposals,
            beat,
            plan,
            output: p,
        } => {
            let mut s = noema_dsl::parse(&read(&src.input)?)?;
            let a = anchors(&src)?;
            let mut ir = solve(&s, &a)?;
            let mut r = noema_checker::check(&ir, 12.)?;
            let plan = plan.map(|path| decode(&read(&path)?)).transpose()?;
            let evidence = |scene: &ResolvedScene| -> Result<bool> {
                if let Some(p) = &plan {
                    Ok(noema_checker::evidence::evaluate(scene, p, EXPORT_FPS)?.passed)
                } else {
                    Ok(true)
                }
            };
            let mut valid = evidence(&ir)?;
            let patches: Vec<noema_checker::SoftPatch> = if let Some(path) = proposals {
                decode(&read(&path)?)?
            } else {
                let name = beat.ok_or_else(|| fail("missing beat"))?;
                let b = s
                    .beats
                    .iter()
                    .find(|b| b.id == name && b.weights.len() == 2)
                    .ok_or_else(|| fail("expected a two-column beat"))?;
                let ratio = b.weights[0] / b.weights.iter().sum::<f64>();
                [-0.08, 0.08]
                    .into_iter()
                    .map(|delta| {
                        let left = (ratio + delta).clamp(0.15, 0.85);
                        noema_checker::SoftPatch {
                            beat: name.clone(),
                            weights: vec![left, 1. - left],
                        }
                    })
                    .collect()
            };
            if patches.len() > 2 {
                return Err(fail("advisor limited to two proposals"));
            }
            let mut decisions = vec![];
            for patch in patches {
                let mut candidate = s.clone();
                let result: Result<_> = (|| {
                    noema_checker::apply_patch(&mut candidate, patch)?;
                    let next = solve(&candidate, &a)?;
                    let report = noema_checker::check(&next, 12.)?;
                    let passed = evidence(&next)?;
                    Ok((next, report, passed))
                })();
                match result {
                    Ok((next, report, true))
                        if noema_checker::patch_passes(&r, &report)
                            && (!valid
                                || report.aesthetic_score > r.aesthetic_score
                                || report.hard_errors.len() < r.hard_errors.len()) =>
                    {
                        valid = true;
                        ir = next;
                        r = report;
                        s = candidate;
                        decisions.push(json!("accepted"));
                    }
                    Ok(_) => decisions.push(json!("rolled_back")),
                    Err(e) => decisions.push(json!({"rolled_back":e})),
                }
            }
            if !valid {
                return Err(fail("no layout passed the evidence plan"));
            }
            output(&ir, Some(&p))?;
            output(&decisions, None)?;
        }
        Commands::SkillRepair {
            original,
            candidate,
            beat,
            children,
            round,
            session,
            plan,
            output: p,
        } => {
            let source = read(&original)?;
            let candidate = read(&candidate)?;
            let plan = plan.map(|p| decode(&read(&p)?)).transpose()?;
            let dir = session.unwrap_or_else(|| p.with_file_name(".noema-repairs"));
            let round = repair::reserve(&dir, &repair::key(&source, &beat), round)?;
            let (ir, stats) =
                repair::verify(&source, &candidate, &beat, &children, round, plan.as_ref())?;
            output(&ir, Some(&p))?;
            output(&stats, None)?;
        }
        Commands::Serve { input, port } => web::serve(&input, port)?,
    }
    Ok(true)
}
fn main() {
    match run(App::parse().command) {
        Ok(true) => (),
        Ok(false) => std::process::exit(2),
        Err(e) => {
            let mut diagnostic = json!(e);
            diagnostic["dsl_span"] = json!({"beat_id":e.beat_id,"line":e.line,"col":e.col});
            eprintln!("{}", diagnostic);
            std::process::exit(1)
        }
    }
}
