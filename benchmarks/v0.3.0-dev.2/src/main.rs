use noema_ir::{Asset, Color, Draw, FrameClock, FrameScene, Point as P, Shape, VisualInstanceId};
use noema_math::{spectral::*, Complex as C};
use noema_render::{
    encode_plan_with_config, CpuRenderer, Image, Layer, PointBatch, Sampling, StreamConfig,
    VideoPlan, VideoProfile,
};
use std::{
    collections::BTreeMap,
    f64::consts::{PI, TAU},
    sync::OnceLock,
    time::Instant,
};
const W: Color = [232, 237, 245, 255];
const G: Color = [255, 209, 102, 255];
const B: Color = [88, 166, 255, 255];
const A: Color = [78, 205, 196, 255];
const V: Color = [177, 151, 252, 255];
const R: Color = [255, 107, 107, 255];
const M: Color = [148, 163, 184, 255];
const D: Color = [52, 70, 102, 255];
const BG: Color = [11, 16, 32, 255];
fn alpha(mut c: Color, q: f64) -> Color {
    c[3] = (255. * q) as u8;
    c
}
fn sat(q: f64) -> f64 {
    q.clamp(0., 1.)
}
fn s(q: f64) -> f64 {
    sat(q).powi(2) * (3. - 2. * sat(q))
}
fn pts(n: usize, f: impl Fn(f64) -> P) -> Vec<P> {
    (0..=n).map(|i| f(i as f64 / n as f64)).collect()
}
struct Page {
    f: FrameScene,
    assets: BTreeMap<String, Asset>,
    images: Vec<([f64; 4], Image)>,
    cloud: Option<PointBatch>,
}
impl Page {
    fn new() -> Self {
        Self {
            f: FrameScene {
                viewport: [1600., 900.],
                background: BG,
                camera: [0.; 3],
                draws: vec![],
            },
            assets: BTreeMap::new(),
            images: vec![],
            cloud: None,
        }
    }
    fn add(&mut self, shape: Shape, color: Color) {
        self.f.draws.push(Draw {
            id: VisualInstanceId {
                math_id: String::new(),
                instance_path: String::new(),
            },
            layer: 0,
            shape,
            color,
            opacity: 1.,
            semantic: String::new(),
            screen_offset: [0.; 2],
            camera_origin: None,
        })
    }
    fn line(&mut self, a: P, b: P, c: Color, width: f64) {
        self.add(Shape::Line { a, b, width }, c)
    }
    fn poly(&mut self, points: Vec<P>, c: Color, width: f64) {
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
    fn curve(&mut self, n: usize, c: Color, w: f64, f: impl Fn(f64) -> P) {
        self.poly(pts(n, f), c, w)
    }
    fn dot(&mut self, center: P, radius: f64, c: Color) {
        self.add(Shape::Circle { center, radius }, c)
    }
    fn ring(&mut self, [x, y]: P, r: f64, c: Color) {
        self.curve(((r.sqrt() * 6.) as usize).clamp(8, 800), c, 1.6, |q| {
            [x + r * (TAU * q).cos(), y - r * (TAU * q).sin()]
        })
    }
    fn pen(&mut self, p: P, c: Color) {
        for i in [24., 16., 10., 5.] {
            self.dot(p, i, alpha(c, (6. / i).powi(2)))
        }
        self.dot(p, 3., W)
    }
    fn txt(&mut self, x: f64, y: f64, size: f64, c: Color, name: &str, limit: f64) {
        let key = name.to_string();
        thread_local! {static CACHE:std::cell::RefCell<BTreeMap<String,Asset>>=Default::default();}
        let a = self.assets.entry(key.clone()).or_insert_with(|| {
            CACHE.with(|b| {
                let mut m = b.borrow_mut();
                if m.len() > 500 {
                    m.clear()
                }
                m.entry(key.clone())
                    .or_insert_with(|| {
                        if let Some(t) = name.strip_prefix('$') {
                            noema_math_layout::layout_math(t, 36.)
                        } else {
                            noema_math_layout::layout_text(name, 36.)
                        }
                        .unwrap_or_else(|e| panic!("{name} {e}"))
                    })
                    .clone()
            })
        });
        let scale = (size / 36.).min(limit / a.width);
        let origin = [x - a.width * scale / 2., y - a.height * scale / 2.];
        self.add(Shape::Asset { key, origin, scale }, c)
    }
    fn label(&mut self, x: f64, y: f64, c: Color, t: &str) {
        self.txt(x, y, 23., c, t, 360.)
    }
    fn math(&mut self, t: &str) {
        self.txt(800., 142., 36., W, t, 1420.)
    }
    fn lead(&mut self, p: P, x: f64, y: f64, t: &str, c: Color, q: f64) {
        let z = s(q);
        let end = [x, y + 18.];
        let mid = [x + (p[0] - x) * 0.45, end[1]];
        self.poly(
            vec![
                p,
                [p[0] + z * (mid[0] - p[0]), p[1] + z * (mid[1] - p[1])],
                [p[0] + z * (x - p[0]), p[1] + z * (end[1] - p[1])],
            ],
            alpha(c, z * 0.8),
            1.5,
        );
        self.dot(p, 5. * z, c);
        self.label(x, y, alpha(c, z), t)
    }
    fn axis(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.line([x, y], [x + w, y], D, 2.);
        self.line([x, y - h], [x, y + h], D, 2.)
    }
    fn paint(&self, w: u32, buf: &mut [u8]) -> Result<(), String> {
        let mut layers: Vec<_> = self
            .images
            .iter()
            .map(|(rect, img)| Layer::image(0, *rect, img, Sampling::Bilinear))
            .collect();
        if let Some(b) = &self.cloud {
            layers.push(Layer::points(0, b))
        }
        CpuRenderer::from_assets(&self.assets).render_layers(&self.f, &layers, w, w * 9 / 16, buf)
    }
}
fn main() -> Result<(), String> {
    let start = Instant::now();
    let args: Vec<_> = std::env::args().collect();
    let id = args[1].as_str();
    let ch = id.parse::<usize>().unwrap_or(0);
    let w = args[2].parse::<u32>().unwrap();
    let fps = args[3].parse().unwrap();
    let book: Vec<_> = include_str!("../storyboard.txt")
        .lines()
        .nth(ch.saturating_sub(1))
        .unwrap()
        .split('|')
        .collect();
    let dur = if ch == 0 {
        5.
    } else {
        book[0].parse().unwrap()
    };
    let clock = FrameClock::new(dur, fps)?;
    let report = encode_plan_with_config(
        VideoPlan {
            clock,
            scene: None,
            chapters: None,
        },
        w,
        w * 9 / 16,
        args[4].as_ref(),
        None,
        VideoProfile::H264,
        StreamConfig {
            max_workers: 6,
            budget_bytes: 1024 << 20,
            scratch_per_worker: 128 << 20,
        },
        |i, buf| {
            let a = Instant::now();
            let t = clock.time(i).unwrap();
            let q = t / dur;
            let mut p = Page::new();
            if ch > 0 {
                let j = ((book.len() - 2) as f64 * q) as usize;
                scene(&mut p, ch, t, q, j);
                if ch == 9 {
                    let a = (q * 7.).fract();
                    let amount = 1. - s(a * 9.) * if j < 6 { s((1. - a) * 9.) } else { 1. };
                    p.add(
                        Shape::Rect {
                            rect: [0., 85., 1600., 715.],
                            radius: 0.,
                        },
                        alpha(BG, amount),
                    )
                }

                p.line([68., 84.], [1532., 84.], D, 1.5);
                p.line([68., 84.], [68. + 1464. * q, 84.], A, 3.);
                p.txt(128., 44., 19., A, &format!("F   /   {ch:02}"), 120.);
                p.txt(800., 43., 34., W, book[1], 980.);
                p.txt(1410., 44., 19., M, "FOURIER ANALYSIS", 235.);
                p.line([68., 803.], [1532., 803.], D, 1.);
                p.txt(800., 849., 29., W, book[2 + j], 1470.);
            } else {
                stress(&mut p, id, q)
            }
            let b = Instant::now();
            p.paint(w, buf)?;
            let d = Instant::now();
            if ch == 1 || ch == 9 {
                let z = if ch == 1 {
                    s(t / 1.5)
                } else {
                    s((dur - t) / 1.6)
                };
                if z < 1. {
                    for px in buf.chunks_exact_mut(4) {
                        for v in &mut px[..3] {
                            *v = (*v as f64 * z) as u8
                        }
                    }
                }
            }
            eprintln!(
                "frame,{i},{:0.6},{:0.6},{:0.6}",
                b.duration_since(a).as_secs_f64(),
                d.duration_since(b).as_secs_f64(),
                start.elapsed().as_secs_f64()
            );
            Ok(())
        },
    )?;
    println!("{}", report.json());
    Ok(())
}
fn scene(p: &mut Page, ch: usize, t: f64, q: f64, j: usize) {
    match ch {
        1 => rotate(p, t),
        2 => waves(p, t),
        3 => gibbs(p, t),
        4 => draw(p, t, 0),
        5 => signal(p, t),
        6 => conv(p, t),
        7 => picture(p, t, 512),
        8 => heat(p, t, 128),
        _ => {
            let r = q * 7.;
            let z = r.fract();
            match j {
                0 => rotate(p, 25. + 6. * z),
                1 => waves(p, 35. + 32. * z),
                2 => draw(p, 111. + 8. * z, 0),
                3 => signal(p, 10. + 15. * z),
                4 => picture(p, 36. + 13. * z, 512),
                5 => heat(p, 77. + 33. * z, 128),
                _ => rotate(p, 35. + 2.7 * z),
            }
        }
    }
}
include!("first.rs");
include!("later.rs");
#[cfg(test)]
include!("checks.rs");
