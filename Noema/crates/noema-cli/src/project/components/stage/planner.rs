//! Score camera paths on the existing mesh, without drawing candidate frames.
use super::*;
const SIDE: usize = 17;
const STEPS: usize = 9;
type Shot = [Vec3; 2];

#[derive(Serialize)]
pub(super) struct Decision {
    pub(super) poses: Shot,
    pub(super) probe_risk_samples: usize,
    pub(super) section_risk_samples: usize,
    samples: usize,
    review_q: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) worst_occlusion: Option<(f64, [f64; 2], &'static str)>,
}

// Screen-space depth uses the same perspective division as the CPU grid.
// Ignore narrow gaps where the coarse mesh may differ from the final surface.
fn behind(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> bool {
    let cross = |x: Vec3, y: Vec3| (x[0] - a[0]) * (y[1] - a[1]) - (x[1] - a[1]) * (y[0] - a[0]);
    let det = cross(b, c);
    if det.abs() < 1e-10 {
        return false;
    }
    let u = cross(p, c) / det;
    let v = cross(b, p) / det;
    u >= 0. && v >= 0. && u + v <= 1. && p[2] > a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]) + 0.025
}
fn hidden(p: Vec3, grid: &[Vec3]) -> bool {
    for y in 0..SIDE - 1 {
        for x in 0..SIDE - 1 {
            let i = y * SIDE + x;
            let (a, b, c, d) = (grid[i], grid[i + 1], grid[i + SIDE], grid[i + SIDE + 1]);
            if p[0] < a[0].min(b[0]).min(c[0]).min(d[0])
                || p[0] > a[0].max(b[0]).max(c[0]).max(d[0])
                || p[1] < a[1].min(b[1]).min(c[1]).min(d[1])
                || p[1] > a[1].max(b[1]).max(c[1]).max(d[1])
            {
                continue;
            }
            if behind(p, a, b, c) || behind(p, d, b, c) {
                return true;
            }
        }
    }
    false
}
fn span(points: &[Vec3]) -> [f64; 2] {
    std::array::from_fn(|i| {
        let (lo, hi) = points
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| {
                (l.min(p[i]), h.max(p[i]))
            });
        hi - lo
    })
}
pub(super) fn choose(stage: &Stage) -> Decision {
    let mesh: [Vec3; SIDE * SIDE] =
        std::array::from_fn(|i| stage.sample((i % SIDE) as f64 / 16., (i / SIDE) as f64 / 16.));
    let mut eval = stage.equations.evaluator();
    let samples: [_; STEPS] = std::array::from_fn(|i| {
        let q = match i {
            _ if stage.travel == 1. => i as f64 / (STEPS - 1) as f64,
            0..=6 => i as f64 * stage.travel / 6.,
            7 => stage.travel + (1. - stage.travel) * 0.5,
            _ => 1.,
        };
        let at = coord(stage.sweep, (q / stage.travel).min(1.));
        let s = fraction(stage.domain, at);
        let mut point =
            |t| eval(at, coord(stage.other, t)).map_or_else(|_| stage.sample(s, t), |v| v.0);
        let marker = point(stage.probe);
        let section: [Vec3; 5] = std::array::from_fn(|k| point(k as f64 / 4.));
        (q, marker, section)
    });
    let mut best = None;
    let mut best_score = f64::NEG_INFINITY;
    let mut score = |poses: Shot| {
        let mut plan = Decision {
            poses,
            probe_risk_samples: 0,
            section_risk_samples: 0,
            samples: 0,
            review_q: 0.5,
            worst_occlusion: None,
        };
        let mut min = f64::INFINITY;
        let mut sum = 0.;
        let mut obscured = f64::INFINITY;
        let mut worst = f64::INFINITY;
        let mut prev = None;
        for (q, probe, section) in samples {
            if prev == Some(q) {
                continue;
            }
            prev = Some(q);
            let project = stage.projector(poses, q);
            let grid = mesh.map(&project);
            let scale = Stage::fit(grid.iter().copied());
            let marker = project(probe);
            let section = section.map(project);
            let blocked = hidden(marker, &grid);
            let occluded = section.map(|p| hidden(p, &grid));
            let missing = occluded.iter().filter(|&&v| v).count();
            let [w, h] = span(&grid);
            let [x, y] = span(&section);
            let coverage = w * h * scale * scale / (952. * 660.);
            let length = (x.hypot(y) * scale / 460.).min(1.);
            let edge = ((476. - marker[0].abs() * scale).min(330. - marker[1].abs() * scale) / 42.)
                .clamp(0., 1.);
            let quality = 3. * coverage + length + 0.3 * edge
                - 1.2 * missing as f64
                - if blocked { 12. } else { 0. };
            plan.samples += 1;
            plan.probe_risk_samples += usize::from(blocked);
            plan.section_risk_samples += usize::from(missing >= 2);
            if (blocked || missing >= 2) && quality < obscured {
                obscured = quality;
                let (target, why) = if blocked {
                    (marker, "probe")
                } else {
                    (
                        section[occluded
                            .iter()
                            .enumerate()
                            .filter(|(_, v)| **v)
                            .nth(missing / 2)
                            .unwrap()
                            .0],
                        "section",
                    )
                };
                plan.worst_occlusion = Some((q, [target[0], target[1]], why));
            }
            if q > 0. && q < 1. && quality < worst {
                worst = quality;
                plan.review_q = q;
            }
            min = min.min(quality);
            sum += quality;
        }
        // Penalize the least legible moment as well as sustained occlusion.
        let movement = (poses[0][0] - poses[1][0]).abs();
        let rank = min + sum / plan.samples as f64 - 0.002 * movement;
        if rank > best_score {
            best_score = rank;
            best = Some(plan)
        }
    };
    score(stage.camera);
    for angle in [-150., -90., -30., 30., 90., 150.] {
        for pitch in [24., 54.] {
            score([[angle, pitch, 1.]; 2]);
            score([[angle - 20., pitch - 6., 1.], [angle + 20., pitch + 6., 1.]]);
        }
    }
    best.unwrap()
}
