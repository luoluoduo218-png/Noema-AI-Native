use noema_ir::{Asset, Color, Draw, FrameScene, Shape, VisualInstanceId};
use noema_math::{spectral::*, Complex as C};
use noema_render::{encode_frames, CpuRenderer, RendererBackend, VideoProfile};
use std::{
    collections::BTreeMap,
    f64::consts::{PI, TAU},
    io::Write,
    sync::Mutex,
    time::Instant,
};
type P = [f64; 2];
const BG: Color = [11, 16, 32, 255];
const W: Color = [232, 237, 245, 255];
const Y: Color = [255, 209, 102, 255];
const B: Color = [88, 166, 255, 255];
const G: Color = [78, 205, 196, 255];
const R: Color = [255, 107, 107, 255];
const V: Color = [177, 151, 252, 255];
const L: Color = [148, 163, 184, 255];
const D: Color = [44, 62, 91, 255];
fn ease(x: f64) -> f64 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn mix(a: P, b: P, t: f64) -> P {
    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
}
fn polar([x, y]: P, r: f64, a: f64) -> P {
    [x + r * a.cos(), y - r * a.sin()]
}
fn points(n: usize, g: impl Fn(f64) -> P) -> Vec<P> {
    (0..n).map(|i| g(i as f64 / (n - 1) as f64)).collect()
}
fn fade(mut c: Color, x: f64) -> Color {
    c[3] = (255. * x.clamp(0., 1.)) as u8;
    c
}
fn image(n: usize, name: &str) -> Vec<C> {
    let raw = std::fs::read(format!("data/{name}{n}.pgm")).unwrap();
    let mut v: Vec<_> = raw[raw.len() - n * n..]
        .iter()
        .map(|&a| C {
            re: a as f64 / 255.,
            im: 0.,
        })
        .collect();
    fft2(&mut v, n, false).unwrap();
    v
}
struct Model {
    assets: BTreeMap<String, Asset>,
    coef: Vec<(i64, C)>,
    pic: Vec<C>,
    other: Vec<C>,
    n: usize,
}
struct Page<'a> {
    f: FrameScene,
    m: &'a Model,
    tiles: Vec<(usize, usize, usize, usize, Vec<u8>)>,
}
impl Page<'_> {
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
    fn dot(&mut self, center: P, radius: f64, c: Color) {
        self.add(Shape::Circle { center, radius }, c)
    }
    fn glow(&mut self, p: P, c: Color) {
        for (r, a) in [(25., 0.07), (15., 0.2), (7., 1.)] {
            self.dot(p, r, fade(c, a))
        }
    }
    fn rect(&mut self, rect: [f64; 4], c: Color) {
        self.add(Shape::Rect { rect, radius: 0. }, c)
    }
    fn line(&mut self, a: P, b: P, c: Color, width: f64) {
        self.add(Shape::Line { a, b, width }, c)
    }
    fn path(&mut self, points: Vec<P>, c: Color, width: f64) {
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
    fn text(&mut self, key: &str, x: f64, y: f64, size: f64, limit: f64, c: Color) {
        let a = &self.m.assets[key];
        let scale = (size / 40.).min(limit / a.width);
        self.add(
            Shape::Asset {
                key: key.into(),
                origin: [x - scale * a.width / 2., y - scale * a.height / 2.],
                scale,
            },
            c,
        )
    }
    fn num(&mut self, s: String, x: f64, y: f64, c: Color) {
        let l = s.len() as f64;
        for (i, d) in s.chars().enumerate() {
            self.text(
                &d.to_string(),
                x + (i as f64 - (l - 1.) / 2.) * 17.,
                y,
                27.,
                17.,
                c,
            )
        }
    }
    fn axis(&mut self, x: f64, y: f64, w: f64, r: f64) {
        for k in -1..=1 {
            let h = y + k as f64 * r;
            self.line([x, h], [x + w, h], if k == 0 { L } else { D }, 1.3)
        }
        for j in 0..=4 {
            let a = x + w * j as f64 / 4.;
            self.line([a, y - r], [a, y + r], D, 1.2)
        }
    }
    fn call(&mut self, p: P, b: P, key: &str, u: f64) {
        let a = [b[0] - 100., b[1]];
        let k = [a[0] - 42., a[1]];
        let u = ease(u);
        self.line(p, mix(p, k, (u * 1.5).min(1.)), Y, 1.6);
        self.line(k, mix(k, a, (u * 3. - 2.).max(0.)), Y, 1.5);
        self.glow(p, Y);
        self.text(key, b[0], b[1], 25., 185., fade(Y, u))
    }
    fn tile(&mut self, x: usize, y: usize, w: usize, n: usize, pixels: Vec<u8>) {
        self.tiles.push((x, y, w, n, pixels))
    }
    fn pixels(self, buf: &mut [u8], w: usize) {
        for (x, y, side, n, v) in self.tiles {
            let s = w * side / 1920;
            for j in 0..s {
                let o = ((w * y / 1920 + j) * w + w * x / 1920) * 4;
                for (i, p) in buf[o..o + s * 4].chunks_exact_mut(4).enumerate() {
                    let a = v[j * n / s * n + i * n / s];
                    p.copy_from_slice(&[a, a, a, 255])
                }
            }
        }
    }
    fn mesh(
        &mut self,
        n: usize,
        a: f64,
        tilt: f64,
        mid: P,
        size: f64,
        h: impl Fn(f64, f64) -> f64,
    ) {
        let mut vertices = Vec::with_capacity(n * n);
        let mut faces = Vec::new();
        let mut vertex_colors = Vec::new();
        for j in 0..n {
            for i in 0..n {
                let x = i as f64 / (n - 1) as f64;
                let y = j as f64 / (n - 1) as f64;
                let z = h(x, y);
                let u = (x - 0.5) * a.cos() - (y - 0.5) * a.sin();
                let v = (y - 0.5) * a.cos() + (x - 0.5) * a.sin();
                vertices.push([
                    mid[0] + size * u,
                    mid[1] + size * (tilt.cos() * v - 0.48 * z * tilt.sin()),
                    -size * (tilt.sin() * v + 0.48 * z * tilt.cos()),
                ]);
                vertex_colors.push(heatcolor(z));
                let k = i + j * n;
                if i + 1 < n && j + 1 < n {
                    faces.extend([[k, k + 1, k + n], [k + 1, k + n + 1, k + n]])
                }
            }
        }
        let normals = (0..n * n)
            .map(|k| {
                let diff = |l: usize, r: usize| -> [f64; 3] {
                    std::array::from_fn(|j| vertices[r][j] - vertices[l][j])
                };
                let v = diff(
                    if k < n { k } else { k - n },
                    if k + n >= n * n { k } else { k + n },
                );
                let u = diff(
                    if k % n == 0 { k } else { k - 1 },
                    if k % n == n - 1 { k } else { k + 1 },
                );
                let d: [f64; 3] = std::array::from_fn(|j| {
                    v[(j + 1) % 3] * u[(j + 2) % 3] - v[(j + 2) % 3] * u[(j + 1) % 3]
                });
                let m = d[0].hypot(d[1]).hypot(d[2]);
                d.map(|x| x / m)
            })
            .collect();
        self.add(
            Shape::LitMesh {
                vertices,
                normals,
                faces,
                vertex_colors,
            },
            W,
        )
    }
}
fn heatcolor(z: f64) -> [u8; 3] {
    let (a, b, t) = if z < 0.5 {
        (B, Y, 2. * z)
    } else {
        (Y, R, 2. * z - 1.)
    };
    std::array::from_fn(|j| (a[j] as f64 + (b[j] as f64 - a[j] as f64) * t.clamp(0., 1.)) as u8)
}
fn stress(p: &mut Page, k: &str, n: usize, t: f64) {
    let o = [960., 540.];
    let q = t / 5.;
    match k {
        "A" => {
            let dc = p.m.coef[0].1;
            let mut a = [960. + 680. * dc.re, 540. - 680. * dc.im];
            for (&(f, c), z) in p.m.coef[1..=n]
                .iter()
                .zip(chain(&p.m.coef[..=n], q).into_iter().skip(1))
            {
                let b = [960. + 680. * z.re, 540. - 680. * z.im];
                p.path(
                    points(33, |u| polar(a, 680. * c.magnitude(), TAU * u)),
                    if f > 0 { B } else { V },
                    1.,
                );
                p.line(a, b, Y, 1.);
                a = b
            }
            p.glow(a, G)
        }
        "B" => p.path(
            points(n, |u| {
                [
                    90. + u * 1740.,
                    540. + 250. * (30. * u + t).sin() + 99. * (90. * u - 3. * t).cos(),
                ]
            }),
            B,
            3.,
        ),
        "C" => p.mesh(n, t * 0.5, 1., [960., 670.], 980., |x, y| {
            0.5 + 0.45 * (12. * x + t).sin() * (11. * y - t).cos()
        }),
        "D" => {
            for i in 0..n {
                let r = 470. * (i as f64 / n as f64).sqrt();
                p.dot(
                    polar(o, r, i as f64 * 2.399963 + t * (1. + r / 150.)),
                    1.8,
                    if i % 2 == 0 { B } else { G },
                )
            }
        }
        "E" => {
            for j in 0..7 {
                let y = 140. + j as f64 * 134.;
                let u = ease((q - 0.35) * 3.);
                let v = (q * PI).sin();
                p.text("@a_n", 280. + v * 150., y, 44., 140., Y);
                p.text("@=", 550., y, 40., 80., L);
                p.text("@mat(1,0;0,1)", 760. + v * 50., y, 38., 220., B);
                p.text("@sin(n pi x)", 1120. + v * 90., y - 30. * v, 40., 300., G);
                p.text("@e^(-n t)", 1540., y, 42., 292., fade(V, 1. - u));
                p.text("@e^(-n^2 t)", 1540., y, 42., 292., fade(V, u))
            }
        }
        "F" => {
            let mut v = p.m.pic.clone();
            for (i, c) in v.iter_mut().enumerate() {
                if (frequency(i % n, n) as f64).hypot(frequency(i / n, n) as f64)
                    > q * n as f64 / 2.
                {
                    *c = c.scale(0.)
                }
            }
            fft2(&mut v, n, true).unwrap();
            p.tile(
                460,
                40,
                1000,
                n,
                v.iter().map(|z| (z.re * 255.) as u8).collect(),
            )
        }
        "G" => {
            let cols = (n as f64 * 1.85).sqrt().ceil() as usize;
            let rows = n.div_ceil(cols);
            for i in 0..n {
                let x = 1920. * ((i % cols) as f64 + 0.5) / cols as f64;
                let y = 1080. * ((i / cols) as f64 + 0.5) / rows as f64;
                let a = polar([x - 26., y + 15.], 14., t + i as f64);
                p.dot(a, 4., Y);
                p.path(vec![a, [x - 15., y - 16.], [x, y - 16.]], G, 1.);
                p.text(&format!("P{i}"), x + 17., y - 16., 16., 35., W)
            }
        }
        _ => unreachable!(),
    }
}
include!("film.rs");
include!("extra.rs");
include!("probes.rs");
fn main() {
    let start = Instant::now();
    let args: Vec<_> = std::env::args().collect();
    let k = &args[1];
    let id = args[2].parse::<usize>().unwrap();
    let w = args[3].parse::<u32>().unwrap();
    let fps = args[4].parse::<u32>().unwrap();
    let duration = args[5].parse::<f64>().unwrap();
    let name = &args[6];
    let mut assets = BTreeMap::new();
    let mut words: Vec<_> = "0123456789+-.".chars().map(|a| a.to_string()).collect();
    if k == "G" {
        words.extend((0..id).map(|i| format!("P{i}")))
    }
    if k == "E" {
        words.extend(
            [
                "@a_n",
                "@=",
                "@mat(1,0;0,1)",
                "@sin(n pi x)",
                "@e^(-n t)",
                "@e^(-n^2 t)",
            ]
            .map(String::from),
        )
    }
    if k == "E" && id == 2 {
        for j in 1..=7 {
            for key in [
                "@u_(INDEX)",
                "@b_(INDEX)",
                "@sin(INDEX pi x)",
                "@e^(-lambda_(INDEX) t)",
                "@e^(-INDEX^2 pi^2 t)",
                "@mat(0,-1;1,0)",
                "@mat(-1,0;0,-1)",
            ] {
                words.push(key.replace("INDEX", &j.to_string()))
            }
        }
    }
    if k == "film" || k == "uncut" {
        words.extend(
            std::fs::read_to_string("source/words.txt")
                .unwrap()
                .lines()
                .map(String::from),
        )
    }
    for s in words {
        if assets.contains_key(&s) || s.is_empty() {
            continue;
        }
        let a = if let Some(m) = s.strip_prefix('@') {
            noema_math_layout::layout_math(m, 40.)
        } else {
            noema_math_layout::layout_text(&s, 40.)
        }
        .unwrap_or_else(|e| panic!("{s} {e}"));
        assets.insert(s, a);
    }
    let points: Vec<_> = std::fs::read_to_string("data/outline.txt")
        .unwrap()
        .lines()
        .map(|l| {
            let mut v = l.split_whitespace().map(|x| x.parse::<f64>().unwrap());
            C {
                re: v.next().unwrap() / 500.,
                im: v.next().unwrap() / 500.,
            }
        })
        .collect();
    let coef = harmonics(arclength(&points, 8192).unwrap()).unwrap();
    let n = if k == "F" { id } else { 512 };
    let pic = if k == "F" || k == "film" && id >= 7 {
        image(n, "lake")
    } else {
        vec![]
    };
    let other = if id == 7 || id == 9 {
        image(n, "crescent")
    } else {
        vec![]
    };
    let m = Model {
        assets,
        coef,
        pic,
        other,
        n,
    };
    if k == "probe" {
        probes(&m);
        return;
    }
    let cpu = CpuRenderer::from_assets(&m.assets);
    let h = w * 9 / 16;
    let out = Mutex::new(std::fs::File::create(format!("data/{name}.csv")).unwrap());
    writeln!(
        out.lock().unwrap(),
        "frame,begin_s,math_and_scene_s,draw_s,ready_s"
    )
    .unwrap();
    println!("init {}", start.elapsed().as_secs_f64());
    encode_frames(
        noema_ir::FrameClock::new(duration, fps).unwrap(),
        w,
        h,
        std::path::Path::new(&format!("output/{name}.mp4")),
        None,
        VideoProfile::H264,
        |i, buf| {
            let a = start.elapsed().as_secs_f64();
            let mut p = Page {
                m: &m,
                f: FrameScene {
                    draws: vec![],
                    background: BG,
                    viewport: [1920., 1080.],
                    camera: [0.; 3],
                },
                tiles: vec![],
            };
            let t = i as f64 / fps as f64;
            if k == "film" {
                film(&mut p, id, t)
            } else if k == "E" && id == 2 {
                derivation(&mut p, t / 5.)
            } else if k == "uncut" {
                draw_whale(&mut p, 100. + t, true)
            } else {
                stress(&mut p, k, id, t)
            }
            let b = start.elapsed().as_secs_f64();
            cpu.render_frame(&p.f, w, h, buf)?;
            p.pixels(buf, w as usize);
            let c = start.elapsed().as_secs_f64();
            writeln!(out.lock().unwrap(), "{i},{a},{},{},{c}", b - a, c - b).unwrap();
            Ok(())
        },
    )
    .unwrap()
}
