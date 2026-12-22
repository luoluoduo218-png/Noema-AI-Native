const LENGTH: [f64; 9] = [60., 70., 50., 120., 75., 60., 85., 110., 30.];
fn caption(i: usize, t: f64) -> &'static str {
    let mut ch = 0;
    let mut text = "";
    for l in include_str!("../../../shared/subtitles/cues.txt").lines() {
        if let Some((a, b)) = l.split_once(' ') {
            if ch == i && a.parse::<f64>().unwrap() <= t {
                text = b
            }
        } else {
            ch = l.parse().unwrap()
        }
    }
    text
}
fn square(x: f64, n: usize) -> f64 {
    let (sx, cx) = x.sin_cos();
    let (mut u, mut v) = (sx, cx);
    let (a, b) = (2. * sx * cx, 1. - 2. * sx * sx);
    let mut r = 0.;
    for j in 0..n {
        r += u / (2 * j + 1) as f64;
        (u, v) = (u * b + v * a, v * b - u * a)
    }
    4. / PI * r
}
fn rms(n: usize) -> f64 {
    (1. - 8. / PI.powi(2)
        * (0..n)
            .map(|i| 1. / ((2 * i + 1) as f64).powi(2))
            .sum::<f64>())
    .sqrt()
}
fn count(t: f64, ns: &[usize]) -> usize {
    let i = (t as usize).min(ns.len() - 1);
    if i + 1 == ns.len() {
        return ns[i];
    }
    let u = s((t.fract() - 0.5) * 2.);
    (ns[i] as f64 * (ns[i + 1] as f64 / ns[i] as f64).powf(u)).round() as usize
}
impl Page {
    fn film(&mut self, id: &str, _: usize, t: f64) {
        let i = id.parse::<usize>().unwrap();
        let len = LENGTH[i - 1];
        let title = include_str!("../../../shared/storyboard/plan.txt")
            .lines()
            .nth(i - 1)
            .unwrap()
            .split('|')
            .nth(1)
            .unwrap();
        let form = match i {
            1 => {
                self.rotation(t);
                ""
            }
            2 => {
                self.waves(t);
                if t < 36. {
                    "$h_(k)(x)=sin((2k+1)x)/(2k+1)"
                } else {
                    "$f(x)=4/pi sum_(k=0)^infinity sin((2k+1)x)/(2k+1)"
                }
            }
            3 => {
                self.gibbs(t);
                "$x_1=pi/(2N)"
            }
            4 => {
                self.whale(t);
                if t < 41. {
                    "$z(t)=x(t)+i y(t)"
                } else if t < 56. {
                    "$c_(n)=integral_0^1 z(t)e^(-i 2 pi n t) dif t"
                } else {
                    "$z(t) ≈ sum_(n) c_(n) e^(i 2 pi n t)"
                }
            }
            5 => self.frequency(t),
            6 => self.conv(t),
            7 => self.land(t),
            8 => self.heat(t),
            _ => self.end(t),
        };
        let fades: &[f64] = match i {
            2 => &[36.],
            4 => &[7., 14., 21., 28., 35.],
            5 => &[36.],
            6 => &[48.],
            7 => &[12., 36.],
            8 => &[24.],
            _ => &[],
        };
        for &cut in fades {
            if (cut - t).abs() < 0.36 {
                let a = s((cut - t).abs() / 0.36);
                for d in &mut self.f.draws {
                    d.opacity *= a
                }
                for (_, _, _, _, pixels) in &mut self.images {
                    for p in pixels {
                        for k in 0..3 {
                            p[k] = (a * p[k] as f64 + (1. - a) * BG[k] as f64) as u8
                        }
                    }
                }
            }
        }
        self.rect(0., 0., 1920., 118., BG);
        self.rect(0., 962., 1920., 118., BG);
        self.rect(80., 116., 1760., 2., G);
        self.rect(80., 116., 1760. * t / len, 3., T);
        self.rect(80., 968., 1760., 1., G);
        self.num(116., 60., 30., T, format!("{i:02}"));
        self.fit(501., 59., 40., W, title, 647.);
        self.fit(1375., 59., 33., W, form, 885.);
        self.fit(960., 1019., 36., W, caption(i, t), 1740.);
        if i == 1 && t < 6. {
            let base = self.f.draws.len();
            self.rect(0., 0., 1920., 968., BG);
            let phase = TAU * s(t / 4.) + 1.6 * (t - 3.5).max(0.).powi(2);
            let tip = [960. + 128. * phase.sin(), 443. - 128. * phase.cos()];
            self.glow(tip, Y);
            if t > 3.5 {
                self.arrow([960., 443.], tip, fade(Y, s(t - 3.5)), 3.)
            }
            self.poly(
                pts(240, |u| {
                    let a = TAU * s(t / 4.) * u;
                    [960. + 128. * a.sin(), 443. - 128. * a.cos()]
                }),
                T,
                3.,
            );
            self.txt(960., 643., 63., fade(W, s(t - 0.4)), "Fourier Analysis");
            self.txt(
                960.,
                728.,
                36.,
                fade(B, s(t - 1.)),
                "From Rotating Circles to the Heat Equation",
            );
            self.txt(
                960.,
                825.,
                27.,
                fade(M, s(t - 1.6)),
                "The magic of Fourier   /   How can countless circles draw the world?",
            );
            for d in &mut self.f.draws[base..] {
                d.opacity = 1. - s((t - 4.6) / 1.4)
            }
        }
        if i == 4 && t >= 114. {
            let m = s((t - 114.) / 3.);
            self.rect(1387., 120., 533., 840., fade(BG, m));
            self.rect(0., 121., 1387., 114., fade(BG, m))
        }
        let a = if i == 1 { s(t / 0.65) } else { 1. };
        let a = a.min(if i == 9 { s((len - t) / 0.95) } else { 1. });
        if a < 1. {
            self.rect(0., 0., 1920., 1080., fade([0, 0, 0, 255], 1. - a))
        }
    }
    fn rotation(&mut self, t: f64) {
        let expand = s((t - 18.) / 6.);
        let x = 960. - 545. * expand;
        let y = 548.;
        let r = 279.;
        let a = |t: f64| {
            TAU / 9.
                * (t - 6. - 2. * (t - 42.).max(0.) + 3. * (t - 48.).max(0.) + (t - 54.).max(0.))
                + PI / 2. * s((t - 57.) / 1.6)
        };
        let theta = a(t);
        let (u, v) = (theta.cos(), theta.sin());
        let p = [x + r * u, y - r * v];
        for i in -4..=4 {
            let d = i as f64 * r / 4.;
            self.line([x + d, y - r], [x + d, y + r], fade(G, 0.57), 1.);
            self.line([x - r, y + d], [x + r, y + d], fade(G, 0.57), 1.)
        }
        self.arrow([x - 330., y], [x + 330., y], M, 2.);
        self.arrow([x, y + 322.], [x, y - 322.], M, 2.);
        self.txt(x + 341., y + 29., 25., B, "Re");
        self.txt(x - 30., y - 320., 25., T, "Im");
        self.ring([x, y], r, W, 2.3);
        let phase = theta.rem_euclid(TAU);
        self.poly(
            pts(80, |q| {
                [x + 62. * (phase * q).cos(), y - 62. * (phase * q).sin()]
            }),
            Y,
            3.,
        );
        self.txt(
            x + 89. * (phase / 2.).cos(),
            y - 89. * (phase / 2.).sin(),
            27.,
            Y,
            "$theta",
        );
        self.line([x, p[1]], p, T, 2.);
        self.line([p[0], y], p, B, 2.);
        self.arrow([x, y], p, Y, 5.);
        self.dot([x, p[1]], 8., T);
        self.dot([p[0], y], 8., B);
        self.glow(p, Y);
        self.num(x - 145., 913., 28., B, format!("{u:+.4}"));
        self.num(x + 145., 913., 28., T, format!("{v:+.4}"));
        if t < 20. {
            self.lead(
                p,
                [1500., 349.],
                Y,
                "unit vector",
                s((t - 6.) / 2.) * s((20. - t) / 2.),
            );
            self.lead(
                [p[0], y],
                [410., 713.],
                B,
                "real part",
                s(t - 12.) * s(18. - t),
            )
        }
        if expand > 0. {
            let w = 910. * expand;
            let x0 = 1800. - w;
            let head = ((t - 20.) / 12.).clamp(0., 1.);
            for (j, c) in [B, T].iter().enumerate() {
                let yy = if j == 0 { 372. } else { 751. };
                self.axis(x0, yy, w, 140.);
                let f = |q: f64| {
                    let b = a(t - 12. * (head - q));
                    [
                        x0 + w * q,
                        yy - 122. * if j == 0 { b.cos() } else { b.sin() },
                    ]
                };
                self.poly(pts(850, |q| f(q * head)), *c, 4.);
                self.line(
                    if j == 0 { [p[0], y] } else { [x, p[1]] },
                    f(head),
                    fade(*c, 0.36),
                    1.5,
                );
                self.glow(f(head), *c);
                self.txt(
                    x0 + w / 2.,
                    yy - 167.,
                    28.,
                    fade(*c, expand),
                    if j == 0 {
                        "$x(t)=cos theta(t)"
                    } else {
                        "$y(t)=sin theta(t)"
                    },
                )
            }
        }
        let m = s((t - 35.) / 2.);
        self.txt(x - 143., 166., 37., fade(Y, 1. - m), "$z");
        self.txt(x - 143., 166., 37., fade(Y, m), "$e^(i theta)");
        self.txt(x - 23., 166., 37., B, "$= cos theta");
        self.txt(x + 140., 166., 37., T, "$+ i sin theta");
        if t >= 42. {
            self.txt(
                1320.,
                540.,
                25.,
                Y,
                if t < 48. {
                    "Reverse    /    −1×"
                } else if t < 54. {
                    "Double speed    /    2×"
                } else if t < 57. {
                    "Triple speed    /    3×"
                } else {
                    "Phase shift    /    +π/2"
                },
            )
        }
    }
    fn waves(&mut self, t: f64) {
        if t < 36. {
            let q = t / 36.;
            let mut y = 533.;
            let x = 345. + 1060. * q;
            for (j, c) in [B, T, V, R].into_iter().enumerate() {
                let k = 2. * j as f64 + 1.;
                let yy = 220. + j as f64 * 138.;
                let on = s((t - [0., 6., 12., 15.][j]) / 1.4);
                if on == 0. {
                    continue;
                }
                self.txt(
                    178.,
                    yy - 18.,
                    27.,
                    c,
                    ["$sin x", "$sin(3x)/3", "$sin(5x)/5", "$sin(7x)/7"][j],
                );
                self.txt(175., yy + 25., 19., M, "phase 0");
                self.axis(345., yy, 1060., 62.);
                let f = |u: f64| (TAU * k * u).sin() / k * on;
                self.poly(pts(600, |u| [345. + 1060. * u, yy - 58. * f(u)]), c, 3.);
                self.dot([x, yy - 58. * f(q)], 7., c);
                let y1 = y - 171. * f(q);
                self.arrow([1650., y], [1650., y1], c, 6.);
                self.dot([1650., y1], 5., c);
                y = y1
            }
            self.line([x, 143.], [x, 940.], Y, 2.);
            self.txt(1650., 207., 26., W, "Tip to tail");
            self.line([1520., 533.], [1780., 533.], G, 2.);
            self.glow([1650., y], Y);
            self.num(1650., 827., 32., Y, format!("{:+.3}", (533. - y) / 171.));
            self.txt(175., 825., 30., Y, "Sum");
            self.axis(345., 825., 1060., 110.);
            let sum = |u: f64| {
                (0..4)
                    .map(|j| {
                        let k = (2 * j + 1) as f64;
                        (TAU * u * k).sin() / k * s((t - [0., 6., 12., 15.][j]) / 1.4)
                    })
                    .sum::<f64>()
            };
            self.poly(
                pts(640, |u| [345. + 1060. * u * q, 825. - 102. * sum(u * q)]),
                Y,
                4.,
            );
            self.glow([x, 825. - 102. * sum(q)], Y)
        } else {
            let n = count((t - 36.) / 3.85, &[1, 2, 3, 5, 10, 20, 50, 100, 500]);
            self.txt(240., 198., 24., M, "ODD TERMS");
            self.num(440., 196., 39., Y, n.to_string());
            self.txt(1180., 198., 24., M, "RMS ERROR");
            self.num(1470., 196., 35., T, format!("{:.6}", rms(n)));
            self.axis(142., 473., 1636., 218.);
            let start = Instant::now();
            let mut f = vec![C { re: 0., im: 0. }; 8192];
            for j in 0..n {
                let k = 2 * j + 1;
                f[k].im = -2. * 8192. / PI / k as f64;
                f[8192 - k].im = -f[k].im
            }
            fft(&mut f, true).unwrap();
            self.math = start.elapsed().as_secs_f64();
            self.poly(
                vec![[142., 313.], [960., 313.], [960., 633.], [1778., 633.]],
                M,
                2.,
            );
            self.poly(
                (0..=8192)
                    .map(|j| {
                        [
                            142. + 1636. * j as f64 / 8192.,
                            473. - 160. * f[j % 8192].re,
                        ]
                    })
                    .collect(),
                T,
                3.,
            );
            let q = (t - 36.) / 34.;
            let a = TAU * q;
            self.glow([142. + 1636. * q, 473. - 160. * square(a, n)], Y);
            for (j, x) in [0., PI / 2., PI].into_iter().enumerate() {
                let xx = 137. + j as f64 * 574.;
                self.txt(
                    xx + 234.,
                    745.,
                    24.,
                    M,
                    ["Rising edge", "Plateau", "Falling edge"][j],
                );
                self.axis(xx, 855., 465., 80.);
                let span = if j == 1 {
                    0.24
                } else {
                    (6. / n as f64).min(0.34)
                };
                self.poly(
                    pts(420, |u| {
                        [xx + 465. * u, 855. - 60. * square(x + (u - 0.5) * span, n)]
                    }),
                    [B, T, V][j],
                    2.5,
                )
            }
        }
    }
    fn gibbs(&mut self, t: f64) {
        let n = count(t / 7., &[5, 10, 20, 50, 100, 500, 1000]);
        let peak = PI / (2. * n as f64);
        let val = square(peak, n);
        let span = (1. - s(t / 8.)) * PI
            + s(t / 8.) * PI / (2. * (n as f64)) * (3.8 + 0.65 * (0.65 * t).cos());
        let x = 1175.;
        let y = 593.;
        let px = |a: f64| x + 632. * a / span;
        let py = |b: f64| y - 254. * b;
        self.axis(95., 372., 460., 158.);
        self.poly(
            vec![[95., 476.], [325., 476.], [325., 268.], [555., 268.]],
            M,
            2.,
        );
        self.poly(
            pts(2600, |u| {
                [95. + 460. * u, 372. - 104. * square((u - 0.5) * TAU, n)]
            }),
            B,
            2.,
        );
        let r = (230. * span / PI).max(1.);
        self.rect(325. - r, 228., r * 2., 288., fade(Y, 0.13));
        self.poly(
            vec![
                [325. - r, 228.],
                [325. + r, 228.],
                [325. + r, 516.],
                [325. - r, 516.],
                [325. - r, 228.],
            ],
            Y,
            1.6,
        );
        self.txt(325., 168., 25., M, "ONE PERIOD");
        self.txt(325., 607., 24., M, "ODD TERMS");
        self.num(325., 663., 46., Y, n.to_string());
        self.txt(325., 748., 23., M, "OVERSHOOT  /  JUMP");
        self.num(325., 803., 36., R, format!("{:.4}%", 50. * (val - 1.)));
        self.txt(325., 893., 30., W, "Limit   8.949%");
        self.axis(656., y, 1160., 325.);
        self.poly(
            vec![[656., py(-1.)], [x, py(-1.)], [x, py(1.)], [1810., py(1.)]],
            M,
            2.,
        );
        let f = |u: f64| [px(u), py(square(u, n))];
        let start = Instant::now();
        let v = pts(1450, |u| f((u * 1.8 - 0.8) * span));
        self.math = start.elapsed().as_secs_f64();
        let mut fill = pts(220, |u| {
            let p = f(u * peak * 2.);
            [p[0], p[1].min(py(1.))]
        });
        fill.push([x, py(1.)]);
        self.fill(fill, fade(R, 0.66));
        self.poly(v, T, 3.6);
        self.glow(f(peak), Y);
        self.lead(
            f(peak),
            [1580., 187.],
            Y,
            "first peak",
            s(t / 3.) * s(50. - t),
        );
        self.num(1190., 190., 30., Y, format!("{val:.6}"));
        self.line([x, 488.], [px(peak), 488.], Y, 2.5);
        for xx in [x, px(peak)] {
            self.line([xx, 479.], [xx, 497.], Y, 2.)
        }
        self.txt(1380., 526., 24., M, "Δx");
        self.num(1540., 525., 25., Y, format!("{peak:.6}"));
        self.txt(1460., 717., 25., M, "Right endpoint");
        self.num(1460., 770., 31., W, format!("{span:.6}"));
        self.txt(
            1460.,
            885.,
            28.,
            R,
            "$(S_(N)(x_1)-1)/2$".trim_end_matches('$'),
        )
    }
    fn whale(&mut self, t: f64) {
        if t < 35. {
            let k = (t / 7.) as usize;
            self.chain(k, [1, 3, 10, 25, 100][k], (t / 7.).fract(), 1., 1., true);
            self.txt(
                724.,
                170.,
                30.,
                W,
                ["Circle", "Ellipse", "Heart", "Star", "Butterfly"][k],
            )
        } else {
            let pass = ((t - 35.) / 6.6) as usize;
            let n = [1, 3, 5, 10, 25, 50, 100, 250, 500, 1000][pass.min(9)];
            let q = if pass < 9 {
                ((t - 35.) / 6.6).fract()
            } else {
                ((t - 94.4) / 20.).min(1.)
            };
            let zoom = 1. + 230. * s((t - 99.) / 6.) * s((112. - t) / 5.);
            self.chain(5, n, q, zoom, s((118. - t) / 4.), true);
            self.rect(307., 140., 860., 68., fade(BG, 0.91));
            self.txt(
                738.,
                175.,
                27.,
                W,
                if t < 47. {
                    "Equal arc length    /    16,384 samples"
                } else if t < 56. {
                    "Radius = magnitude      /      phase = argument"
                } else if t < 99. {
                    "Signed frequency    /    largest radius first"
                } else if t < 112. {
                    "At the moving tip"
                } else {
                    "A whale in one line"
                },
            )
        }
    }
}
include!("second.rs");
