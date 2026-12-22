use super::*;
use clap::{ArgGroup, Args};
use std::io::BufWriter;

#[derive(Clone, Copy, ValueEnum)]
enum Space {
    World,
    Panel,
}

#[derive(Args)]
#[command(group(ArgGroup::new("sample").required(true).args(["time","frame","range"])))]
pub(crate) struct FrameArgs {
    #[command(flatten)]
    src: Input,
    /// Exact scene time in seconds, including the mathematical endpoint
    #[arg(long)]
    time: Option<f64>,
    /// Zero-based frame number
    #[arg(long)]
    frame: Option<usize>,
    /// Stream JSONL for all frames or a half-open START..END frame range
    #[arg(long)]
    range: Option<String>,
    #[arg(long, default_value_t=EXPORT_FPS)]
    fps: u32,
    /// Comma-separated DSL entity IDs
    #[arg(long, value_delimiter = ',', required = true)]
    select: Vec<String>,
    /// Return this view's instances only
    #[arg(long)]
    view: Option<String>,
    /// Coordinate system for sampled paths
    #[arg(long, value_enum, default_value_t=Space::World)]
    space: Space,
}

fn write_line(out: &mut impl Write, value: &serde_json::Value) -> Result<()> {
    serde_json::to_writer(&mut *out, value).map_err(|e| fail(e.to_string()))?;
    writeln!(out).map_err(|e| fail(e.to_string()))
}

impl FrameArgs {
    pub(crate) fn run(self) -> Result<()> {
        let ir = load(&self.src)?;
        let clock = FrameClock::new(ir.duration, self.fps).map_err(fail)?;
        let query = FrameQuery::new(
            &ir,
            clock,
            &self.select,
            self.view.as_deref(),
            match self.space {
                Space::World => CoordinateSpace::World,
                Space::Panel => CoordinateSpace::Panel,
            },
        );
        let mut out = BufWriter::new(io::stdout().lock());
        if let Some(range) = self.range {
            let (start, end) = if range == "all" {
                (0, clock.frames)
            } else {
                let (a, b) = range
                    .split_once("..")
                    .ok_or_else(|| fail("expected --range all or START..END (exclusive)"))?;
                let parse = |s: &str| {
                    s.parse::<usize>()
                        .map_err(|_| fail("range bounds must be nonnegative frame indices"))
                };
                (parse(a)?, parse(b)?)
            };
            if start >= end || end > clock.frames {
                return Err(fail(format!(
                    "range must satisfy 0 <= START < END <= {}",
                    clock.frames
                )));
            }
            write_line(&mut out, &query.header())?;
            let mut previous = BTreeMap::new();
            for n in start..end {
                let mut row = query.at(clock.time(n).unwrap()).map_err(fail)?;
                for (id, r) in row["readings"].as_object_mut().unwrap() {
                    if !matches!(r["kind"].as_str(), Some("axes" | "curve")) {
                        continue;
                    }
                    let views = r.as_object_mut().unwrap().remove("views").unwrap();
                    let (revision, changed) = match previous.get(id) {
                        Some((last, prior)) if *prior == views => (*last, false),
                        _ => (n, true),
                    };
                    if changed {
                        write_line(
                            &mut out,
                            &json!({"type":"data","entity":id,"revision":revision,"views":views}),
                        )?;
                        previous.insert(id.clone(), (revision, views));
                    }
                    r["data_ref"] = json!(revision);
                }
                write_line(&mut out, &row)?;
            }
        } else {
            let t = match self.frame {
                Some(n) => clock
                    .time(n)
                    .ok_or_else(|| fail(format!("frame must be in 0..{}", clock.frames)))?,
                None => self.time.expect("required sample argument"),
            };
            write_line(&mut out, &query.at(t).map_err(fail)?)?;
        }
        out.flush().map_err(|e| fail(e.to_string()))
    }
}
