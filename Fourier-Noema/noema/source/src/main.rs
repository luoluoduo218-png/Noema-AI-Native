use noema_ir::{Asset, Color, Draw, FrameScene, Point as P, Shape, VisualInstanceId};
use noema_math::{spectral::*, Complex as C};
use noema_render::{CpuRenderer, RendererBackend};
use rayon::prelude::*;
use std::{
    collections::BTreeMap,
    f64::consts::{PI, TAU},
    io::Write,
    sync::{Arc, LazyLock, Mutex},
    time::Instant,
};
include!("path.rs");
const B: Color = [88, 166, 255, 255];
const T: Color = [78, 205, 196, 255];
const Y: Color = [255, 209, 102, 255];
const V: Color = [177, 151, 252, 255];
const R: Color = [255, 107, 107, 255];
const W: Color = [232, 237, 245, 255];
const M: Color = [148, 163, 184, 255];
const G: Color = [49, 67, 98, 255];
const BG: Color = [11, 16, 32, 255];
fn fade(mut c: Color, a: f64) -> Color {
    c[3] = (255. * a.clamp(0., 1.)) as u8;
    c
}
fn s(t: f64) -> f64 {
    let q = t.clamp(0., 1.);
    q * q * (3. - 2. * q)
}
fn pts(n: usize, f: impl Fn(f64) -> P) -> Vec<P> {
    (0..=n).map(|i| f(i as f64 / n as f64)).collect()
}
static FONTS: LazyLock<Mutex<BTreeMap<String, Asset>>> = LazyLock::new(Default::default);
static CPU: LazyLock<Mutex<Option<(usize, Arc<CpuRenderer>)>>> = LazyLock::new(Default::default);
struct Page {
    f: FrameScene,
    images: Vec<(usize, usize, usize, usize, Vec<Color>)>,
    math: f64,
}
impl Page {
    fn new() -> Self {
        Self {
            f: FrameScene {
                viewport: [1920., 1080.],
                background: BG,
                draws: vec![],
                camera: [0., 0., 1.],
            },
            images: vec![],
            math: 0.,
        }
    }
    fn add(&mut self, shape: Shape, color: Color) {
        self.f.draws.push(Draw {
            id: VisualInstanceId {
                math_id: String::new(),
                instance_path: String::new(),
            },
            camera_origin: None,
            screen_offset: [0.; 2],
            shape,
            color,
            opacity: 1.,
            semantic: String::new(),
            layer: 0,
        })
    }
    fn line(&mut self, a: P, b: P, c: Color, width: f64) {
        self.add(Shape::Line { a, b, width }, c)
    }
    fn poly(&mut self, points: Vec<P>, c: Color, width: f64) {
        if points.len() > 1 {
            self.add(
                Shape::Polyline {
                    points,
                    width,
                    closed: false,
                    fill: false,
                },
                c,
            )
        }
    }
    fn fill(&mut self, points: Vec<P>, c: Color) {
        self.add(
            Shape::Polyline {
                points,
                width: 0.,
                closed: true,
                fill: true,
            },
            c,
        )
    }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, c: Color) {
        self.add(
            Shape::Rect {
                rect: [x, y, w, h],
                radius: 0.,
            },
            c,
        )
    }
    fn dot(&mut self, center: P, radius: f64, c: Color) {
        if radius > 0. {
            self.add(Shape::Circle { center, radius }, c)
        }
    }
    fn glow(&mut self, p: P, c: Color) {
        for i in (1..=7).rev() {
            self.dot(p, 5. + i as f64 * 3., fade(c, 0.06))
        }
        self.dot(p, 7., c);
        self.dot(p, 3., W)
    }
    fn ring(&mut self, [x, y]: P, r: f64, c: Color, w: f64) {
        self.poly(
            pts(((r * 1.6) as usize).clamp(12, 900), |a| {
                [x + r * (a * TAU).cos(), y + r * (a * TAU).sin()]
            }),
            c,
            w,
        )
    }
    fn arrow(&mut self, a: P, b: P, c: Color, w: f64) {
        self.line(a, b, c, w);
        let u = b[0] - a[0];
        let v = b[1] - a[1];
        let l = u.hypot(v);
        if l > 8. {
            let k = (w * 3.5).min(l * 0.4) / l;
            self.fill(
                vec![
                    b,
                    [b[0] - k * (u + 0.47 * v), b[1] - k * (v - 0.47 * u)],
                    [b[0] - k * (u - 0.47 * v), b[1] - k * (v + 0.47 * u)],
                ],
                c,
            )
        }
    }
    fn txt(&mut self, x: f64, y: f64, h: f64, c: Color, key: &str) {
        self.fit(x, y, h, c, key, 1800.)
    }
    fn fit(&mut self, x: f64, y: f64, h: f64, c: Color, key: &str, max: f64) {
        if key.trim().is_empty() {
            return;
        }
        let mut bank = FONTS.lock().unwrap();
        let a = bank.entry(key.into()).or_insert_with(|| {
            if let Some(m) = key.strip_prefix('$') {
                noema_math_layout::layout_math(m, 40.)
            } else {
                noema_math_layout::layout_text(key, 40.)
            }
            .unwrap_or_else(|e| panic!("{key} {e}"))
        });
        let scale = (h / 40.).min(max / a.width);
        self.add(
            Shape::Asset {
                key: key.into(),
                origin: [x - a.width * scale / 2., y - a.height * scale / 2.],
                scale,
            },
            c,
        )
    }
    fn num(&mut self, x: f64, y: f64, h: f64, c: Color, v: String) {
        let dx = h * 0.61;
        let l = v.len() as f64;
        for (i, a) in v.chars().enumerate() {
            self.txt(x + (i as f64 + 0.5 - l / 2.) * dx, y, h, c, &a.to_string())
        }
    }
    fn lead(&mut self, a: P, [x, y]: P, c: Color, k: &str, q: f64) {
        let d = if a[0] < x { -1. } else { 1. };
        let b = [x + d * 114., y];
        let m = [x + d * 154., y];
        let mix = |u: P, v: P, t: f64| [u[0] + (v[0] - u[0]) * t, u[1] + (v[1] - u[1]) * t];
        self.dot(a, 4., fade(c, q));
        self.poly(
            vec![
                a,
                mix(a, m, s(q * 1.5)),
                mix(mix(a, m, s(q * 1.5)), b, s(3. * q - 2.)),
            ],
            fade(c, q),
            1.7,
        );
        self.fit(x, y, 24., fade(c, q), k, 210.)
    }
    fn axis(&mut self, x: f64, y: f64, w: f64, h: f64) {
        for i in 0..=8 {
            let a = x + w * i as f64 / 8.;
            self.line([a, y - h], [a, y + h], fade(G, 0.55), 1.3)
        }
        self.line([x, y], [x + w, y], M, 1.6);
        self.line([x, y - h], [x, y + h], M, 1.6)
    }
    fn paint(self, w: usize) -> Vec<u8> {
        let h = w * 9 / 16;
        let mut out = vec![0; w * h * 4];
        let cpu = {
            let bank = FONTS.lock().unwrap();
            let mut cpu = CPU.lock().unwrap();
            if cpu.as_ref().map(|a| a.0) != Some(bank.len()) {
                *cpu = Some((bank.len(), Arc::new(CpuRenderer::from_assets(&bank))))
            }
            cpu.as_ref().unwrap().1.clone()
        };
        cpu.render_frame(&self.f, w as u32, h as u32, &mut out)
            .unwrap();
        for (x, y, l, n, v) in self.images {
            let side = l * w / 1920;
            for j in 0..side {
                for i in 0..side {
                    let p = 4 * ((j + y * w / 1920) * w + i + x * w / 1920);
                    out[p..p + 4].copy_from_slice(&v[(j * n / side) * n + i * n / side])
                }
            }
        }
        out
    }
}
include!("scenes.rs");
fn main() {
    if std::env::args().nth(1).as_deref() == Some("probe") {
        probes();
        return;
    }
    let start = Instant::now();
    let args: Vec<_> = std::env::args().collect();
    let arg = |i: usize| args[i].parse::<usize>().unwrap();
    let (id, n, w, fps, len, offset) = (&args[1], arg(2), arg(3), arg(4), arg(5), arg(6));
    rayon::ThreadPoolBuilder::new()
        .num_threads(arg(7))
        .build_global()
        .unwrap();
    let mut out = std::io::stdout().lock();
    eprintln!("init,{}", start.elapsed().as_secs_f64());
    for a in (offset..offset + len).step_by(arg(7)) {
        let frames: Vec<_> = (a..(a + arg(7)).min(offset + len))
            .into_par_iter()
            .map(|i| {
                let b = Instant::now();
                let mut p = Page::new();
                p.scene(id, n, i as f64 / fps as f64);
                let u = b.elapsed().as_secs_f64();
                let math = p.math;
                let data = p.paint(w);
                (i, data, math, u, b.elapsed().as_secs_f64() - u)
            })
            .collect();
        for (i, data, math, u, d) in frames {
            let b = Instant::now();
            out.write_all(&data).unwrap();
            eprintln!(
                "{i},{math},{u},{d},{},{}",
                b.elapsed().as_secs_f64(),
                start.elapsed().as_secs_f64()
            )
        }
    }
}
include!("models.rs");
include!("film.rs");
include!("probe.rs");
