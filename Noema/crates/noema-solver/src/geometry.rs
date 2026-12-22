use noema_ir::{Point, Rect};

#[derive(Clone, Copy, Debug)]
pub struct Extent {
    pub at: Point,
    /// Fixed extents in screen units in the negative and positive mathematical directions.
    pub minus: Point,
    pub plus: Point,
}
impl Extent {
    pub fn point(at: Point, radius: f64) -> Self {
        Self {
            at,
            minus: [radius; 2],
            plus: [radius; 2],
        }
    }
}

#[derive(Clone)]
pub(crate) struct CameraView {
    pub extents: Vec<Extent>,
    pub available: Point,
}

/// Eliminate the camera center independently on each axis. Each pair keeps its
/// own panel width, since a wide plot and a small inset share a camera scale.
pub(crate) fn scale_range(views: &[&CameraView], cap: f64) -> Option<[f64; 2]> {
    let mut high = cap;
    let mut low: f64 = 0.;
    for axis in 0..2 {
        for left in views {
            for right in views {
                let width = (left.available[axis] + right.available[axis]) / 2.;
                for a in &left.extents {
                    for b in &right.extents {
                        let delta = b.at[axis] - a.at[axis];
                        let room = width - a.minus[axis] - b.plus[axis];
                        if delta > 0. {
                            high = high.min(room / delta);
                        } else if delta < 0. {
                            low = low.max(room / delta);
                        } else if room < 0. {
                            return None;
                        }
                    }
                }
            }
        }
    }
    if high <= 0. || high < low || !high.is_finite() {
        return None;
    }
    Some([low, high])
}

pub(crate) type CenterRange = [[f64; 2]; 2];

pub(crate) fn center_range(views: &[&CameraView], scale: f64) -> CenterRange {
    let mut range = [[f64::NEG_INFINITY, f64::INFINITY]; 2];
    for view in views {
        for (axis, [lower, upper]) in range.iter_mut().enumerate() {
            let half = view.available[axis] / 2.;
            for p in &view.extents {
                *lower = lower.max(p.at[axis] + (p.plus[axis] - half) / scale);
                *upper = upper.min(p.at[axis] + (half - p.minus[axis]) / scale);
            }
        }
    }
    range
}

pub(crate) fn center_in(range: CenterRange, preferred: Option<Point>) -> Point {
    std::array::from_fn(|axis| {
        let [lower, upper] = range[axis];
        let preferred = preferred.map(|point| point[axis]);
        match (lower.is_finite(), upper.is_finite()) {
            (true, true) if lower <= upper => preferred
                .unwrap_or((lower + upper) / 2.)
                .clamp(lower, upper),
            (true, true) => (lower + upper) / 2.,
            _ => preferred.unwrap_or(0.),
        }
    })
}

pub fn envelope(points: &[Extent], available: Point, cap: f64) -> Option<[f64; 3]> {
    let view = CameraView {
        extents: points.to_vec(),
        available,
    };
    let views = [&view];
    let [_, scale] = scale_range(&views, cap)?;
    let [x, y] = center_in(center_range(&views, scale), None);
    Some([x, y, libm::log(scale)])
}

pub fn project(p: Point, origin: Point, pose: [f64; 3]) -> Point {
    let s = libm::exp(pose[2]);
    [
        origin[0] + (p[0] - pose[0]) * s,
        origin[1] - (p[1] - pose[1]) * s,
    ]
}
pub(crate) fn unproject(p: Point, origin: Point, pose: [f64; 3]) -> Point {
    let scale = libm::exp(pose[2]);
    [
        pose[0] + (p[0] - origin[0]) / scale,
        pose[1] - (p[1] - origin[1]) / scale,
    ]
}
pub fn centre(r: Rect) -> Point {
    [r[0] + r[2] / 2., r[1] + r[3] / 2.]
}
pub fn intersects(a: Rect, b: Rect, gap: f64) -> bool {
    a[0] < b[0] + b[2] + gap
        && b[0] < a[0] + a[2] + gap
        && a[1] < b[1] + b[3] + gap
        && b[1] < a[1] + a[3] + gap
}
pub fn inside(r: Rect, b: Rect) -> bool {
    r[0] >= b[0] && r[1] >= b[1] && r[0] + r[2] <= b[0] + b[2] && r[1] + r[3] <= b[1] + b[3]
}
fn distance_segment(p: Point, a: Point, b: Point) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len = dx * dx + dy * dy;
    let t = if len > 0. {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len).clamp(0., 1.)
    } else {
        0.
    };
    libm::hypot(a[0] + t * dx - p[0], a[1] + t * dy - p[1])
}
fn distance_rect(p: Point, r: Rect) -> f64 {
    libm::hypot(
        p[0] - p[0].clamp(r[0], r[0] + r[2]),
        p[1] - p[1].clamp(r[1], r[1] + r[3]),
    )
}
/// Exact Euclidean distance from a segment to a rectangle, offset by stroke radius.
pub fn capsule_sdf(r: Rect, a: Point, b: Point, radius: f64) -> f64 {
    let (mut enter, mut leave) = (0_f64, 1_f64);
    for axis in 0..2 {
        let delta = b[axis] - a[axis];
        if delta == 0. {
            if a[axis] < r[axis] || a[axis] > r[axis] + r[axis + 2] {
                enter = 2.;
                break;
            }
        } else {
            let t0 = (r[axis] - a[axis]) / delta;
            let t1 = (r[axis] + r[axis + 2] - a[axis]) / delta;
            enter = enter.max(t0.min(t1));
            leave = leave.min(t0.max(t1));
        }
    }
    if enter <= leave {
        return -radius;
    }
    let mut d = distance_rect(a, r).min(distance_rect(b, r));
    for x in [r[0], r[0] + r[2]] {
        for y in [r[1], r[1] + r[3]] {
            d = d.min(distance_segment([x, y], a, b));
        }
    }
    d - radius
}
pub type Capsule = (Point, Point, f64);
pub fn candidate(
    anchor: Point,
    size: Point,
    lines: &[Capsule],
    box_: Rect,
    previous: Option<Point>,
) -> Rect {
    let directions = [
        [1., -1.],
        [-1., -1.],
        [1., 1.],
        [-1., 1.],
        [1., 0.],
        [-1., 0.],
        [0., -1.],
        [0., 1.],
    ];
    let mut best = [0.; 4];
    let mut score = f64::INFINITY;
    for d in directions {
        let mut r = [0., 0., size[0], size[1]];
        for a in 0..2 {
            r[a] = anchor[a] + d[a] * (size[a] / 2. + 8.) - size[a] / 2.;
        }
        let clearance = lines
            .iter()
            .map(|&(a, b, w)| capsule_sdf(r, a, b, w))
            .fold(f64::INFINITY, f64::min);
        let overflow = (box_[0] - r[0]).max(0.)
            + (box_[1] - r[1]).max(0.)
            + (r[0] + r[2] - box_[0] - box_[2]).max(0.)
            + (r[1] + r[3] - box_[1] - box_[3]).max(0.);
        let movement = previous.map_or(0., |p| 0.015 * libm::hypot(r[0] - p[0], r[1] - p[1]));
        let cost = 1000. * overflow
            + 100. * (6. - clearance).max(0.)
            + movement
            + 0.001 * libm::hypot(centre(r)[0] - anchor[0], centre(r)[1] - anchor[1]);
        if cost < score {
            score = cost;
            best = r;
        }
    }
    best
}

/// Once an ordering is chosen, solve the label separation QP by dual coordinate
/// ascent. The nonnegative dual variables retain corrections to the anchor objective.
pub fn separate(rects: &mut [Rect], bounds: Rect, gap: f64) {
    #[derive(Clone, Copy)]
    struct Constraint {
        a: Option<usize>,
        b: Option<usize>,
        axis: usize,
        sep: f64,
        dual: f64,
    }
    let mut constraints = Vec::new();
    for (i, r) in rects.iter().enumerate() {
        for axis in 0..2 {
            constraints.push(Constraint {
                a: None,
                b: Some(i),
                axis,
                sep: bounds[axis],
                dual: 0.,
            });
            constraints.push(Constraint {
                a: Some(i),
                b: None,
                axis,
                sep: -(bounds[axis] + bounds[axis + 2] - r[axis + 2]),
                dual: 0.,
            });
        }
    }
    let mut used = std::collections::BTreeSet::new();
    // Newly activated pairs can arise after resolving an existing overlap.
    for _ in 0..=rects.len().saturating_mul(rects.len()) {
        let mut new = false;
        for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                if intersects(rects[i], rects[j], gap - 1e-7) && used.insert((i, j)) {
                    let a = centre(rects[i]);
                    let b = centre(rects[j]);
                    let overlap = |k: usize| {
                        (rects[i][k + 2] + rects[j][k + 2]) * 0.5 + gap - (a[k] - b[k]).abs()
                    };
                    let k = usize::from(overlap(1) < overlap(0));
                    let (first, second) = if a[k] <= b[k] { (i, j) } else { (j, i) };
                    constraints.push(Constraint {
                        a: Some(first),
                        b: Some(second),
                        axis: k,
                        sep: rects[first][k + 2] + gap,
                        dual: 0.,
                    });
                    new = true;
                }
            }
        }
        let mut converged = false;
        for _ in 0..256 {
            let mut step: f64 = 0.;
            for c in &mut constraints {
                let dist =
                    c.b.map_or(0., |i| rects[i][c.axis]) - c.a.map_or(0., |i| rects[i][c.axis]);
                let norm = (u8::from(c.a.is_some()) + u8::from(c.b.is_some())) as f64;
                let next = (c.dual + (c.sep - dist) / norm).max(0.);
                let diff = next - c.dual;
                c.dual = next;
                if let Some(i) = c.a {
                    rects[i][c.axis] -= diff;
                }
                if let Some(i) = c.b {
                    rects[i][c.axis] += diff;
                }
                step = step.max(diff.abs());
            }
            if step < 1e-8 {
                converged = true;
                break;
            }
        }
        if !new || !converged {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directional_lp() {
        let p = [
            Extent {
                at: [-2., 0.],
                minus: [3., 0.],
                plus: [80., 0.],
            },
            Extent {
                at: [2., 0.],
                minus: [80., 0.],
                plus: [5., 0.],
            },
        ];
        let pose = envelope(&p, [108., 60.], 100.).unwrap();
        assert!((libm::exp(pose[2]) - 25.).abs() < 1e-11);
        assert!((pose[0] - 0.04).abs() < 1e-12);
        assert!(envelope(&[Extent::point([0., 0.], 90.)], [100., 100.], 1.).is_none());
    }
    #[test]
    fn diagonal_capsule_is_not_a_box() {
        assert!(capsule_sdf([2., 14., 2., 2.], [0., 0.], [20., 20.], 1.) > 5.);
        assert!(capsule_sdf([10., 10., 2., 2.], [0., 0.], [20., 20.], 1.) < 0.);
    }
    #[test]
    fn vpsc_shares_displacement() {
        let mut r = [[20., 20., 20., 12.], [20., 22., 20., 12.]];
        separate(&mut r, [0., 0., 100., 100.], 2.);
        assert!((r[0][1] - 14.).abs() < 1e-7);
        assert!((r[1][1] - 28.).abs() < 1e-7);
    }
}

/// Liang–Barsky clipping of an open construction stroke to its HUD viewport.
pub use noema_ir::clip_segment as clip;
