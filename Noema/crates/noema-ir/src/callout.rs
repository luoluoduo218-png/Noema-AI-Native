//! A callout's placement is solved at compile time. Its first vertex is attached
//! to the evaluated ink, including exact-time sampled plots and camera motion.
use crate::{clip_segment, smooth, Draw, Point, Rect, Shape};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CalloutSide {
    Auto,
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CalloutAlign {
    Auto,
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalloutSpec {
    pub text: String,
    pub side: CalloutSide,
    pub align: CalloutAlign,
    pub view: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalloutBinding {
    pub target: String,
    pub view: String,
    pub target_instance: String,
    pub text: String,
    pub clip: Rect,
    pub start: f64,
    pub end: f64,
    pub beat_end: f64,
}

impl CalloutBinding {
    pub(crate) fn valid(&self, path: &str, duration: f64) -> bool {
        self.target_instance == format!("view:{}/{}/0", self.view, self.target)
            && path.starts_with(&format!("{}/annotation/callout/", self.target_instance))
            && !self.text.trim().is_empty()
            && self.start >= 0.
            && self.end >= self.start
            && self.beat_end >= self.end
            && self.beat_end <= duration + 1e-9
            && self.clip[2] > 0.
            && self.clip[3] > 0.
    }
}

#[derive(Clone, Copy)]
pub enum Edge {
    Segment(Point, Point),
    Circle(Point, f64),
    Tip(Point),
}

pub fn distance(a: Point, b: Point) -> f64 {
    libm::hypot(a[0] - b[0], a[1] - b[1])
}
fn inside(p: Point, r: Rect) -> bool {
    (0..2).all(|i| p[i] >= r[i] && p[i] <= r[i] + r[i + 2])
}

impl Edge {
    pub fn bounds(self) -> Rect {
        match self {
            Edge::Tip([x, y]) => [x, y, 0., 0.],
            Edge::Circle([x, y], r) => [x - r, y - r, 2. * r, 2. * r],
            Edge::Segment(a, b) => [
                a[0].min(b[0]),
                a[1].min(b[1]),
                (a[0] - b[0]).abs(),
                (a[1] - b[1]).abs(),
            ],
        }
    }

    fn closest(self, q: Point, clip: Rect) -> Option<Point> {
        match self {
            Edge::Tip(p) => Some(p),
            Edge::Segment(a, b) => {
                let d = [b[0] - a[0], b[1] - a[1]];
                let norm = d[0] * d[0] + d[1] * d[1];
                let u = if norm == 0. {
                    0.
                } else {
                    (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / norm).clamp(0., 1.)
                };
                Some(std::array::from_fn(|i| a[i] + u * d[i]))
            }
            Edge::Circle(c, r) => {
                let len = distance(c, q);
                let p = if len == 0. {
                    [c[0] + r, c[1]]
                } else {
                    std::array::from_fn(|i| c[i] + r * (q[i] - c[i]) / len)
                };
                if inside(p, clip) {
                    return Some(p);
                }
                // The nearest visible arc endpoint is a circle/clip intersection.
                let mut best = None;
                for axis in 0..2 {
                    for limit in [clip[axis], clip[axis] + clip[axis + 2]] {
                        let delta = limit - c[axis];
                        if delta.abs() > r {
                            continue;
                        }
                        let h = libm::sqrt((r * r - delta * delta).max(0.));
                        for offset in [-h, h] {
                            let mut point = c;
                            point[axis] = limit;
                            point[1 - axis] += offset;
                            if inside(point, clip)
                                && best.is_none_or(|b| distance(point, q) < distance(b, q))
                            {
                                best = Some(point);
                            }
                        }
                    }
                }
                best
            }
        }
    }
}

pub fn visible_edges<'a>(draws: impl Iterator<Item = &'a Draw>, clip: Rect) -> Vec<Edge> {
    let mut edges = Vec::new();
    let mut tip = None;
    for draw in draws {
        let mut segment = |a, b| {
            if let Some((a, b)) = clip_segment(a, b, clip) {
                edges.push(Edge::Segment(a, b));
            }
        };
        match (&draw.shape, draw.semantic.as_str()) {
            (Shape::Line { a, b, .. }, "vector") => {
                if let Some((_, p)) = clip_segment(*a, *b, clip) {
                    tip = Some(p);
                }
            }
            (Shape::Circle { center, radius }, "point" | "graph_node") => {
                let circle = Edge::Circle(*center, *radius);
                if circle.closest(*center, clip).is_some() {
                    edges.push(circle);
                }
            }
            (Shape::Line { a, b, .. }, "curve" | "field" | "axis") => segment(*a, *b),
            (Shape::Polyline { points, closed, .. }, "curve" | "field" | "axis") => {
                for p in points.windows(2) {
                    segment(p[0], p[1]);
                }
                if *closed && points.len() > 2 {
                    segment(points[points.len() - 1], points[0]);
                }
            }
            (Shape::SurfaceCurve { points, .. }, "curve") => {
                for p in points.windows(2) {
                    segment([p[0][0], p[0][1]], [p[1][0], p[1][1]]);
                }
            }
            _ => {}
        }
    }
    if let Some(p) = tip {
        return vec![Edge::Tip(p)];
    }
    edges
}

pub fn anchor(edges: &[Edge], toward: Point, clip: Rect) -> Option<Point> {
    edges
        .iter()
        .filter_map(|edge| edge.closest(toward, clip))
        .min_by(|a, b| distance(*a, toward).total_cmp(&distance(*b, toward)))
}

pub(crate) fn animate(draws: &mut Vec<Draw>, bindings: &BTreeMap<String, CalloutBinding>, t: f64) {
    for (base, binding) in bindings {
        let prefix = format!("{base}/");
        if !draws
            .iter()
            .any(|d| d.id.instance_path.starts_with(&prefix))
        {
            continue;
        }
        let target = format!("{}/", binding.target_instance);
        let edges = visible_edges(
            draws
                .iter()
                .filter(|d| d.id.instance_path.starts_with(&target)),
            binding.clip,
        );
        let progress = if t < binding.start || t > binding.beat_end {
            0.
        } else if t >= binding.end {
            1.
        } else {
            (t - binding.start) / (binding.end - binding.start)
        };
        for d in draws
            .iter_mut()
            .filter(|d| d.id.instance_path.starts_with(&prefix))
        {
            if edges.is_empty() || progress == 0. {
                d.opacity = 0.;
                continue;
            }
            match &mut d.shape {
                Shape::Polyline { points, .. } if points.len() == 3 => {
                    let bend = points[1];
                    let end = points[2];
                    let Some(start) = anchor(&edges, bend, binding.clip) else {
                        d.opacity = 0.;
                        continue;
                    };
                    let first = distance(start, bend);
                    let second = distance(bend, end);
                    let travelled = (first + second) * smooth((progress / 0.65).min(1.));
                    let partial = |a: Point, b: Point, u: f64| {
                        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * u)
                    };
                    points[0] = start;
                    if travelled < first {
                        points[1] = partial(start, bend, travelled / first);
                        points[2] = points[1];
                    } else if second > 0. {
                        points[2] =
                            partial(bend, end, ((travelled - first) / second).clamp(0., 1.));
                    }
                }
                Shape::Asset { .. } => {
                    d.opacity *= smooth(((progress - 0.65) / 0.35).clamp(0., 1.))
                }
                _ => {}
            }
        }
    }
    if !bindings.is_empty() {
        draws.retain(|d| d.opacity > 0.);
    }
}
