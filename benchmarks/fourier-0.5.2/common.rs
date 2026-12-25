use noema_cli::{ir::Shape, native::*};
use std::f64::consts::{PI, TAU};
type P = [f64; 2];
type C = [u8; 4];
type S<'a> = Canvas<'a>;
const W: C = [232, 237, 245, 255];
const D: C = [148, 163, 184, 255];
const B: C = [88, 166, 255, 255];
const G: C = [78, 205, 196, 255];
const Y: C = [255, 209, 102, 255];
const R: C = [255, 107, 107, 255];
const V: C = [177, 151, 252, 255];
const K: C = [11, 16, 32, 255];
fn a(mut c: C, u: f64) -> C {
    c[3] = (u * 255.) as u8;
    c
}
fn plus(x: P, y: P) -> P {
    [x[0] + y[0], x[1] + y[1]]
}
fn mul([x, y]: P, [u, v]: P) -> P {
    [x * u - y * v, x * v + y * u]
}
fn rot(r: f64, t: f64) -> P {
    [r * t.cos(), r * t.sin()]
}
fn norm(z: P) -> f64 {
    z[0].hypot(z[1])
}
fn smooth(t: f64) -> f64 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn line(s: &mut S, p: P, q: P, c: C, w: f64) {
    s.shape(
        Shape::Line {
            a: p,
            b: q,
            width: w,
        },
        c,
    )
}
fn dot(s: &mut S, p: P, r: f64, c: C) {
    s.shape(
        Shape::Circle {
            center: p,
            radius: r,
        },
        c,
    )
}
fn path(s: &mut S, points: Vec<P>, color: C, width: f64, fill: bool) {
    if points.len() > 1 {
        s.shape(
            Shape::Polyline {
                points,
                width,
                closed: fill,
                fill,
            },
            color,
        )
    }
}
fn curve(s: &mut S, n: usize, f: impl Fn(f64) -> P, c: C, w: f64) {
    path(
        s,
        (0..=n).map(|i| f(i as f64 / n as f64)).collect(),
        c,
        w,
        false,
    )
}
fn ring(s: &mut S, p: P, r: f64, c: C, w: f64) {
    curve(
        s,
        ((r * 0.6) as usize).clamp(16, 500),
        |u| plus(p, rot(r, TAU * u)),
        c,
        w,
    )
}
fn txt(s: &mut S, id: &str, x: f64, y: f64, k: f64, c: C) {
    s.text_at(id, [x, y], [0.5, 0.5], k, c).unwrap();
}
fn fft(x: &mut [P], inv: bool) {
    let n = x.len();
    let mut j = 0;
    for i in 1..n {
        let mut b = n / 2;
        while j & b != 0 {
            j ^= b;
            b >>= 1
        }
        j ^= b;
        if j > i {
            x.swap(i, j)
        }
    }
    let mut h = 1;
    while h < n {
        let z = rot(1., if inv { PI } else { -PI } / h as f64);
        for t in x.chunks_exact_mut(h * 2) {
            let mut w = [1., 0.];
            for i in 0..h {
                let b = mul(w, t[i + h]);
                let p = t[i];
                t[i] = plus(p, b);
                t[i + h] = [p[0] - b[0], p[1] - b[1]];
                w = mul(w, z)
            }
        }
        h *= 2
    }
    if inv {
        for p in x {
            *p = mul(*p, [1. / n as f64, 0.])
        }
    }
}
fn fft2(x: &mut [P], n: usize, inv: bool) {
    for _ in 0..2 {
        for r in x.chunks_exact_mut(n) {
            fft(r, inv)
        }
        for i in 0..n {
            for j in 0..i {
                x.swap(i * n + j, j * n + i)
            }
        }
    }
}
fn gray(y: f64) -> C {
    let v = (y * 255.) as u8;
    [v, v, v, 255]
}
