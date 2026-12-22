//! Sampling and clipping for plots whose connected branches can change during playback.
use crate::{
    clip_segment, cue_progress, Draw, MotionPlan, ParameterTrack, Point, Rect, Shape, TransformSpan,
};
use noema_math::{sample_curve, FieldKernel, Matrix2, SampledCurve};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlotSpan {
    pub start: f64,
    pub end: f64,
    pub origin: Point,
    pub clip: Rect,
    pub x: Option<FieldKernel>,
    pub y: FieldKernel,
    pub range: [f64; 2],
    pub breaks: Vec<f64>,
    pub area: bool,
    pub transforms: Vec<TransformSpan>,
}

pub fn sample_plot(
    x: Option<&FieldKernel>,
    y: &FieldKernel,
    range: [f64; 2],
    breaks: &[f64],
    values: &BTreeMap<String, f64>,
) -> Result<SampledCurve, String> {
    let count = if x.is_some() && breaks.is_empty() {
        33
    } else {
        97
    };
    let x = x.map(|f| f.curve_component(values)).transpose()?;
    Ok(sample_curve(
        x,
        y.curve_component(values)?,
        range,
        count,
        breaks,
    ))
}

pub fn close_to_baseline(points: &mut Vec<Point>) {
    let first = points[0][0];
    let last = points.last().unwrap()[0];
    points.insert(0, [first, 0.]);
    points.push([last, 0.]);
}

/// Bounds of the panel clip expressed in world coordinates before projection.
pub fn world_clip(clip: Rect, origin: Point, camera: [f64; 3]) -> Rect {
    let scale = libm::exp(camera[2]);
    [
        camera[0] + (clip[0] - origin[0]) / scale,
        camera[1] + (origin[1] - clip[1] - clip[3]) / scale,
        clip[2] / scale,
        clip[3] / scale,
    ]
}

pub fn clip_polyline(points: &[Point], bounds: Rect) -> Vec<Vec<Point>> {
    let mut output = Vec::new();
    let mut last: Vec<Point> = Vec::new();
    for segment in points.windows(2) {
        let Some((a, b)) = clip_segment(segment[0], segment[1], bounds) else {
            if !last.is_empty() {
                output.push(std::mem::take(&mut last));
            }
            continue;
        };
        if last
            .last()
            .is_some_and(|&p| (a[0] - p[0]).abs() < 1e-8 && (a[1] - p[1]).abs() < 1e-8)
        {
            last.push(b);
        } else {
            if !last.is_empty() {
                output.push(std::mem::take(&mut last));
            }
            last.extend([a, b]);
        }
    }
    if !last.is_empty() {
        output.push(last);
    }
    output
}

/// Clip a filled contour against a rectangular panel. Keep each intersection
/// on the original polygon edge instead of clamping intermediate vertices.
pub fn clip_polygon(mut polygon: Vec<Point>, bounds: Rect) -> Vec<Point> {
    for (axis, boundary, sign) in [
        (0, bounds[0], 1.),
        (1, bounds[1], 1.),
        (0, bounds[0] + bounds[2], -1.),
        (1, bounds[1] + bounds[3], -1.),
    ] {
        let Some(&last) = polygon.last() else {
            return polygon;
        };
        let mut previous = last;
        let points = std::mem::take(&mut polygon);
        for vertex in points {
            let a = (previous[axis] - boundary) * sign;
            let b = (vertex[axis] - boundary) * sign;
            if (a >= 0.) != (b >= 0.) {
                let u = a / (a - b);
                polygon.push(std::array::from_fn(|i| {
                    previous[i] + (vertex[i] - previous[i]) * u
                }));
            }
            if b >= 0. {
                polygon.push(vertex);
            }
            previous = vertex;
        }
    }
    polygon
}

impl PlotSpan {
    pub(crate) fn valid(&self, duration: f64) -> bool {
        self.start >= 0.
            && self.end >= self.start
            && self.end <= duration + 1e-9
            && self.clip[2] > 0.
            && self.clip[3] > 0.
            && self.range[0] < self.range[1]
            && self
                .breaks
                .iter()
                .all(|&cut| cut > self.range[0] && cut < self.range[1])
            && self.breaks.windows(2).all(|pair| pair[0] < pair[1])
            && self
                .transforms
                .iter()
                .all(|s| s.start >= 0. && s.end >= s.start && s.end <= duration + 1e-9)
    }

    fn append(
        &self,
        draws: &mut Vec<Draw>,
        base: &str,
        templates: [Option<Draw>; 2],
        time: f64,
        camera: [f64; 3],
        values: &BTreeMap<String, f64>,
        project: bool,
    ) {
        let Ok(sampled) = sample_plot(self.x.as_ref(), &self.y, self.range, &self.breaks, values)
        else {
            return;
        };
        let transform = self.transforms.iter().fold(Matrix2::I, |current, span| {
            span.matrix
                .from_identity(cue_progress(time, span.start, span.end))
                .multiply(current)
        });
        let bounds = world_clip(self.clip, self.origin, camera);
        let add =
            |draws: &mut Vec<Draw>, template: &Draw, path: String, points: Vec<Point>, fill| {
                let mut draw = template.clone();
                let Shape::Polyline { width, .. } = draw.shape else {
                    return;
                };
                draw.id.instance_path = path;
                draw.shape = Shape::Polyline {
                    points,
                    width,
                    closed: fill,
                    fill,
                };
                draw.camera_origin = Some(self.origin);
                draw.screen_offset = [0.; 2];
                if project {
                    crate::project_draw(&mut draw, camera);
                }
                draws.push(draw);
            };
        for (i, mut points) in sampled.paths.into_iter().enumerate() {
            if self.area {
                close_to_baseline(&mut points);
            }
            let mut world: Vec<_> = points.into_iter().map(|p| transform.apply(p)).collect();
            if let Some(fill) = &templates[1] {
                let polygon = clip_polygon(world.clone(), bounds);
                if polygon.len() >= 3 {
                    add(draws, fill, format!("{base}/fill/{i}"), polygon, true);
                }
            }
            if let Some(stroke) = &templates[0] {
                if self.area {
                    world.push(world[0]);
                }
                for (j, path) in clip_polyline(&world, bounds).into_iter().enumerate() {
                    add(draws, stroke, format!("{base}/stroke/{i}/{j}"), path, false);
                }
            }
        }
    }
}

impl MotionPlan {
    /// Branches can appear, disappear, or move to a different ordinal mid-sweep.
    /// Rebuild them as a group using the current chart style and parameter values.
    pub(crate) fn resample_plots(
        &self,
        draws: &mut Vec<Draw>,
        tracks: &BTreeMap<String, ParameterTrack>,
        time: f64,
        camera: [f64; 3],
        project: bool,
    ) {
        if self.plots.is_empty() {
            return;
        }
        let mut groups = BTreeMap::<&str, (&PlotSpan, [Option<Draw>; 2])>::new();
        for (base, spans) in &self.plots {
            let index = spans.partition_point(|span| span.start <= time);
            if let Some(span) = index
                .checked_sub(1)
                .and_then(|i| spans.get(i))
                .filter(|s| time <= s.end)
            {
                groups.insert(base.as_str(), (span, [None, None]));
            }
        }
        if groups.is_empty() {
            return;
        }
        draws.retain(|d| {
            let Shape::Polyline { fill, .. } = d.shape else {
                return true;
            };
            let Some((base, _)) =
                d.id.instance_path
                    .rsplit_once(if fill { "/fill/" } else { "/stroke/" })
            else {
                return true;
            };
            let Some((_, templates)) = groups.get_mut(base) else {
                return true;
            };
            // Alpha can differ when an ordinal was added or clipped at only one
            // baked key. The strongest surviving instance carries the chart style.
            let template = &mut templates[usize::from(fill)];
            if template.as_ref().is_none_or(|old| old.opacity < d.opacity) {
                *template = Some(d.clone());
            }
            false
        });
        let values = tracks
            .iter()
            .map(|(id, track)| (id.clone(), track.at(time)))
            .collect();
        for (base, (span, templates)) in groups {
            if templates.iter().any(Option::is_some) {
                span.append(draws, base, templates, time, camera, &values, project);
            }
        }
    }
}
