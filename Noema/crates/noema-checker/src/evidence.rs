//! Authored, falsifiable observations on the actual export clock.
use noema_ir::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub version: u32,
    pub question: String,
    pub transfer: String,
    pub goals: Vec<Goal>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Goal {
    during: String,
    entity: String,
    view: Option<String>,
    at: At,
    #[serde(default)]
    skip_seconds: f64,
    condition: Rule,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum At {
    First,
    Middle,
    Last,
    All,
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Rule {
    Visible,
    SameLine,
    SignedLabel,
    LengthRatio { measure_cue: String },
    SignedScale { value: f64 },
    Distinct,
    Merge,
    Readout { value: f64, tolerance: f64 },
    Slope { readout: String },
    Endpoint { readout: String, axis: ReadAxis },
}
fn error(msg: impl Into<String>) -> Diagnostic {
    Diagnostic::error("E_PLAN", "Evidence", msg)
}
#[derive(Serialize)]
pub struct Evidence {
    pub passed: bool,
    pub scene_hash: String,
    pub fps: u32,
    pub results: Vec<Json>,
}
pub fn evaluate(ir: &ResolvedScene, plan: &Plan, fps: u32) -> Result<Evidence> {
    validate(ir)?;
    if plan.version != 1
        || plan.question.trim().is_empty()
        || plan.transfer.trim().is_empty()
        || !(1..=64).contains(&plan.goals.len())
        || !(1..=240).contains(&fps)
    {
        return Err(error(
            "Expected version 1, a question, a transfer question, 1–64 goals and 1–240 fps",
        ));
    }
    let clock = FrameClock::new(ir.duration, fps).map_err(error)?;
    let mut out = Evidence {
        passed: true,
        scene_hash: ir.content_hash.clone(),
        fps,
        results: vec![],
    };
    let mut budget = 24000;
    #[derive(Default)]
    struct Observations {
        first_failure: Option<Json>,
        min: Option<f64>,
        max: Option<f64>,
        samples: usize,
    }
    // Sort lightweight observation indices. Hold just one evaluated frame even
    // when many goals cover the same window or are supplied out of order.
    let mut schedule = Vec::new();
    let mut groups = Vec::with_capacity(plan.goals.len());
    for (index, g) in plan.goals.iter().enumerate() {
        if let Rule::Readout { tolerance, .. } = g.condition {
            if tolerance < 0. {
                return Err(error("Negative tolerance"));
            }
        }
        let mut windows = ir
            .cues
            .iter()
            .filter(|c| c.id == g.during)
            .map(|c| (c.start, c.end))
            .chain(
                ir.beats
                    .iter()
                    .filter(|b| b.id == g.during)
                    .map(|b| (b.start, b.end)),
            );
        let Some((start, end)) = windows.next() else {
            return Err(error(format!("Unknown beat or cue {}", g.during)));
        };
        if windows.next().is_some() {
            return Err(error(format!("Ambiguous window {}", g.during)));
        }
        if g.skip_seconds < 0. {
            return Err(error("Negative skip"));
        }
        let lo = clock.first_at_or_after(start + g.skip_seconds);
        let hi = clock.first_at_or_after(end);
        if hi <= lo {
            return Err(error("No export frame in window"));
        }
        let range = match g.at {
            At::First => lo..lo + 1,
            At::Middle => (lo + (hi - lo) / 2)..(lo + (hi - lo) / 2 + 1),
            At::Last => hi - 1..hi,
            At::All => lo..hi,
        };
        if range.len() > budget {
            return Err(error("Plan exceeds 24000 observations"));
        }
        budget -= range.len();
        let query = FrameQuery::new(
            ir,
            clock,
            std::slice::from_ref(&g.entity),
            g.view.as_deref(),
            CoordinateSpace::World,
        );
        groups.push((
            query,
            g,
            Observations {
                samples: range.len(),
                ..Default::default()
            },
        ));
        schedule.extend(range.map(|frame| (frame, index)));
    }
    schedule.sort_unstable();
    for batch in schedule.chunk_by(|a, b| a.0 == b.0) {
        let frame = batch[0].0;
        let time = clock.time(frame).unwrap();
        let scene = eval(ir, time);
        for &(_, index) in batch {
            let (query, g, obs) = &mut groups[index];
            let result = observe(ir, query, g, time, &scene);
            if let Some((x, _)) = result {
                obs.min = Some(obs.min.map_or(x, |old| x.min(old)));
                obs.max = Some(obs.max.map_or(x, |old| x.max(old)));
            }
            if !matches!(result, Some((_, true))) && obs.first_failure.is_none() {
                obs.first_failure = Some(
                    json!({"frame":frame,"time":time,"actual":result.map(|r|r.0),
                    "reason":if result.is_some(){"condition_failed"}else{"missing_or_ambiguous_evidence"}}),
                );
                out.passed = false;
            }
        }
    }
    for (_, g, obs) in groups {
        out.results.push(json!({"goal":g,"samples":obs.samples,"min":obs.min,"max":obs.max,"first_failure":obs.first_failure,"passed":obs.first_failure.is_none()}));
    }
    Ok(out)
}
fn view(d: &Draw) -> Option<&str> {
    Some(d.id.instance_path.strip_prefix("view:")?.split_once('/')?.0)
}
fn line(d: &Draw) -> Option<(Point, Point)> {
    if let Shape::Line { a, b, .. } = d.shape {
        Some((a, b))
    } else {
        None
    }
}
fn diff(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn norm(a: Point) -> f64 {
    libm::hypot(a[0], a[1])
}
fn unique<T>(mut it: impl Iterator<Item = T>) -> Option<T> {
    let item = it.next()?;
    it.next().is_none().then_some(item)
}
fn observe(
    ir: &ResolvedScene,
    q: &FrameQuery<'_>,
    g: &Goal,
    time: f64,
    frame: &FrameScene,
) -> Option<(f64, bool)> {
    let active = || {
        frame
            .draws
            .iter()
            .filter(|d| d.opacity * f64::from(d.color[3]) >= 25.5)
    };
    let selected = || {
        active().filter(|d| {
            d.id.math_id == g.entity && g.view.as_deref().is_none_or(|v| view(d) == Some(v))
        })
    };
    let value = |id: &str| -> Option<f64> {
        let x = ir.read_value(id, time)?;
        let mut digits = active()
            .filter(|d| {
                d.id.math_id == id
                    && d.semantic == "readout_digit"
                    && (id != g.entity || g.view.as_deref().is_none_or(|v| view(d) == Some(v)))
            })
            .collect::<Vec<_>>();
        digits.sort_by_key(|d| d.id.instance_path.rsplit('/').next()?.parse::<usize>().ok());
        let text = digits
            .iter()
            .map(|d| {
                if let Shape::Asset { key, .. } = &d.shape {
                    key.chars().last()
                } else {
                    None
                }
            })
            .collect::<Option<String>>()?;
        (x.is_finite() && text == format!("{x:.2}")).then_some(x)
    };
    let measures = &ir.frame_semantics.measures;
    match &g.condition {
        Rule::Visible => {
            let eq = format!("eq:{}", g.entity);
            let n = active()
                .filter(|d| {
                    d.semantic != "label"
                        && g.view.as_deref().is_none_or(|v| view(d) == Some(v))
                        && (d.id.math_id == g.entity
                            || (d.semantic == "formula"
                                && d.id.instance_path.split('/').any(|part| part == eq)))
                })
                .count();
            Some((n as f64, n > 0))
        }
        Rule::SameLine => {
            let shaft = unique(selected().filter(|d| d.semantic == "vector"))?;
            let (a, b) = line(shaft)?;
            let span = format!("span_line({})", g.entity);
            let (p, r) = line(unique(active().filter(|d| {
                d.id.math_id == span && d.semantic == "curve" && view(d) == view(shaft)
            }))?)?;
            let u = diff(r, p);
            if norm(u) < 1e-6 || norm(diff(a, b)) < 1e-6 {
                return None;
            }
            let dist = |v: Point| (v[0] * u[1] - v[1] * u[0]).abs() / norm(u);
            let gap = dist(diff(a, p)).max(dist(diff(b, p)));
            Some((gap, gap < 0.01))
        }
        Rule::SignedLabel => {
            let label =
                unique(selected().filter(|d| d.id.instance_path.ends_with("/annotation/measure")))?;
            let binding = unique(measures.iter().filter(|m| {
                m.vector == g.entity
                    && Some(m.view.as_str()) == view(label)
                    && ir.cues.iter().any(|c| {
                        c.id == m.cue && c.beat_id == m.beat && c.start <= time && time < c.end
                    })
            }))?;
            Some((
                binding.value,
                binding.verified
                    && selected().any(|d| d.semantic == "vector" && view(d) == view(label)),
            ))
        }
        Rule::LengthRatio { .. } | Rule::SignedScale { .. } => {
            let scale =
                match &g.condition {
                    Rule::SignedScale { value } => *value,
                    Rule::LengthRatio { measure_cue } => {
                        unique(measures.iter().filter(|m| {
                            m.vector == g.entity && m.cue == *measure_cue && m.verified
                        }))?
                        .value
                    }
                    _ => unreachable!(),
                };
            let delta = |name: &str| {
                let (a, b) =
                    line(unique(selected().filter(|d| {
                        d.semantic == "vector" && view(d) == Some(name)
                    }))?)?;
                Some(diff(b, a))
            };
            let before = delta("before")?;
            let after = delta("after")?;
            if norm(before) < 1e-6 {
                return None;
            }
            let ratio = (after[0] * before[0] + after[1] * before[1]) / norm(before).powi(2);
            let expected = before.map(|x| x * scale);
            Some((ratio, norm(diff(expected, after)) < 0.01))
        }
        Rule::Distinct | Rule::Merge => {
            let points = selected()
                .filter(|d| d.semantic == "point")
                .filter_map(|d| {
                    if let Shape::Circle { center, radius, .. } = d.shape {
                        Some((center, radius))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            let [(a, r), (b, s)] = points.as_slice() else {
                return None;
            };
            let gap = norm(diff(*a, *b)) - r - s;
            Some((
                gap,
                if matches!(g.condition, Rule::Distinct) {
                    gap > 0.
                } else {
                    gap <= 0.
                },
            ))
        }
        Rule::Readout {
            value: expected,
            tolerance,
        } => {
            let x = value(&g.entity)?;
            Some((x, (x - expected).abs() <= *tolerance))
        }
        Rule::Slope { readout } | Rule::Endpoint { readout, .. } => {
            let state = q.at(time).ok()?;
            let v = unique(
                state["readings"][&g.entity]["views"]
                    .as_array()?
                    .iter()
                    .filter(|v| v["visible"] == true),
            )?;
            let x = if let Rule::Endpoint { axis, .. } = g.condition {
                v["segments"].as_array()?.last()?.as_array()?.last()?
                    [if axis == ReadAxis::X { 0 } else { 1 }]
                .as_f64()?
            } else {
                v["definition"]["slope"].as_f64()?
            };
            Some((x, (x - value(readout)?).abs() < 1e-6))
        }
    }
}
