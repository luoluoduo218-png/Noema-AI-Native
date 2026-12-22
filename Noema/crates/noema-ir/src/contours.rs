//! Shared world-space contour sampling and playback of scalar-field views.
use crate::{clip_polyline, Asset, Draw, ParameterTrack, Point, Shape};
use noema_math::FieldKernel;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, collections::BTreeMap};

pub const VIEW_RADIUS: f64 = 2.4;
pub const RELATIVE_LEVELS: [f64; 6] = [0.08, 0.19, 0.36, 0.55, 0.74, 0.9];
pub const CONTOUR_DIGITS: &str = "0123456789.-e";
pub const CONTOUR_FONT: &str = "contour/number";

pub fn valid_contour_levels(values: &[f64]) -> bool {
    (1..=8).contains(&values.len())
        && values.iter().all(|v| v.is_finite())
        && values.windows(2).all(|pair| pair[0] < pair[1])
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ContourLevel {
    pub value: f64,
    pub paths: Vec<Vec<Point>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ContourProgram {
    Static {
        contours: Vec<ContourLevel>,
    },
    Dynamic {
        kernel: FieldKernel,
        levels: Option<Vec<f64>>,
    },
}

impl ContourProgram {
    pub fn sample(&self, parameters: &BTreeMap<String, f64>) -> Cow<'_, [ContourLevel]> {
        match self {
            Self::Static { contours } => Cow::Borrowed(contours),
            Self::Dynamic { kernel, levels } => {
                Cow::Owned(sample_contours::<49>(kernel, parameters, levels.as_deref()))
            }
        }
    }
}

pub fn sample_contours<const N: usize>(
    field: &FieldKernel,
    parameters: &BTreeMap<String, f64>,
    fixed: Option<&[f64]>,
) -> Vec<ContourLevel> {
    assert!(N >= 2);
    let point = |x, y| [x, y].map(|i| -VIEW_RADIUS + 2. * VIEW_RADIUS * i as f64 / (N - 1) as f64);
    let values: [[Option<f64>; N]; N] = std::array::from_fn(|y| {
        std::array::from_fn(|x| field.evaluate_with(&point(x, y), parameters).ok())
    });
    let (lo, hi) = values
        .iter()
        .flatten()
        .flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(*v), hi.max(*v))
        });
    if lo >= hi || !(hi - lo).is_finite() {
        return vec![];
    }

    let mut result = Vec::new();
    let relative = RELATIVE_LEVELS.map(|fraction| lo + (hi - lo) * fraction);
    for &threshold in fixed.unwrap_or(&relative) {
        let mut segments = Vec::new();
        for y in 0..N - 1 {
            for x in 0..N - 1 {
                let corners = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)];
                let [Some(a), Some(b), Some(c), Some(d)] = corners.map(|(x, y)| values[y][x])
                else {
                    continue; // A singular sample separates, never bridges, neighboring areas.
                };
                let samples = [a, b, c, d];
                let mut crossings = Vec::new();
                for k in 0..4 {
                    let next = (k + 1) % 4;
                    let (a, b) = (samples[k], samples[next]);
                    if (a >= threshold) == (b >= threshold) {
                        continue;
                    }
                    let u = (threshold - a) / (b - a);
                    let start = point(corners[k].0, corners[k].1);
                    let end = point(corners[next].0, corners[next].1);
                    crossings.push(std::array::from_fn(|i| start[i] + (end[i] - start[i]) * u));
                }
                match crossings.as_slice() {
                    [a, b] => segments.push([*a, *b]),
                    [a, b, c, d] => {
                        let center = a_value(samples);
                        if (center >= threshold) == (samples[0] >= threshold) {
                            segments.extend([[*a, *b], [*c, *d]]);
                        } else {
                            segments.extend([[*a, *d], [*b, *c]]);
                        }
                    }
                    _ => {}
                }
            }
        }
        result.push(ContourLevel {
            value: threshold,
            paths: join_segments(segments),
        });
    }
    result
}

fn a_value(samples: [f64; 4]) -> f64 {
    samples.into_iter().map(|v| v * 0.25).sum()
}

fn close(a: Point, b: Point) -> bool {
    (a[0] - b[0]).abs() < 1e-8 && (a[1] - b[1]).abs() < 1e-8
}

fn join_segments(mut segments: Vec<[Point; 2]>) -> Vec<Vec<Point>> {
    let mut out = Vec::new();
    while let Some(segment) = segments.pop() {
        let mut chain = Vec::from(segment);
        // Extend both directions because the first segment may be in the middle
        // of an open contour. Index order breaks ties at exactly level vertices.
        for _ in 0..2 {
            loop {
                let end = *chain.last().unwrap();
                let Some(index) = segments
                    .iter()
                    .position(|pair| pair.iter().any(|&p| close(p, end)))
                else {
                    break;
                };
                let [a, b] = segments.remove(index);
                chain.push(if close(a, end) { b } else { a });
            }
            chain.reverse();
        }
        out.push(chain);
    }
    out
}

/// The layout tracks carry a projected affine basis for each level and a screen-space
/// anchor for each legend row. Sample a shared view only once at this playback time,
/// including when the field is momentarily constant or a component appears mid-sweep.
pub fn expand_contours(
    draws: &mut Vec<Draw>,
    programs: &BTreeMap<String, ContourProgram>,
    parameters: &BTreeMap<String, ParameterTrack>,
    time: f64,
    assets: &BTreeMap<String, Asset>,
) {
    if programs.is_empty() {
        return;
    }
    let panels: BTreeMap<_, _> = draws
        .iter()
        .filter_map(|d| {
            let Shape::Rect { rect, .. } = d.shape else {
                return None;
            };
            let name = d.id.instance_path.strip_prefix("panel:")?;
            Some((
                name.to_owned(),
                [rect[0] + 9., rect[1] + 9., rect[2] - 18., rect[3] - 18.],
            ))
        })
        .collect();
    let values = parameters
        .iter()
        .map(|(k, v)| (k.clone(), v.at(time)))
        .collect();
    let colors: BTreeMap<_, _> = draws
        .iter()
        .filter(|d| d.semantic == "contour_basis")
        .filter_map(|d| Some((d.id.instance_path.rsplit_once("/contour/")?, d.color)))
        .map(|((view, index), color)| ((view.to_owned(), index.to_owned()), color))
        .collect();
    let mut samples = BTreeMap::new();
    let mut output = Vec::new();
    draws.retain(|d| {
        if !matches!(d.semantic.as_str(), "contour_basis" | "contour_key") {
            return true;
        }
        let Some(program) = programs.get(&d.id.math_id) else {
            return false;
        };
        let levels = samples
            .entry(d.id.math_id.clone())
            .or_insert_with(|| program.sample(&values));
        let Some((base, index)) = d.id.instance_path.rsplit_once('/') else {
            return false;
        };
        let Some(level) = index.parse::<usize>().ok().and_then(|i| levels.get(i)) else {
            return false;
        };
        if level.paths.is_empty() {
            return false;
        }
        match &d.shape {
            Shape::Polyline { points, width, .. } if d.semantic == "contour_basis" => {
                let Some((panel, _)) = base.strip_prefix("view:").and_then(|p| p.split_once('/'))
                else {
                    return false;
                };
                let Some(&bounds) = panels.get(panel) else {
                    return false;
                };
                let [origin, x, y] = points.as_slice() else {
                    return false;
                };
                for (component, path) in level.paths.iter().enumerate() {
                    let projected: Vec<Point> = path
                        .iter()
                        .map(|p| {
                            std::array::from_fn(|i| {
                                origin[i] + (x[i] - origin[i]) * p[0] + (y[i] - origin[i]) * p[1]
                            })
                        })
                        .collect();
                    for (part, points) in clip_polyline(&projected, bounds).into_iter().enumerate()
                    {
                        let mut curve = d.clone();
                        curve
                            .id
                            .instance_path
                            .push_str(&format!("/{component}/{part}"));
                        curve.semantic = "field".into();
                        curve.shape = Shape::Polyline {
                            points,
                            width: *width,
                            closed: false,
                            fill: false,
                        };
                        output.push(curve);
                    }
                }
            }
            Shape::Asset { origin, scale, .. } if d.semantic == "contour_key" => {
                let text = contour_number(level.value, levels);
                let mut x = origin[0];
                let h = assets
                    .get(&format!("{CONTOUR_FONT}/0"))
                    .map_or(20., |a| a.height)
                    * scale;
                let y = origin[1] + 0.5 * h;
                let mut swatch = d.clone();
                swatch.id.instance_path.push_str("/swatch");
                if let Some(view) = base.strip_suffix("/legend") {
                    if let Some(color) = colors.get(&(view.to_owned(), index.to_owned())) {
                        swatch.color = *color;
                    }
                }
                swatch.semantic = "contour_swatch".into();
                swatch.shape = Shape::Line {
                    a: [x - 28. * scale, y],
                    b: [x - 6. * scale, y],
                    width: 3. * scale,
                };
                output.push(swatch);
                for (i, c) in text.chars().enumerate() {
                    let key = format!("{CONTOUR_FONT}/{c}");
                    let Some(asset) = assets.get(&key) else {
                        return false;
                    };
                    let mut digit = d.clone();
                    digit.id.instance_path.push_str(&format!("/digit/{i}"));
                    digit.semantic = "contour_digit".into();
                    digit.shape = Shape::Asset {
                        key,
                        origin: [x, origin[1]],
                        scale: *scale,
                    };
                    x += asset.width * scale;
                    output.push(digit);
                }
            }
            _ => {}
        }
        false
    });
    draws.extend(output);
}

fn contour_number(value: f64, levels: &[ContourLevel]) -> String {
    let format = |v: f64, precision: usize| {
        if v == 0. {
            return "0".into();
        }
        let exponent = libm::floor(libm::log10(v.abs())) as i32;
        if !(-2..5).contains(&exponent) {
            let s = format!("{v:.precision$e}");
            let (mantissa, exponent) = s.split_once('e').unwrap();
            format!(
                "{}e{exponent}",
                mantissa.trim_end_matches('0').trim_end_matches('.')
            )
        } else {
            let places = (precision as i32 - exponent).max(0) as usize;
            let s = format!("{v:.places$}");
            if places > 0 {
                s.trim_end_matches('0').trim_end_matches('.').into()
            } else {
                s
            }
        }
    };
    for precision in 3..=16 {
        let label = format(value, precision);
        if levels
            .iter()
            .all(|other| other.value == value || format(other.value, precision) != label)
        {
            return label;
        }
    }
    format!("{value:e}")
}
