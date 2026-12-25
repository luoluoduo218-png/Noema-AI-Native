//! Stateless timeline evaluator shared by raster backends and scene inspection.
use super::*;

pub fn smooth(u: f64) -> f64 {
    u * u * u * (10.0 + u * (-15.0 + 6.0 * u))
}
fn mix(a: f64, b: f64, u: f64) -> f64 {
    a + (b - a) * u
}
fn pt(a: Point, b: Point, u: f64) -> Point {
    [mix(a[0], b[0], u), mix(a[1], b[1], u)]
}
fn mix_vec3s(a: &[[f64; 3]], b: &[[f64; 3]], u: f64) -> Vec<[f64; 3]> {
    a.iter()
        .zip(b)
        .map(|(a, b)| std::array::from_fn(|i| mix(a[i], b[i], u)))
        .collect()
}

pub fn camera_at(keys: &[CameraKey], t: f64) -> [f64; 3] {
    let i = keys.partition_point(|k| k.time <= t);
    if i == 0 {
        return keys.first().map(|k| k.pose).unwrap_or([0.; 3]);
    }
    let a = &keys[i - 1];
    let Some(b) = keys.get(i) else { return a.pose };
    let h = b.time - a.time;
    let u = (t - a.time) / h;
    std::array::from_fn(|j| {
        let v = a.velocity[j] * h;
        let w = b.velocity[j] * h;
        let p = a.acceleration[j] * h * h;
        let q = b.acceleration[j] * h * h;
        let d = b.pose[j] - a.pose[j];
        let c3 = 10. * d - 6. * v - 4. * w - 1.5 * p + 0.5 * q;
        let c4 = -15. * d + 8. * v + 7. * w + 1.5 * p - q;
        let c5 = 6. * d - 3. * v - 3. * w - 0.5 * p + 0.5 * q;
        a.pose[j] + u * (v + u * (0.5 * p + u * (c3 + u * (c4 + u * c5))))
    })
}

fn resample(points: &[Point], closed: bool, n: usize) -> Vec<Point> {
    if points.len() < 2 {
        return vec![points.first().copied().unwrap_or_default(); n];
    }
    let count = points.len() + usize::from(closed);
    let vertex = |i: usize| {
        if i == points.len() {
            points[0]
        } else {
            points[i]
        }
    };
    let mut lengths = Vec::with_capacity(count);
    lengths.push(0.);
    for i in 1..count {
        let (a, b) = (points[i - 1], vertex(i));
        lengths.push(lengths[i - 1] + libm::hypot(a[0] - b[0], a[1] - b[1]));
    }
    let total = lengths[lengths.len() - 1];
    (0..n)
        .map(|i| {
            let d = total * i as f64 / (if closed { n } else { n - 1 }) as f64;
            let k = lengths
                .partition_point(|l| *l <= d)
                .saturating_sub(1)
                .min(count - 2);
            let span = lengths[k + 1] - lengths[k];
            pt(
                points[k],
                vertex(k + 1),
                if span > 0. {
                    (d - lengths[k]) / span
                } else {
                    0.
                },
            )
        })
        .collect()
}
pub fn morph_points(a: &[Point], b: &[Point], closed: bool, u: f64) -> Vec<Point> {
    let a = resample(a, closed, 128);
    let b = resample(b, closed, 128);
    let phase = if closed {
        // Score each cyclic alignment once, retaining the earliest tie.
        (0..128)
            .map(|k| {
                let score = a
                    .iter()
                    .enumerate()
                    .map(|(i, a)| {
                        let b = b[(i + k) % 128];
                        (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)
                    })
                    .sum::<f64>();
                (k, score)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap()
            .0
    } else {
        0
    };
    a.iter()
        .enumerate()
        .map(|(i, &a)| pt(a, b[(i + phase) % 128], u))
        .collect()
}
pub(crate) fn interp(a: &Shape, b: &Shape, u: f64) -> Option<Shape> {
    use Shape::*;
    Some(match (a, b) {
        (
            Mesh {
                vertices: p,
                faces: f,
            },
            Mesh {
                vertices: q,
                faces: g,
            },
        ) if f == g && p.len() == q.len() => Mesh {
            faces: f.clone(),
            vertices: p
                .iter()
                .zip(q)
                .map(|(a, b)| std::array::from_fn(|i| mix(a[i], b[i], u)))
                .collect(),
        },
        (
            LitMesh {
                vertices: p,
                faces: f,
                normals: n,
                vertex_colors: c,
            },
            LitMesh {
                vertices: q,
                faces: g,
                normals: m,
                vertex_colors: d,
            },
        ) if f == g && p.len() == q.len() && n.len() == m.len() && c.len() == d.len() => LitMesh {
            faces: f.clone(),
            vertices: mix_vec3s(p, q, u),
            normals: mix_vec3s(n, m, u),
            vertex_colors: c
                .iter()
                .zip(d)
                .map(|(a, b)| {
                    std::array::from_fn(|i| mix(a[i] as f64, b[i] as f64, u).round() as u8)
                })
                .collect(),
        },
        (
            Grid {
                vertices: p,
                size: f,
                normals: n,
                vertex_colors: c,
            },
            Grid {
                vertices: q,
                size: g,
                normals: m,
                vertex_colors: d,
            },
        ) if f == g && p.len() == q.len() && n.len() == m.len() && c.len() == d.len() => Grid {
            size: *f,
            vertices: mix_vec3s(p, q, u),
            normals: mix_vec3s(n, m, u),
            vertex_colors: c
                .iter()
                .zip(d)
                .map(|(a, b)| {
                    std::array::from_fn(|i| mix(a[i] as f64, b[i] as f64, u).round() as u8)
                })
                .collect(),
        },
        (
            SurfaceCurve {
                points: a,
                width: w,
                depth_bias: b,
            },
            SurfaceCurve {
                points: p,
                width: v,
                depth_bias: d,
            },
        ) if a.len() == p.len() => SurfaceCurve {
            points: mix_vec3s(a, p, u),
            width: mix(*w, *v, u),
            depth_bias: mix(*b, *d, u),
        },
        (
            Line {
                a: x,
                b: y,
                width: w,
            },
            Line {
                a: p,
                b: q,
                width: v,
            },
        ) => Line {
            a: pt(*x, *p, u),
            b: pt(*y, *q, u),
            width: mix(*w, *v, u),
        },
        (Rect { rect: x, radius: r }, Rect { rect: y, radius: s }) => Rect {
            rect: std::array::from_fn(|i| mix(x[i], y[i], u)),
            radius: mix(*r, *s, u),
        },
        (
            Circle {
                center: x,
                radius: r,
            },
            Circle {
                center: y,
                radius: s,
            },
        ) => Circle {
            center: pt(*x, *y, u),
            radius: mix(*r, *s, u),
        },
        (
            Asset {
                key: k,
                origin: x,
                scale: r,
            },
            Asset {
                key: l,
                origin: y,
                scale: s,
            },
        ) if k == l => Asset {
            key: k.clone(),
            origin: pt(*x, *y, u),
            scale: mix(*r, *s, u),
        },
        (
            Polyline {
                points: p,
                width: w,
                closed: c,
                fill: f,
            },
            Polyline {
                points: q,
                width: v,
                closed: d,
                fill: g,
            },
        ) if c == d && f == g => Polyline {
            points: if p.len() == q.len() {
                p.iter().zip(q).map(|(&x, &y)| pt(x, y, u)).collect()
            } else {
                morph_points(p, q, *c, u)
            },
            width: mix(*w, *v, u),
            closed: *c,
            fill: *f,
        },
        _ => return None,
    })
}
pub fn project_draw(draw: &mut Draw, cam: [f64; 3]) {
    let origin = draw.camera_origin.take();
    let delta = std::mem::take(&mut draw.screen_offset);
    if origin.is_none() && delta == [0., 0.] {
        return;
    }
    let s = libm::exp(cam[2]);
    let point = |p: &mut Point| {
        if let Some(o) = origin {
            *p = [o[0] + (p[0] - cam[0]) * s, o[1] - (p[1] - cam[1]) * s];
        }
        p[0] += delta[0];
        p[1] += delta[1];
    };
    match &mut draw.shape {
        Shape::Mesh { vertices, .. }
        | Shape::Grid { vertices, .. }
        | Shape::LitMesh { vertices, .. }
        | Shape::SurfaceCurve {
            points: vertices, ..
        } => {
            for v in vertices {
                let mut p = [v[0], v[1]];
                point(&mut p);
                v[0] = p[0];
                v[1] = p[1];
            }
        }
        Shape::Line { a, b, .. } => {
            point(a);
            point(b);
        }
        Shape::Polyline { points, .. } => points.iter_mut().for_each(point),
        Shape::Rect { rect, .. } => {
            let mut p = [rect[0], rect[1]];
            point(&mut p);
            rect[0] = p[0];
            rect[1] = p[1];
        }
        Shape::Circle { center, .. } => point(center),
        Shape::Asset { origin, .. } => point(origin),
    }
    if let (Some(_), Shape::LitMesh { normals, .. } | Shape::Grid { normals, .. }) =
        (origin, &mut draw.shape)
    {
        for normal in normals {
            normal[1] = -normal[1];
        }
    }
}
/// Interpolate one visual instance before projection or readout expansion.
pub(crate) fn eval_track(ir: &ResolvedScene, track: &Track, t: f64, mut push: impl FnMut(Draw)) {
    let keys = &track.keys;
    if keys.is_empty() || t < keys[0].time || t > keys[keys.len() - 1].time {
        return;
    }
    let i = keys.partition_point(|k| k.time <= t);
    let a = &keys[i - 1];
    let Some(b) = keys.get(i) else {
        push(a.draw.clone());
        return;
    };
    if t == a.time || a.draw == b.draw {
        push(a.draw.clone());
        return;
    }
    let phase = (t - a.time) / (b.time - a.time);
    let u = if ir.motion.linear.contains(&a.draw.id.instance_path) {
        phase
    } else {
        smooth(phase)
    };
    if let Some(shape) = interp(&a.draw.shape, &b.draw.shape, u) {
        // Do not clone a potentially large key just to replace its geometry.
        let mut d = Draw {
            shape,
            id: a.draw.id.clone(),
            camera_origin: a.draw.camera_origin,
            screen_offset: a.draw.screen_offset,
            opacity: a.draw.opacity,
            color: a.draw.color,
            layer: a.draw.layer,
            semantic: a.draw.semantic.clone(),
        };
        d.opacity = mix(d.opacity, b.draw.opacity, u);
        d.color = std::array::from_fn(|j| {
            mix(a.draw.color[j] as f64, b.draw.color[j] as f64, u).round() as u8
        });
        d.screen_offset = pt(d.screen_offset, b.draw.screen_offset, u);
        if let (Some(x), Some(y)) = (d.camera_origin, b.draw.camera_origin) {
            d.camera_origin = Some(pt(x, y, u));
        }
        push(d);
    } else {
        let mut d = a.draw.clone();
        d.opacity *= 1. - u;
        push(d);
        let mut d = b.draw.clone();
        d.opacity *= u;
        push(d);
    }
}
pub fn eval(ir: &ResolvedScene, t: f64) -> FrameScene {
    let t = t.clamp(0., ir.duration);
    let camera = camera_at(&ir.camera_track, t);
    let mut draws = Vec::new();
    let mut push = |mut d: Draw| {
        if d.opacity > 0. && d.color[3] > 0 {
            if let Some((span, part)) = ir.motion.chord(&d.id.instance_path, t) {
                let Some(shape) = span.shape(part, camera, &ir.parameters, t, &d) else {
                    return;
                };
                d.shape = shape;
                d.camera_origin = None;
                d.screen_offset = [0.; 2];
            }
            project_draw(&mut d, camera);
            if !crate::readout::readout_digits(ir, &d, t, &mut draws) {
                draws.push(d);
            }
        }
    };
    for track in &ir.tracks {
        eval_track(ir, track, t, &mut push);
    }
    crate::expand_contours(
        &mut draws,
        &ir.motion.contours,
        &ir.parameters,
        t,
        &ir.assets,
    );
    crate::arrange_pointers(&mut draws, &ir.motion.pointers, &ir.parameters, t);
    ir.motion
        .resample_plots(&mut draws, &ir.parameters, t, camera, true);
    ir.motion
        .resample_observations(&mut draws, &ir.parameters, t, camera);
    if let Some(caption) = ir.caption_span_at(t) {
        draws.extend(caption.lines.iter().cloned());
    }
    crate::callout::animate(&mut draws, &ir.motion.callouts, t);
    draws.sort_by(|a, b| a.layer.cmp(&b.layer).then_with(|| a.id.cmp(&b.id)));
    FrameScene {
        viewport: ir.viewport,
        background: ir.background,
        draws,
        camera,
    }
}
