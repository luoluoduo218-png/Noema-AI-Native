struct Outline {
    path: Vec<C>,
    dc: C,
    terms: Vec<(i32, C)>,
}
const N: usize = 16384;
fn freq(i: usize, n: usize) -> i32 {
    if i >= n / 2 {
        i as i32 - n as i32
    } else {
        i as i32
    }
}
static PATHS: LazyLock<Vec<Outline>> = LazyLock::new(|| {
    include_str!("../../../shared/assets/paths.txt")
        .lines()
        .map(|d| {
            let path = path(d, N).unwrap();
            let mut a = path.clone();
            fft(&mut a, false).unwrap();
            let mut terms: Vec<_> = a
                .iter()
                .enumerate()
                .skip(1)
                .map(|(i, c)| (freq(i, N), c.scale(1. / N as f64)))
                .collect();
            terms.sort_by(|a, b| b.1.magnitude().total_cmp(&a.1.magnitude()));
            Outline {
                path,
                dc: a[0].scale(1. / N as f64),
                terms,
            }
        })
        .collect()
});
struct Photo {
    n: usize,
    raw: Vec<f64>,
    f: Vec<C>,
    b: Vec<C>,
    log: Vec<Color>,
    phase: Vec<Color>,
}
fn gray(a: f64) -> Color {
    let v = (a.clamp(0., 1.) * 255.).round() as u8;
    [v, v, v, 255]
}
fn photo(n: usize) -> Photo {
    let read = |s: &str| {
        std::fs::read(format!("shared/assets/{s}{n}.raw"))
            .unwrap()
            .into_iter()
            .map(|a| a as f64 / 255.)
            .collect::<Vec<_>>()
    };
    let raw = read("moon");
    let transform = |v: &[f64]| {
        let mut f: Vec<_> = v.iter().map(|&re| C { re, im: 0. }).collect();
        fft2(&mut f, n, false).unwrap();
        f
    };
    let f = transform(&raw);
    let b = transform(&read("spiral"));
    let mut log = vec![];
    let mut phase = vec![];
    for i in 0..n * n {
        let z = f[((i / n + n / 2) % n) * n + (i % n + n / 2) % n];
        let l = z.magnitude().ln_1p() / f[0].magnitude().ln_1p();
        log.push(gray(l * 1.45));
        phase.push(gray(0.5 + z.phase() / TAU))
    }
    Photo {
        n,
        raw,
        f,
        b,
        log,
        phase,
    }
}
static PHOTO: LazyLock<Photo> = LazyLock::new(|| {
    photo(
        std::env::args()
            .nth(2)
            .unwrap()
            .parse::<usize>()
            .unwrap()
            .max(1)
            .next_power_of_two()
            .max(256),
    )
});
static MOON: LazyLock<Photo> = LazyLock::new(|| photo(512));
fn temp(v: f64) -> Color {
    let a = (v * 2.).clamp(0., 2.);
    let (l, h, u) = if a < 1. { (B, Y, a) } else { (Y, R, a - 1.) };
    let mut c = l;
    for k in 0..3 {
        c[k] = (l[k] as f64 * (1. - u) + h[k] as f64 * u) as u8
    }
    c
}
fn mode(x: f64, t: f64, c: f64) -> f64 {
    (1..=18)
        .map(|k| {
            let u = PI * k as f64;
            0.417 * (u * c).sin() * (u * x).sin() * (-u * u * (0.0035 + 0.14 * t)).exp()
        })
        .sum()
}
fn field(n: usize, t: f64) -> Vec<f64> {
    let mut a = vec![0.; n * n];
    for (x, y, w) in [(0.28, 0.34, 1.), (0.72, 0.35, 0.81), (0.56, 0.70, 0.94)] {
        let axis = |c| {
            (0..n)
                .map(|i| {
                    if i == 0 || i == n - 1 {
                        0.
                    } else {
                        mode(i as f64 / (n - 1) as f64, t, c)
                    }
                })
                .collect::<Vec<_>>()
        };
        let u = axis(x);
        let v = axis(y);
        for j in 0..n {
            for i in 0..n {
                a[j * n + i] += w * u[i] * v[j]
            }
        }
    }
    a
}
impl Page {
    fn chain(&mut self, k: usize, n: usize, q: f64, zoom: f64, alpha: f64, ui: bool) {
        let start = Instant::now();
        let model = &PATHS[k];
        let mut z = model.dc;
        let mut links = vec![];
        let mut trace = vec![C { re: 0., im: 0. }; N];
        trace[0] = z.scale(N as f64);
        for &(f, c) in &model.terms[..n] {
            let next = z + c * C::cis(f as f64 * TAU * q);
            links.push((z, next, c.magnitude()));
            z = next;
            trace[f.rem_euclid(N as i32) as usize] = c.scale(N as f64)
        }
        fft(&mut trace, true).unwrap();
        let err = model.terms[n..]
            .iter()
            .map(|a| a.1.magnitude().powi(2))
            .sum::<f64>()
            .sqrt();
        self.math = start.elapsed().as_secs_f64();
        let scale = if k == 5 { 590. } else { 318. };
        let pos = |p: C| {
            [
                if ui { 732. } else { 960. } + scale * (zoom * p.re - (zoom - 1.) * z.re),
                540. - scale * (zoom * p.im - (zoom - 1.) * z.im),
            ]
        };
        let visible = |[x, y]: P| x > -50. && x < 1980. && y > -50. && y < 1140.;
        if ui && alpha > 0. {
            self.poly(
                model.path.iter().step_by(3).copied().map(pos).collect(),
                fade(M, 0.31 * alpha),
                2.,
            )
        }
        for (i, &(u, v, r)) in links.iter().enumerate() {
            let p = pos(u);
            let radius = r * scale * zoom;
            let color = [B, T, V, Y][i % 4];
            if !ui || radius > 0.45 {
                if !ui || visible(p) || radius > 50. {
                    self.ring(
                        p,
                        radius,
                        fade(color, alpha * 0.48),
                        if i < 6 { 2. } else { 1. },
                    );
                    self.arrow(
                        p,
                        pos(v),
                        fade(color, alpha * 0.92),
                        if i < 8 { 3. } else { 1.4 },
                    )
                }
            }
        }
        if ui && k == 5 && n > 1 && zoom == 1. && q < 0.995 {
            let mut tail: Vec<_> = trace
                .iter()
                .skip((N as f64 * q) as usize)
                .step_by(4)
                .copied()
                .map(pos)
                .collect();
            tail.push(pos(trace[0]));
            self.poly(tail, fade(T, 0.28), 2.);
        }
        let mut v: Vec<_> = trace
            .iter()
            .take((N as f64 * q) as usize + 1)
            .step_by(if zoom > 2. { 1 } else { 3 })
            .copied()
            .map(pos)
            .collect();
        v.push(pos(z));
        self.poly(v, T, 4.);
        if alpha > 0. {
            let j = self.f.draws.len();
            self.glow(pos(z), Y);
            for d in &mut self.f.draws[j..] {
                d.opacity = alpha
            }
        }
        if ui {
            self.rect(1390., 115., 530., 850., BG);
            self.line([1390., 180.], [1390., 882.], G, 2.);
            self.txt(1630., 205., 24., M, "ROTATING CIRCLES");
            self.num(1630., 278., 66., Y, n.to_string());
            self.txt(1630., 366., 24., M, "RMS DISTANCE");
            self.num(1630., 416., 34., T, format!("{err:.7}"));
            self.txt(1630., 514., 24., M, "MODE     RADIUS     PHASE");
            for (i, (f, c)) in model.terms.iter().take(n.min(4)).enumerate() {
                let y = 572. + i as f64 * 51.;
                let color = [B, T, V, Y][i];
                self.num(1480., y, 24., color, format!("{f:+}"));
                self.num(1620., y, 24., color, format!("{:.4}", c.magnitude()));
                self.num(1778., y, 24., color, format!("{:+.2}", c.phase()))
            }
            self.txt(1630., 822., 32., W, "$omega_(n) = 2 pi n");
            if zoom > 1. {
                self.rect(605., 833., 250., 69., fade(BG, 0.9));
                self.num(730., 868., 31., Y, format!("{zoom:.1}x"))
            }
        }
    }
    fn image(&mut self, n: usize, kind: usize, q: f64, ui: bool) {
        let start = Instant::now();
        let ph = if ui { &*MOON } else { &*PHOTO };
        assert_eq!(ph.n, n);
        let mut f = ph.f.clone();
        let r = match kind {
            0 => 1. + q.powi(3) * n as f64 * 0.71,
            1 => 80. - 77. * q,
            2 => 2. + q * 55.,
            _ => 35. + 32. * (q * TAU).cos(),
        };
        let u = (3. + q * 17.).round() as i32;
        let v = 5;
        let mut error = 0.;
        for (i, z) in f.iter_mut().enumerate() {
            let x = freq(i % n, n);
            let y = freq(i / n, n);
            let d = (x as f64).hypot(y as f64);
            let a = *z;
            *z = match kind {
                4 => {
                    let b = ph.b[i];
                    let (l, h) = if q < 0.5 { (a, b) } else { (b, a) };
                    let blend = s((q * 2.).fract() * 1.5);
                    let ph = l.phase() + (h.phase() - l.phase()) * blend;
                    C::cis(
                        if x.abs() % ((n / 2) as i32) == 0 && y.abs() % ((n / 2) as i32) == 0 {
                            h.phase()
                        } else {
                            ph
                        },
                    )
                    .scale(l.magnitude())
                }
                5 => {
                    if (x == u && y == v) || (x == -u && y == -v) {
                        a
                    } else {
                        a.scale(0.)
                    }
                }
                _ => {
                    if (d <= r) != (kind == 2) {
                        a
                    } else {
                        a.scale(0.)
                    }
                }
            };
            error += (a + z.scale(-1.)).magnitude().powi(2)
        }
        fft2(&mut f, n, true).unwrap();
        self.math = start.elapsed().as_secs_f64();
        let amp = ph.f[v as usize * n + u as usize].magnitude() * 2. / (n * n) as f64;
        let out = f
            .iter()
            .map(|z| {
                gray(match kind {
                    2 => 0.5 + 2. * z.re,
                    5 => 0.5 + 0.48 * z.re / amp.max(1e-14),
                    _ => z.re,
                })
            })
            .collect();
        if ui {
            let mut log = ph.log.clone();
            for (i, c) in log.iter_mut().enumerate() {
                let x = (i % n) as f64 - n as f64 / 2.;
                let y = (i / n) as f64 - n as f64 / 2.;
                let d = x.hypot(y);
                if kind < 4 && (d - r).abs() < 1.7
                    || kind == 5
                        && ((x - u as f64).hypot(y - v as f64) < 3.
                            || (x + u as f64).hypot(y + v as f64) < 3.)
                {
                    *c = Y
                } else if kind < 4 && (d <= r) == (kind == 2) {
                    c[0] /= 3;
                    c[1] /= 2
                }
            }
            for (i, (label, data)) in [
                ("Original", ph.raw.iter().map(|&a| gray(a)).collect()),
                ("Log magnitude", log),
                ("Phase", ph.phase.clone()),
                ("Inverse FFT", out),
            ]
            .into_iter()
            .enumerate()
            {
                let x = 64 + 456 * i;
                self.images.push((x, 305, 424, n, data));
                self.txt(x as f64 + 212., 258., 28., [W, Y, V, T][i], label)
            }
            self.txt(
                960.,
                177.,
                34.,
                W,
                [
                    "Growing disk",
                    "Low pass",
                    "High pass   /   gray zero, gain 2",
                    "Changing bandwidth",
                    "Magnitude and phase exchange",
                    "One conjugate pair   /   auto contrast",
                ][kind],
            );
            if kind == 4 {
                self.images.push((
                    240,
                    758,
                    146,
                    n,
                    std::fs::read("shared/assets/spiral512.raw")
                        .unwrap()
                        .iter()
                        .map(|&v| [v, v, v, 255])
                        .collect(),
                ));
                self.txt(
                    735.,
                    826.,
                    26.,
                    Y,
                    if q < 0.5 {
                        "Moon magnitude  /  spiral phase"
                    } else {
                        "Spiral magnitude  /  moon phase"
                    },
                )
            } else {
                self.txt(
                    510.,
                    815.,
                    26.,
                    M,
                    if kind == 5 { "BINS" } else { "RADIUS  /  BINS" },
                );
                self.num(
                    788.,
                    815.,
                    34.,
                    Y,
                    if kind == 5 {
                        format!("+/-({u},5)")
                    } else {
                        format!("{r:.2}")
                    },
                )
            }
            self.txt(1260., 815., 26., M, "RMS ERROR");
            self.num(
                1550.,
                815.,
                34.,
                T,
                format!("{:.6}", error.sqrt() / (n * n) as f64),
            )
        } else {
            self.images.push((510, 90, 900, n, out))
        }
    }
    fn surface(
        &mut self,
        n: usize,
        t: f64,
        angle: f64,
        tilt: f64,
        lift: f64,
        moon: bool,
        ui: bool,
    ) {
        let start = Instant::now();
        let a = if moon {
            (0..n * n)
                .map(|i| MOON.raw[(i / n * 512 / n) * 512 + i % n * 512 / n])
                .collect()
        } else {
            field(n, t)
        };
        self.math = start.elapsed().as_secs_f64();
        let (sa, ca) = angle.sin_cos();
        let (st, ct) = tilt.sin_cos();
        let h = if moon { 185. } else { 335. } * lift;
        let l = if ui {
            if moon {
                570.
            } else {
                613.
            }
        } else {
            763.
        };
        let x0 = if ui { 675. } else { 960. };
        let y0 = 550. + 22. * st;
        let project = |x: f64, y: f64, z: f64| {
            let u = (x - 0.5) * l;
            let v = (y - 0.5) * l;
            let b = u * sa + v * ca;
            [x0 + u * ca - v * sa, y0 + ct * b - st * z, -st * b - ct * z]
        };
        let d = (n - 1) as f64;
        let mut faces = Vec::with_capacity(2 * n * n);
        let mut normals = Vec::with_capacity(n * n);
        let mut vertices = Vec::with_capacity(n * n);
        let mut colors = vec![];
        for j in 0..n {
            for i in 0..n {
                let k = j * n + i;
                let z = a[k];
                vertices.push(project(i as f64 / d, j as f64 / d, z * h));
                let color = if moon { gray(z) } else { temp(z) };
                colors.push([color[0], color[1], color[2]]);
                let dx = (a[j * n + (i + 1).min(n - 1)] - a[j * n + i.saturating_sub(1)]) * h * d
                    / (2. * l);
                let dy = (a[(j + 1).min(n - 1) * n + i] - a[j.saturating_sub(1) * n + i]) * h * d
                    / (2. * l);
                let b = dx * sa + dy * ca;
                let norm = (1. + dx * dx + dy * dy).sqrt();
                normals.push([
                    (dy * sa - dx * ca) / norm,
                    (-ct * b - st) / norm,
                    (st * b - ct) / norm,
                ]);
                if i + 1 < n && j + 1 < n {
                    faces.extend([[k, k + 1, k + n], [k + 1, k + n + 1, k + n]])
                }
            }
        }
        if ui && !moon {
            let floor = -142. * st;
            let mut base = vec![];
            for j in 0..n {
                for i in 0..n {
                    base.push(project(i as f64 / d, j as f64 / d, floor - 1.))
                }
            }
            self.add(
                Shape::LitMesh {
                    vertices: base,
                    faces: faces.clone(),
                    normals: vec![[0., -st, -ct]; n * n],
                    vertex_colors: colors.clone(),
                },
                W,
            );
            for j in 0..n - 1 {
                for i in 0..n - 1 {
                    let k = j * n + i;
                    let z = [a[k], a[k + 1], a[k + n + 1], a[k + n]];
                    let corners = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
                    for level in [0.035, 0.08, 0.16, 0.28, 0.45, 0.7] {
                        let mut p = vec![];
                        for r in 0..4 {
                            let b = (r + 1) % 4;
                            if (z[r] < level) != (z[b] < level) {
                                let at = |ax: usize| {
                                    (corners[r][ax]
                                        + (corners[b][ax] - corners[r][ax]) * (level - z[r])
                                            / (z[b] - z[r])
                                        + if ax == 0 { i as f64 } else { j as f64 })
                                        / d
                                };
                                p.push(project(at(0), at(1), h * level))
                            }
                        }
                        if p.len() == 2 {
                            self.add(
                                Shape::SurfaceCurve {
                                    points: p,
                                    width: 1.4,
                                    depth_bias: 1.8,
                                },
                                fade(W, 0.78),
                            )
                        }
                    }
                }
            }
        }
        self.add(
            Shape::LitMesh {
                vertices,
                faces,
                normals,
                vertex_colors: colors,
            },
            W,
        );
        if ui {
            for (x, y, z, label) in [
                (1.08, 0., 0., "x"),
                (0., 1.08, 0., "y"),
                (0., 0., h * 0.68, "z"),
            ] {
                if z != 0. && tilt < 0.28 {
                    continue;
                }
                let p = project(x, y, z);
                self.add(
                    Shape::SurfaceCurve {
                        points: vec![project(0., 0., 0.), p],
                        width: 2.,
                        depth_bias: 2.,
                    },
                    W,
                );
                self.txt(p[0], p[1] - 14., 23., W, label)
            }
            if moon {
                self.txt(1570., 310., 36., T, "$z=f(x,y)");
                self.txt(1570., 430., 26., M, "LUMINANCE");
                for j in 0..128 {
                    self.rect(1380. + j as f64 * 3., 485., 3., 32., gray(j as f64 / 127.))
                }
                self.txt(1380., 555., 22., M, "0");
                self.txt(1764., 555., 22., W, "1");
                self.txt(1570., 720., 28., W, "512 × 512 pixels")
            } else {
                for (j, (title, value)) in [
                    ("TIME", t),
                    ("GRID MAXIMUM", a.iter().copied().fold(0., f64::max)),
                    ("CENTER SAMPLE", a[n / 2 * n + n / 2]),
                    ("QUARTER SAMPLE", a[n / 4 * n + n / 4]),
                ]
                .iter()
                .enumerate()
                {
                    let y = 235. + j as f64 * 133.;
                    self.txt(1580., y, 23., M, title);
                    self.num(1580., y + 50., 35., [W, R, Y, T][j], format!("{value:.5}"))
                }
                for j in 0..128 {
                    self.rect(1390. + j as f64 * 3., 765., 3., 19., temp(j as f64 / 128.))
                }
                self.txt(1580., 835., 26., W, "Zero boundary   /   α = 0.14")
            }
        }
    }
}
