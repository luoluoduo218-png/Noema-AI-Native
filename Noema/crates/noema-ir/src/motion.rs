//! Compiled numeric recipes that can be evaluated directly at a playback timestamp.
use crate::{Draw, ParameterTrack, Point, Rect, Shape};
use noema_math::{Expr, FieldKernel, Matrix2};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MotionPlan {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub callouts: BTreeMap<String, crate::CalloutBinding>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub contours: BTreeMap<String, crate::ContourProgram>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub samples: BTreeMap<String, Vec<crate::SampleSpan>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub plots: BTreeMap<String, Vec<crate::PlotSpan>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pointers: BTreeMap<String, crate::PointerBinding>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub chords: BTreeMap<String, Vec<ChordSpan>>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub linear: BTreeSet<String>,
}

impl MotionPlan {
    pub fn is_empty(&self) -> bool {
        self.callouts.is_empty()
            && self.samples.is_empty()
            && self.contours.is_empty()
            && self.plots.is_empty()
            && self.pointers.is_empty()
            && self.chords.is_empty()
            && self.linear.is_empty()
    }

    pub(crate) fn valid(&self, duration: f64) -> bool {
        self.callouts
            .iter()
            .all(|(path, binding)| binding.valid(path, duration))
            && self.samples.iter().all(|(id, spans)| {
                !id.is_empty()
                    && !spans.is_empty()
                    && spans.windows(2).all(|pair| pair[0].end <= pair[1].start)
                    && spans.iter().all(|s| s.valid(duration))
            })
            && self.plots.iter().all(|(id, spans)| {
                !id.is_empty()
                    && !spans.is_empty()
                    && spans.windows(2).all(|pair| pair[0].end <= pair[1].start)
                    && spans.iter().all(|s| s.valid(duration))
            })
            && self.chords.iter().all(|(id, spans)| {
                !id.is_empty()
                    && !spans.is_empty()
                    && spans.windows(2).all(|pair| pair[0].end <= pair[1].start)
                    && spans.iter().all(|s| {
                        s.start >= 0.
                            && s.end >= s.start
                            && s.end <= duration + 1e-9
                            && s.clip[2] > 0.
                            && s.clip[3] > 0.
                            && s.transforms.iter().all(|view| {
                                view.start >= 0.
                                    && view.end >= view.start
                                    && view.end <= duration + 1e-9
                            })
                    })
            })
    }

    pub(crate) fn chord<'a>(&'a self, path: &str, time: f64) -> Option<(&'a ChordSpan, ChordPart)> {
        if self.chords.is_empty() {
            return None;
        }
        let (base, part) = if let Some(base) = path.strip_suffix("/point/0") {
            (base, ChordPart::First)
        } else if let Some(base) = path.strip_suffix("/point/1") {
            (base, ChordPart::Second)
        } else if let Some(base) = path.strip_suffix("/stroke/2/0") {
            (base, ChordPart::Line { secant: true })
        } else if let Some(base) = path.strip_suffix("/stroke/1/0") {
            (base, ChordPart::Line { secant: false })
        } else {
            return None;
        };
        let spans = self.chords.get(base)?;
        let i = spans.partition_point(|s| s.start <= time);
        let span = i.checked_sub(1).and_then(|j| spans.get(j))?;
        (time <= span.end).then_some((span, part))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScalarProgram {
    pub expr: Expr,
    pub constants: BTreeMap<String, f64>,
}

impl ScalarProgram {
    pub fn value(&self, parameters: &BTreeMap<String, f64>) -> Result<f64, String> {
        let mut bindings = self.constants.clone();
        bindings.extend(parameters.iter().map(|(key, value)| (key.clone(), *value)));
        self.expr.eval(&bindings)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChordProgram {
    pub function: FieldKernel,
    pub at: ScalarProgram,
    pub step: Option<ScalarProgram>,
}

#[derive(Debug, Clone, Copy)]
pub struct Chord {
    pub first: Point,
    pub second: Option<Point>,
    pub line: [Point; 2],
}

impl ChordProgram {
    pub fn evaluate(&self, parameters: &BTreeMap<String, f64>) -> Result<Chord, String> {
        let x = self.at.value(parameters)?;
        let dx = self
            .step
            .as_ref()
            .map(|step| step.value(parameters))
            .transpose()?
            .unwrap_or(0.);
        chord(&self.function, x, dx, parameters)
    }
}

pub fn chord(
    f: &FieldKernel,
    x: f64,
    dx: f64,
    parameters: &BTreeMap<String, f64>,
) -> Result<Chord, String> {
    let y = f.evaluate_with(&[x], parameters)?;
    let x1 = x + dx;
    let (second, slope) = if x1 == x {
        (
            None,
            *f.gradient_with(&[x], parameters)?
                .first()
                .ok_or("chord needs a one-coordinate function")?,
        )
    } else {
        let y1 = f.evaluate_with(&[x1], parameters)?;
        (Some([x1, y1]), (y1 - y) / (x1 - x))
    };
    let mut line = [[x - 1.45, y - slope * 1.45], [x + 1.45, y + slope * 1.45]];
    // Long secants still contain both of their defining points.
    if let Some(p) = second {
        if p[0] < line[0][0] {
            line[0] = p;
        }
        if p[0] > line[1][0] {
            line[1] = p;
        }
    }
    if !slope.is_finite() || line.iter().flatten().any(|n| !n.is_finite()) {
        return Err("non-finite chord geometry".into());
    }
    Ok(Chord {
        first: [x, y],
        second,
        line,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChordSpan {
    pub start: f64,
    pub end: f64,
    pub origin: Point,
    pub clip: Rect,
    pub program: ChordProgram,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transforms: Vec<TransformSpan>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TransformSpan {
    pub start: f64,
    pub end: f64,
    pub matrix: Matrix2,
}

pub fn cue_progress(t: f64, start: f64, end: f64) -> f64 {
    if end <= start {
        return if t < start { 0. } else { 1. };
    }
    crate::smooth(((t - start) / (end - start)).clamp(0., 1.)).clamp(0., 1.)
}

#[derive(Clone, Copy)]
pub(crate) enum ChordPart {
    First,
    Second,
    Line { secant: bool },
}

impl ChordSpan {
    pub(crate) fn shape(
        &self,
        part: ChordPart,
        camera: [f64; 3],
        tracks: &BTreeMap<String, ParameterTrack>,
        t: f64,
        draw: &Draw,
    ) -> Option<Shape> {
        let variables = tracks
            .iter()
            .map(|(name, track)| (name.clone(), track.at(t)))
            .collect();
        let chord = self.program.evaluate(&variables).ok()?;
        let scale = libm::exp(camera[2]);
        let origin = self.origin;
        let transform = self.transforms.iter().fold(Matrix2::I, |current, view| {
            view.matrix
                .from_identity(cue_progress(t, view.start, view.end))
                .multiply(current)
        });
        let project = |p: Point| {
            let p = transform.apply(p);
            [
                origin[0] + (p[0] - camera[0]) * scale,
                origin[1] - (p[1] - camera[1]) * scale,
            ]
        };
        let clip = self.clip;
        match (part, &draw.shape) {
            (ChordPart::First | ChordPart::Second, Shape::Circle { radius, .. }) => {
                let center = project(if matches!(part, ChordPart::First) {
                    chord.first
                } else {
                    chord.second?
                });
                (0..2)
                    .all(|k| {
                        center[k] - radius >= clip[k] && center[k] + radius <= clip[k] + clip[k + 2]
                    })
                    .then_some(Shape::Circle {
                        center,
                        radius: *radius,
                    })
            }
            (ChordPart::Line { secant }, Shape::Polyline { width, .. })
                if secant == self.program.step.is_some() =>
            {
                let [a, b] = chord.line.map(project);
                let (a, b) = clip_segment(a, b, clip)?;
                Some(Shape::Polyline {
                    points: vec![a, b],
                    width: *width,
                    closed: false,
                    fill: false,
                })
            }
            _ => None,
        }
    }
}

/// Clip a mathematical segment against the camera panel using slab intervals.
pub fn clip_segment(a: Point, b: Point, rect: Rect) -> Option<(Point, Point)> {
    let mut lo = 0_f64;
    let mut hi = 1_f64;
    for k in 0..2 {
        let d = b[k] - a[k];
        if d.abs() < 1e-14 {
            if a[k] < rect[k] || a[k] > rect[k] + rect[k + 2] {
                return None;
            }
        } else {
            let u = (rect[k] - a[k]) / d;
            let v = (rect[k] + rect[k + 2] - a[k]) / d;
            lo = lo.max(u.min(v));
            hi = hi.min(u.max(v));
        }
    }
    (lo <= hi).then(|| {
        let p = |u: f64| std::array::from_fn(|k| a[k] + u * (b[k] - a[k]));
        (p(lo), p(hi))
    })
}
