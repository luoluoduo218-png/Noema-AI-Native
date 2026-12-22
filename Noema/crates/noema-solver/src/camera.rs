use crate::geometry::{center_in, center_range, scale_range, CameraView};
use noema_ir::{BeatTime, CameraKey, Draw, Point, Shape};

const HOLD_RATIO: f64 = 0.8;
pub(crate) const SCALE_CAP: f64 = 1000.;

/// Find the scale that every foreground beat can use. Prefer a shared center
/// when it costs little viewport area, and reuse the preceding phrase's scale
/// if it still fits and the change would be small.
pub(crate) fn fit_phrase(
    views: &[Vec<&CameraView>],
    prior: Option<[f64; 3]>,
    cap: f64,
) -> Option<Vec<[f64; 3]>> {
    let all: Vec<_> = views.iter().flatten().copied().collect();
    if all.is_empty() {
        return Some(vec![
            prior.unwrap_or([0., 0., libm::log(280.)]);
            views.len()
        ]);
    }

    let mut low: f64 = 0.;
    let mut high: f64 = cap;
    for beat in views {
        let [floor, ceiling] = scale_range(beat, cap)?;
        low = low.max(floor);
        high = high.min(ceiling);
    }
    if low > high {
        return None;
    }
    let common = scale_range(&all, high);
    let preferred_scale = prior.map(|pose| libm::exp(pose[2]));
    let previous_fits = preferred_scale.filter(|&scale| {
        scale >= low && scale >= high * HOLD_RATIO && scale <= high * (1. + 1e-12)
    });
    let shared_fit = common.and_then(|[floor, ceiling]| {
        (ceiling >= floor.max(low) && ceiling >= high * HOLD_RATIO).then_some(ceiling)
    });
    let scale = previous_fits.or(shared_fit).unwrap_or(high);
    let log_scale = if previous_fits.is_some() {
        prior.unwrap()[2]
    } else {
        libm::log(scale)
    };

    let mut center = prior.map(|pose| [pose[0], pose[1]]);
    let compatible = |range: &[[f64; 2]; 2]| {
        range
            .iter()
            .all(|&[lo, hi]| lo <= hi + 1e-12 * (lo.abs().max(hi.abs()).max(1.)))
    };
    // Consecutive beats share one center whenever their safe areas overlap.
    // Reposition at a cut when neither camera can safely display both views.
    let mut poses = Vec::with_capacity(views.len());
    let mut first = 0;
    while first < views.len() {
        let mut range = center_range(&views[first], scale);
        let mut end = first + 1;
        while let Some(next) = views.get(end) {
            let next = center_range(next, scale);
            let joined = std::array::from_fn(|axis| {
                [
                    range[axis][0].max(next[axis][0]),
                    range[axis][1].min(next[axis][1]),
                ]
            });
            if !compatible(&joined) {
                break;
            }
            range = joined;
            end += 1;
        }
        let [x, y] = center_in(range, center);
        poses.resize(end, [x, y, log_scale]);
        center = Some([x, y]);
        first = end;
    }
    Some(poses)
}

pub(crate) fn still(time: f64, pose: [f64; 3]) -> CameraKey {
    CameraKey {
        time,
        pose,
        velocity: [0.; 3],
        acceleration: [0.; 3],
    }
}

pub(crate) fn stable_track(beats: &[BeatTime], poses: &[[f64; 3]]) -> Vec<CameraKey> {
    let mut keys: Vec<CameraKey> = Vec::new();
    for (beat, &pose) in beats.iter().zip(poses) {
        match keys.last() {
            None => keys.push(still(beat.start, pose)),
            Some(last) if last.pose != pose => {
                // Keep the exact Settle sample immutable. There is no representable
                // frame between it and the new camera on the other side of the cut.
                keys.push(still(beat.start.next_up(), pose));
            }
            _ => {}
        }
        if keys.last().is_some_and(|key| key.time == beat.end) {
            keys.pop();
        }
        keys.push(still(beat.end, pose));
    }
    keys
}

/// Preserve the last frame's screen position while its old world draws fade
/// or morph under a new camera.
pub(crate) fn rebase(draw: &Draw, old: [f64; 3], new: [f64; 3]) -> Draw {
    let mut draw = draw.clone();
    if draw.camera_origin.is_none() {
        return draw;
    }
    let scale = libm::exp(old[2] - new[2]);
    let point = |p: &mut Point| {
        for axis in 0..2 {
            p[axis] = new[axis] + (p[axis] - old[axis]) * scale;
        }
    };
    match &mut draw.shape {
        Shape::Line { a, b, .. } => {
            point(a);
            point(b);
        }
        Shape::Polyline { points, .. } => points.iter_mut().for_each(point),
        Shape::Circle { center, .. } | Shape::Asset { origin: center, .. } => point(center),
        Shape::Mesh { vertices, .. }
        | Shape::Grid { vertices, .. }
        | Shape::LitMesh { vertices, .. }
        | Shape::SurfaceCurve {
            points: vertices, ..
        } => {
            for vertex in vertices {
                let mut p = [vertex[0], vertex[1]];
                point(&mut p);
                vertex[..2].copy_from_slice(&p);
            }
        }
        Shape::Rect { rect, .. } => {
            let mut p = [rect[0], rect[1]];
            point(&mut p);
            rect[..2].copy_from_slice(&p);
        }
    }
    draw
}

const LOG_RATE: f64 = 1.0;
fn jerk(h: f64, delta: f64, start: [f64; 2], end: [f64; 2]) -> [f64; 3] {
    let (v, w) = (start[0] * h, end[0] * h);
    let (a, b) = (start[1] * h * h, end[1] * h * h);
    [
        6. * (10. * delta - 6. * v - 4. * w - 1.5 * a + 0.5 * b),
        24. * (-15. * delta + 8. * v + 7. * w + 1.5 * a - b),
        60. * (6. * delta - 3. * v - 3. * w - 0.5 * a + 0.5 * b),
    ]
}
fn velocity_controls(h: f64, d: f64, p: [f64; 2], q: [f64; 2]) -> [f64; 5] {
    [
        p[0],
        p[0] + h * p[1] / 4.,
        5. * d / h - 2. * p[0] - 2. * q[0] + h * (q[1] - p[1]) / 4.,
        q[0] - h * q[1] / 4.,
        q[0],
    ]
}
fn inner(a: [f64; 3], b: [f64; 3]) -> f64 {
    let mut v = 0.;
    for i in 0..3 {
        for j in 0..3 {
            v += a[i] * b[j] / (i + j + 1) as f64;
        }
    }
    v
}
fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn linear_solve(l: &[Vec<f64>], v: &[f64]) -> Vec<f64> {
    let n = v.len();
    let mut x = v.to_owned();
    for i in 0..n {
        x[i] = (x[i] - dot(&l[i][..i], &x[..i])) / l[i][i];
    }
    for i in (0..n).rev() {
        x[i] = (x[i] - (i + 1..n).map(|j| l[j][i] * x[j]).sum::<f64>()) / l[i][i];
    }
    x
}
fn derivatives(knots: &mut [CameraKey], axis: usize) {
    if knots.len() <= 2 {
        return;
    }
    let n = 2 * (knots.len() - 2);
    let mut hessian = vec![vec![0.; n]; n];
    let mut rhs = vec![0.; n];
    let mut planes = Vec::new();
    for s in 0..knots.len() - 1 {
        let h = knots[s + 1].time - knots[s].time;
        let d = knots[s + 1].pose[axis] - knots[s].pose[axis];
        let zero = [0.; 2];
        let base = jerk(h, d, zero, zero);
        let v0 = velocity_controls(h, d, zero, zero);
        let mut terms = Vec::new();
        for endpoint in 0..2 {
            let k = s + endpoint;
            if k == 0 || k + 1 == knots.len() {
                continue;
            }
            for param in 0..2 {
                let mut p = [zero; 2];
                p[endpoint][param] = 1.;
                terms.push((
                    2 * (k - 1) + param,
                    jerk(h, 0., p[0], p[1]),
                    velocity_controls(h, 0., p[0], p[1]),
                ));
            }
        }
        let factor = 1. / (h * h * h * h * h);
        for (i, a, _) in &terms {
            rhs[*i] -= factor * inner(base, *a);
            for (j, b, _) in &terms {
                hessian[*i][*j] += factor * inner(*a, *b);
            }
        }
        // Constrain the Bernstein coefficients of velocity. The convex hull
        // property then certifies the sign and log-scale rate for the entire interval.
        let sign = if d >= 0. { 1. } else { -1. };
        for k in 0..5 {
            let mut g = vec![0.; n];
            for (i, _, v) in &terms {
                g[*i] = v[k] * sign;
            }
            if g.iter().all(|x| *x == 0.) {
                continue;
            }
            planes.push((g.clone(), -sign * v0[k]));
            if axis == 2 || d == 0. {
                let limit = if d == 0. { 0. } else { LOG_RATE };
                planes.push((g.into_iter().map(|x| -x).collect(), v0[k] * sign - limit));
            }
        }
    }
    let mut l = vec![vec![0.; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let v = hessian[i][j] - dot(&l[i][..j], &l[j][..j]);
            if i == j {
                if v <= 0. || !v.is_finite() {
                    return;
                }
                l[i][j] = libm::sqrt(v);
            } else {
                l[i][j] = v / l[j][j];
            }
        }
    }
    let mut x = linear_solve(&l, &rhs);
    let planes: Vec<_> = planes
        .into_iter()
        .map(|(g, b)| {
            let z = linear_solve(&l, &g);
            let norm = dot(&z, &g);
            (g, b, z, norm)
        })
        .collect();
    let mut dual = vec![0.; planes.len()];
    for _ in 0..384 {
        let mut residual: f64 = 0.;
        for (i, (g, b, z, norm)) in planes.iter().enumerate() {
            let error = b - dot(g, &x);
            residual = residual.max(error);
            let next = (dual[i] + error / norm).max(0.);
            let diff = next - dual[i];
            dual[i] = next;
            for j in 0..n {
                x[j] += diff * z[j];
            }
        }
        if residual < 1e-10 {
            break;
        }
    }
    if x.iter().any(|a| !a.is_finite()) || planes.iter().any(|(g, b, _, _)| *b - dot(g, &x) > 1e-7)
    {
        return;
    } // zero derivatives are the feasible rest-to-rest solution
    for (i, k) in knots[1..=n / 2].iter_mut().enumerate() {
        k.velocity[axis] = x[2 * i];
        k.acceleration[axis] = x[2 * i + 1];
    }
}
pub fn track(beats: &[BeatTime], poses: &[[f64; 3]]) -> Vec<CameraKey> {
    let mut keys = Vec::new();
    if beats.is_empty() {
        return keys;
    }
    let mut start = 0;
    let mut inherited = None;
    for last in 0..beats.len() {
        if !beats[last].phrasing.eq_ignore_ascii_case("settle") && last + 1 < beats.len() {
            continue;
        }
        let key = |time, pose| CameraKey {
            time,
            pose,
            velocity: [0.; 3],
            acceleration: [0.; 3],
        };
        let mut phrase = vec![key(beats[start].start, inherited.unwrap_or(poses[start]))];
        for i in start..=last {
            phrase.push(key(beats[i].end, poses[i]));
        }
        // Cache only phrase-relative inputs, including its inherited barrier pose.
        // The absolute start can shift when narration changes an earlier phrase.
        static CACHE: crate::cache::Cache<Vec<CameraKey>> =
            std::sync::LazyLock::new(crate::cache::cache);
        let offset = beats[start].start;
        for k in &mut phrase {
            k.time -= offset;
        }
        let mut h = blake3::Hasher::new();
        h.update(&[u8::from(inherited.is_some())]);
        for k in &phrase {
            for x in [k.time, k.pose[0], k.pose[1], k.pose[2]] {
                h.update(&x.to_le_bytes());
            }
        }
        let cache_key = *h.finalize().as_bytes();
        if let Some(cached) = crate::cache::get(&CACHE, &cache_key) {
            phrase = cached;
        } else {
            // Make a fall in scale reachable by conservatively reducing the previous
            // free targets. The first point after a Settle is a fixed cached snapshot.
            for i in (0..phrase.len() - 1).rev() {
                if i == 0 && inherited.is_some() {
                    break;
                }
                let limit = (phrase[i + 1].time - phrase[i].time) * LOG_RATE / 5.;
                phrase[i].pose[2] = phrase[i].pose[2].min(phrase[i + 1].pose[2] + limit);
            }
            for i in 1..phrase.len() {
                let limit = (phrase[i].time - phrase[i - 1].time) * LOG_RATE / 5.;
                let z = phrase[i - 1].pose[2];
                phrase[i].pose[2] = phrase[i].pose[2].clamp(z - limit, z + limit);
            }
            for axis in 0..3 {
                derivatives(&mut phrase, axis);
            }
            crate::cache::insert(&CACHE, cache_key, phrase.clone());
        }
        // Return the original absolute knots exactly, avoiding a second rounding.
        phrase[0].time = beats[start].start;
        for (j, k) in phrase.iter_mut().skip(1).enumerate() {
            k.time = beats[start + j].end;
        }
        inherited = Some(phrase.last().unwrap().pose);
        if start > 0 {
            phrase.remove(0);
        }
        keys.extend(phrase);
        start = last + 1;
    }
    keys
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn phrase_barrier_stops_knots_and_keeps_prefix_immutable() {
        let mut bs = Vec::new();
        for i in 0..6 {
            bs.push(BeatTime {
                id: i.to_string(),
                start: i as f64,
                end: (i + 1) as f64,
                template: "".into(),
                phrasing: if i == 3 { "Settle" } else { "Build" }.into(),
            });
        }
        let mut p: Vec<_> = (0..6).map(|i| [i as f64, 0., 1.]).collect();
        let a = track(&bs, &p);
        assert!(a[2].velocity[0] > 0.);
        assert_eq!(a[4].velocity, [0.; 3]);
        assert_eq!(a[4].acceleration, [0.; 3]);
        p[4] = [40., 20., -2.];
        let b = track(&bs, &p);
        assert_eq!(a[..=4], b[..=4]);
    }
}
