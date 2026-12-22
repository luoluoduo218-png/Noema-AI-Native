use crate::parameters::Tracks;
use noema_ir::{
    ArrowLength, Beat, BeatTime, ChordProgram, ChordSpan, CueTime, Diagnostic, DistributionView,
    GeometryRecipe, MotionPlan, Point, Result, ScalarInput, ScalarProgram, SemanticScene,
    TransformSpan, Value,
};
use noema_math::{Expr, FieldKernel, SampledCurve};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Stroke {
    pub points: Vec<Point>,
    pub closed: bool,
    pub fill: bool,
}
pub struct Sampler {
    functions: BTreeMap<String, FieldKernel>,
}
fn error(message: impl Into<String>) -> Diagnostic {
    Diagnostic::error("E_PLOT", "Pass1_Math", message)
}
impl Sampler {
    pub fn new(scene: &SemanticScene) -> Result<Self> {
        let mut functions = BTreeMap::new();
        for (id, entity) in &scene.world {
            if let Value::Field {
                variables,
                expression,
                parameters,
            } = &entity.value
            {
                if matches!(variables.len(), 1 | 2) {
                    functions.insert(
                        id.clone(),
                        FieldKernel::new(variables, expression, parameters).map_err(error)?,
                    );
                }
            }
        }
        Ok(Self { functions })
    }

    pub fn register_motion(
        &self,
        scene: &SemanticScene,
        beat: &Beat,
        panels: &[crate::panels::Panel],
        times: &[CueTime],
        window: &BeatTime,
        [transition_start, first_sample]: [f64; 2],
        tracks: &Tracks,
        motion: &mut MotionPlan,
    ) -> Result<()> {
        let ranges: BTreeMap<_, _> = tracks
            .iter()
            .map(|(id, track)| {
                let initial = track.at(window.start);
                let bounds = track
                    .spans
                    .iter()
                    .filter(|span| span.end > window.start && span.start < window.end)
                    .fold([initial; 2], |[lo, hi], span| {
                        [
                            lo.min(span.from).min(span.to),
                            hi.max(span.from).max(span.to),
                        ]
                    });
                (id.clone(), bounds)
            })
            .collect();
        let camera_moves = beat
            .cues
            .iter()
            .flat_map(|cue| &cue.actions)
            .any(|action| matches!(action.kind.as_str(), "camera_frame" | "camera_zoom_to"));
        for panel in panels {
            let [left, top, width, height] = panel.rect;
            let origin = crate::geometry::centre(panel.rect);
            let clip = [left + 9., top + 9., width - 18., height - 18.];
            let mut occurrences = BTreeMap::new();
            for id in &panel.items {
                let occurrence = occurrences.entry(id).or_insert(0);
                let path = format!("view:{}/{id}/{occurrence}", panel.name);
                *occurrence += 1;
                let Some(Value::Geometry(recipe)) = scene.world.get(id).map(|entity| &entity.value)
                else {
                    continue;
                };
                let transforms = beat
                    .cues
                    .iter()
                    .zip(times)
                    .flat_map(|(cue, time)| cue.actions.iter().map(move |action| (action, time)))
                    .filter(|(a, _)| a.kind == "transform" && crate::world::matches(a, id))
                    .map(|(action, time)| {
                        let by = action
                            .by
                            .as_deref()
                            .ok_or_else(|| error("transform must have a matrix"))?;
                        Ok(TransformSpan {
                            start: time.start,
                            end: time.end,
                            matrix: crate::world::matrix(scene, by)?,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?;
                if let GeometryRecipe::Distribution {
                    model,
                    view:
                        DistributionView::Samples {
                            count,
                            seed,
                            layout,
                        },
                } = recipe
                {
                    if *layout != noema_math::SampleLayout::Staggered {
                        // A rank or a discrete draw can jump between baked keys. Sample the
                        // seeded distribution at the playback time to keep its support exact.
                        let spans = motion.samples.entry(path).or_default();
                        let same_view = spans.last().is_some_and(|prior| {
                            prior.end == window.start
                                && prior.origin == origin
                                && prior.clip == clip
                        });
                        spans.push(noema_ir::SampleSpan {
                            start: if same_view {
                                transition_start
                            } else {
                                first_sample
                            },
                            end: window.end,
                            origin,
                            clip,
                            model: (**model).clone(),
                            count: *count,
                            seed: *seed,
                            layout: *layout,
                            transforms,
                        });
                    }
                    continue;
                }
                if let Some((x, y, range, breaks)) = match recipe {
                    GeometryRecipe::Plot {
                        function,
                        range,
                        breaks,
                    }
                    | GeometryRecipe::Area {
                        function,
                        range,
                        breaks,
                    } => Some((None, function, range, breaks)),
                    GeometryRecipe::Parametric {
                        components,
                        range,
                        breaks,
                    } => Some((Some(&components[0]), &components[1], range, breaks)),
                    _ => None,
                } {
                    let field = |id: &String| {
                        self.functions
                            .get(id)
                            .ok_or_else(|| error(format!("unknown function '{id}'")))
                    };
                    let x = x.map(field).transpose()?;
                    let y = field(y)?;
                    let functions = || x.into_iter().chain([y]);
                    let changing = functions().any(|f| {
                        f.parameters()
                            .keys()
                            .any(|name| ranges.get(name).is_some_and(|r| r[0] != r[1]))
                    });
                    if changing || !transforms.is_empty() || camera_moves {
                        let mut connected = breaks.is_empty();
                        for f in functions() {
                            connected &= f
                                .curve_component(&BTreeMap::new())
                                .map_err(error)?
                                .continuous_over(*range, &ranges);
                        }
                        // A bound ruler must agree with its numeric readout between baked keys.
                        if !connected || changing {
                            motion
                                .plots
                                .entry(path)
                                .or_default()
                                .push(noema_ir::PlotSpan {
                                    start: transition_start,
                                    end: window.end,
                                    origin,
                                    clip,
                                    x: x.cloned(),
                                    y: y.clone(),
                                    range: *range,
                                    breaks: breaks.clone(),
                                    area: matches!(recipe, GeometryRecipe::Area { .. }),
                                    transforms,
                                });
                        }
                    }
                    continue;
                }
                let (name, at, step) = match recipe {
                    GeometryRecipe::Secant { function, at, step } => (function, at, Some(step)),
                    GeometryRecipe::Tangent { function, at } => (function, at, None),
                    _ => continue,
                };
                let scalar = |input: &ScalarInput| -> Result<ScalarProgram> {
                    Ok(ScalarProgram {
                        expr: Expr::parse(&input.expression).map_err(error)?,
                        constants: input.constants.clone(),
                    })
                };
                let program = ChordProgram {
                    function: self
                        .functions
                        .get(name)
                        .ok_or_else(|| error(format!("unknown function '{name}'")))?
                        .clone(),
                    at: scalar(at)?,
                    step: step.map(scalar).transpose()?,
                };
                let spans = motion.chords.entry(path).or_default();
                let same_view = spans.last().is_some_and(|prior| {
                    prior.end == window.start && prior.origin == origin && prior.clip == clip
                });
                spans.push(ChordSpan {
                    start: if same_view {
                        transition_start
                    } else {
                        first_sample
                    },
                    end: window.end,
                    origin,
                    clip,
                    program,
                    transforms,
                });
            }
        }
        Ok(())
    }

    pub fn sample(
        &self,
        recipe: &GeometryRecipe,
        tracks: &Tracks,
        time: f64,
    ) -> Result<Vec<Stroke>> {
        self.sample_with_report(recipe, tracks, time)
            .map(|(paths, _)| paths)
    }

    pub fn sample_with_report(
        &self,
        recipe: &GeometryRecipe,
        tracks: &Tracks,
        time: f64,
    ) -> Result<(Vec<Stroke>, usize)> {
        let mut omitted = 0;
        let variables: BTreeMap<_, _> = tracks
            .iter()
            .map(|(id, track)| (id.clone(), track.at(time)))
            .collect();
        let read = |input: &ScalarInput| -> Result<f64> {
            let mut values = input.constants.clone();
            values.extend(variables.clone());
            Expr::parse(&input.expression)
                .and_then(|e| e.eval(&values))
                .map_err(error)
        };
        let lookup = |id: &str| {
            self.functions
                .get(id)
                .ok_or_else(|| error(format!("unknown 1D function '{id}'")))
        };
        let paths = match recipe {
            GeometryRecipe::Distribution { model, view } => {
                let distribution = model.distribution(&variables).map_err(error)?;
                match view {
                    DistributionView::Density { range } => distribution
                        .density_paths(*range)
                        .map_err(error)?
                        .into_iter()
                        .map(line)
                        .collect(),
                    DistributionView::Samples {
                        count,
                        seed,
                        layout,
                    } => distribution
                        .sample_layout(*count, *seed, *layout)
                        .map_err(error)?
                        .into_iter()
                        .map(|point| line(vec![point]))
                        .collect(),
                }
            }
            GeometryRecipe::Parametric {
                components,
                range,
                breaks,
            } => {
                let x = lookup(&components[0])?;
                let y = lookup(&components[1])?;
                let sampled =
                    noema_ir::sample_plot(Some(x), y, *range, breaks, &variables).map_err(error)?;
                omitted = sampled.omitted_intervals;
                curve_strokes(sampled, false, "parametric curve")?
            }
            GeometryRecipe::VectorField {
                components,
                x,
                y,
                samples,
                length,
            } => {
                let fx = lookup(&components[0])?;
                let fy = lookup(&components[1])?;
                let mut output = Vec::new();
                let width = (x[1] - x[0]) / (samples - 1) as f64;
                let height = (y[1] - y[0]) / (samples - 1) as f64;
                let cell_length = width.min(height) * 0.77;
                for row in 0..*samples {
                    for col in 0..*samples {
                        let p = [x[0] + col as f64 * width, y[0] + row as f64 * height];
                        let (Ok(a), Ok(b)) = (
                            fx.evaluate_with(&p, &variables),
                            fy.evaluate_with(&p, &variables),
                        ) else {
                            continue;
                        };
                        let magnitude = libm::hypot(a, b);
                        if !magnitude.is_finite() || magnitude == 0. {
                            continue;
                        }
                        let unit = [a / magnitude, b / magnitude];
                        let size = match length {
                            ArrowLength::Compressed => cell_length * magnitude / (1. + magnitude),
                            ArrowLength::Direction => cell_length,
                            ArrowLength::Proportional { scale } => scale * magnitude,
                        };
                        let head = [p[0] + unit[0] * size / 2., p[1] + unit[1] * size / 2.];
                        let tail = [p[0] - unit[0] * size / 2., p[1] - unit[1] * size / 2.];
                        let shoulder = [
                            head[0] - 0.34 * size * unit[0],
                            head[1] - 0.34 * size * unit[1],
                        ];
                        let left = [
                            shoulder[0] - 0.16 * size * unit[1],
                            shoulder[1] + 0.16 * size * unit[0],
                        ];
                        let right = [
                            shoulder[0] + 0.16 * size * unit[1],
                            shoulder[1] - 0.16 * size * unit[0],
                        ];
                        output.extend([line(vec![tail, head]), line(vec![left, head, right])]);
                    }
                }
                output
            }
            GeometryRecipe::InfiniteLine { from, to } => vec![line(vec![*from, *to])],
            GeometryRecipe::PointSet { points } => {
                points.iter().map(|point| line(vec![*point])).collect()
            }
            GeometryRecipe::PolygonSet { paths, fill } => paths
                .iter()
                .map(|points| Stroke {
                    points: points.clone(),
                    closed: true,
                    fill: *fill,
                })
                .collect(),
            GeometryRecipe::Axes { x, y, step, .. } => {
                let mut strokes = Vec::new();
                for axis in axes(*x, *y) {
                    strokes.push(line(axis.range.map(|v| axis.point(v, 0.)).to_vec()));
                    strokes.extend(axis.ticks(*step).map(|(_, v)| line(axis.mark(v).to_vec())));
                }
                strokes
            }
            GeometryRecipe::Stroke {
                points,
                closed,
                fill,
            } => vec![Stroke {
                points: points.clone(),
                closed: *closed,
                fill: *fill,
            }],
            GeometryRecipe::Plot {
                function,
                range,
                breaks,
            }
            | GeometryRecipe::Area {
                function,
                range,
                breaks,
            } => {
                let y = lookup(function)?;
                let sampled =
                    noema_ir::sample_plot(None, y, *range, breaks, &variables).map_err(error)?;
                omitted = sampled.omitted_intervals;
                curve_strokes(
                    sampled,
                    matches!(recipe, GeometryRecipe::Area { .. }),
                    function,
                )?
            }
            GeometryRecipe::Secant { function, at, .. }
            | GeometryRecipe::Tangent { function, at } => {
                let f = lookup(function)?;
                let x = read(at)?;
                let dx = match recipe {
                    GeometryRecipe::Secant { step, .. } => read(step)?,
                    _ => 0.,
                };
                let chord = noema_ir::chord(f, x, dx, &variables).map_err(error)?;
                let mut marks = vec![line(vec![chord.first])];
                if matches!(recipe, GeometryRecipe::Secant { .. }) {
                    marks.push(line(vec![chord.second.unwrap_or(chord.first)]));
                }
                marks.push(line(chord.line.to_vec()));
                marks
            }
            GeometryRecipe::Riemann {
                function,
                range,
                count,
            } => {
                let f = lookup(function)?;
                let count = read(count)?.round();
                if !(1.0..=256.).contains(&count) {
                    return Err(error("Riemann count must round to an integer in 1..256"));
                }
                let width = (range[1] - range[0]) / count;
                (0..count as usize)
                    .map(|i| {
                        let a = range[0] + i as f64 * width;
                        let b = a + width;
                        let h = f
                            .evaluate_with(&[(a + b) / 2.], &variables)
                            .map_err(error)?;
                        Ok(Stroke {
                            points: vec![[a, 0.], [a, h], [b, h], [b, 0.]],
                            closed: true,
                            fill: true,
                        })
                    })
                    .collect::<Result<_>>()?
            }
        };
        if paths
            .iter()
            .flat_map(|p| &p.points)
            .flatten()
            .any(|v| !v.is_finite())
        {
            return Err(error("generated chart geometry is not finite"));
        }
        Ok((paths, omitted))
    }
}

fn line(points: Vec<Point>) -> Stroke {
    Stroke {
        points,
        closed: false,
        fill: false,
    }
}
fn curve_strokes(curve: SampledCurve, fill: bool, name: &str) -> Result<Vec<Stroke>> {
    if curve.paths.is_empty() {
        return Err(error(format!(
            "'{name}' has no finite connected segment in the plot interval"
        )));
    }
    Ok(curve
        .paths
        .into_iter()
        .map(|mut points| {
            if fill {
                noema_ir::close_to_baseline(&mut points);
            }
            Stroke {
                points,
                closed: fill,
                fill,
            }
        })
        .collect())
}

pub(crate) struct Axis {
    pub range: [f64; 2],
    pub vertical: bool,
    pub intersection: Option<f64>,
    crossing: f64,
    radius: f64,
}

impl Axis {
    pub fn point(&self, value: f64, offset: f64) -> Point {
        let cross = self.crossing + offset;
        if self.vertical {
            [cross, value]
        } else {
            [value, cross]
        }
    }

    pub fn mark(&self, value: f64) -> [Point; 2] {
        [
            self.point(value, -self.radius),
            self.point(value, self.radius),
        ]
    }

    pub fn ticks(&self, step: f64) -> impl Iterator<Item = (f64, f64)> {
        // Roundoff at an exact endpoint must neither drop decimal ticks nor extend tiny axes.
        let [lo, hi] = self.range.map(|v| v / step);
        let tolerance = |v: f64| (4. * f64::EPSILON * v.abs()).min(1e-8);
        let first = (lo - tolerance(lo)).ceil();
        (0..=128)
            .map(move |i| first + f64::from(i))
            .take_while(move |&n| n <= hi + tolerance(hi))
            .map(move |n| (n, n * step))
    }
}

pub(crate) fn axes(x: [f64; 2], y: Option<[f64; 2]>) -> impl Iterator<Item = Axis> {
    let height = y.map_or(x[1] - x[0], |v| v[1] - v[0]);
    std::iter::once(Axis {
        range: x,
        vertical: false,
        intersection: y.map(|_| 0_f64.clamp(x[0], x[1])),
        crossing: y.map_or(0., |v| 0_f64.clamp(v[0], v[1])),
        radius: height * 0.012,
    })
    .chain(y.map(|range| Axis {
        range,
        vertical: true,
        intersection: Some(0_f64.clamp(range[0], range[1])),
        crossing: 0_f64.clamp(x[0], x[1]),
        radius: (x[1] - x[0]) * 0.012,
    }))
}
