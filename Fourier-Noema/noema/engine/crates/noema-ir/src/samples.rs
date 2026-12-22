//! Seeded one-dimensional sample views at an exact playback time.
use crate::{
    cue_progress, DistributionModel, DistributionSpec, Draw, MotionPlan, ParameterTrack, Point,
    Rect, Shape, TransformSpan,
};
use noema_math::{Distribution, Expr, Matrix2, SampleLayout};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

impl DistributionModel {
    pub fn distribution(&self, parameters: &BTreeMap<String, f64>) -> Result<Distribution, String> {
        let read = |i: usize| {
            let input = &self.inputs[i];
            let mut values = input.constants.clone();
            values.extend(parameters.iter().map(|(id, &v)| (id.clone(), v)));
            Expr::parse(&input.expression)?.eval(&values)
        };
        match self.initial {
            DistributionSpec::Normal { .. } => Distribution::normal(read(0)?, read(1)?),
            DistributionSpec::Beta { .. } => Distribution::beta(read(0)?, read(1)?),
            DistributionSpec::Binomial { trials, .. } => Distribution::binomial(trials, read(1)?),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SampleSpan {
    pub start: f64,
    pub end: f64,
    pub origin: Point,
    pub clip: Rect,
    pub model: DistributionModel,
    pub count: usize,
    pub seed: u64,
    pub layout: SampleLayout,
    pub transforms: Vec<TransformSpan>,
}

impl SampleSpan {
    pub(crate) fn valid(&self, duration: f64) -> bool {
        self.start >= 0.
            && self.end >= self.start
            && self.end <= duration + 1e-9
            && self.clip[2] > 0.
            && self.clip[3] > 0.
            && (1..=2048).contains(&self.count)
            && !matches!(self.layout, SampleLayout::Frequency { bin_width } if !bin_width.is_finite() || bin_width <= 0.)
            && self
                .transforms
                .iter()
                .all(|s| s.start >= 0. && s.end >= s.start && s.end <= duration + 1e-9)
    }
}

impl MotionPlan {
    pub(crate) fn resample_observations(
        &self,
        draws: &mut Vec<Draw>,
        tracks: &BTreeMap<String, ParameterTrack>,
        time: f64,
        camera: [f64; 3],
    ) {
        if self.samples.is_empty() {
            return;
        }
        let mut groups = BTreeMap::<&str, (&SampleSpan, Option<Draw>)>::new();
        for (base, spans) in &self.samples {
            let i = spans.partition_point(|s| s.start <= time);
            if let Some(span) = i
                .checked_sub(1)
                .and_then(|i| spans.get(i))
                .filter(|s| time <= s.end)
            {
                groups.insert(base, (span, None));
            }
        }
        if groups.is_empty() {
            return;
        }
        draws.retain(|d| {
            let Some((base, _)) = d.id.instance_path.rsplit_once("/point/") else {
                return true;
            };
            let Some((_, template)) = groups.get_mut(base) else {
                return true;
            };
            if template.as_ref().is_none_or(|old| old.opacity < d.opacity) {
                *template = Some(d.clone());
            }
            false
        });
        let values = tracks
            .iter()
            .map(|(id, track)| (id.clone(), track.at(time)))
            .collect();
        for (base, (span, template)) in groups {
            let Some(template) = template else {
                continue;
            };
            let Shape::Circle { radius, .. } = template.shape else {
                continue;
            };
            let Ok(points) = span
                .model
                .distribution(&values)
                .and_then(|d| d.sample_layout(span.count, span.seed, span.layout))
            else {
                continue;
            };
            let transform = span.transforms.iter().fold(Matrix2::I, |current, s| {
                s.matrix
                    .from_identity(cue_progress(time, s.start, s.end))
                    .multiply(current)
            });
            let scale = libm::exp(camera[2]);
            let [left, top, width, height] = span.clip;
            for (i, point) in points.into_iter().enumerate() {
                let [x, y] = transform.apply(point);
                let center = [
                    span.origin[0] + (x - camera[0]) * scale,
                    span.origin[1] - (y - camera[1]) * scale,
                ];
                if center[0] - radius < left
                    || center[1] - radius < top
                    || center[0] + radius > left + width
                    || center[1] + radius > top + height
                {
                    continue;
                }
                let mut draw = template.clone();
                draw.shape = Shape::Circle { center, radius };
                draw.id.instance_path = format!("{base}/point/{i}");
                draws.push(draw);
            }
        }
    }
}
