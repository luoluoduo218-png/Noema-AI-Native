fn signal(u: f64) -> f64 {
    (TAU * 2. * u).sin() + 0.6 * (TAU * 5. * u).sin() + 0.3 * (TAU * 9. * u).cos()
}
fn wind(x: f64, u: f64) -> C {
    C::cis(-TAU * x * u).scale(signal(u))
}
fn avg(x: f64) -> C {
    (0..1536)
        .fold(C { re: 0., im: 0. }, |a, i| {
            a + wind(x, (i as f64 + 0.5) / 1536.)
        })
        .scale(1. / 1536.)
}
static SPEC: LazyLock<Vec<P>> = LazyLock::new(|| {
    pts(660, |q| {
        [964. + 812. * q, 842. - 462. * avg(q * 11.).magnitude()]
    })
});
fn tri(u: f64) -> f64 {
    (1. - (u - 0.68).abs() / 1.08).max(0.)
}
fn conv_value(t: f64) -> f64 {
    let cdf = |x: f64| {
        let x = x - 0.68;
        if x < 0. {
            (x + 1.08).max(0.).powi(2) / 2.16
        } else {
            1.08 - (1.08 - x).max(0.).powi(2) / 2.16
        }
    };
    cdf(t + 1.25) - cdf(t - 1.25)
}
fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 {
        1.
    } else {
        (PI * x).sin() / (PI * x)
    }
}
impl Page {
    fn frequency(&mut self, t: f64) -> &'static str {
        if t < 36. {
            let split = s((t - 6.) / 10.);
            let ang = 1.55 * s((t - 6.) / 23.);
            let lift = 0.245 * s((t - 6.) / 8.) * (1. - s((t - 23.) / 8.));
            let project = |u: f64, v: f64, z: f64| {
                let x = (u - 0.5) * 1280.;
                let y = (v - 4.5 * split) * 131.;
                let a = x * ang.cos() + y * ang.sin();
                let b = y * ang.cos() - x * ang.sin();
                [
                    960. + a,
                    540. - lift * b - 154. * z,
                    -b * lift.cos() + z * 154. * lift.sin(),
                ]
            };
            let mut curve = |points: Vec<[f64; 3]>, c: Color, width: f64| {
                self.add(
                    Shape::SurfaceCurve {
                        points,
                        width,
                        depth_bias: 0.2,
                    },
                    c,
                )
            };
            for i in 0..=10 {
                let u = i as f64 / 10.;
                curve(vec![project(u, 0., 0.), project(u, 9. * split, 0.)], G, 1.6)
            }
            for f in [0., 2., 5., 9.] {
                curve(
                    vec![project(0., f * split, 0.), project(1., f * split, 0.)],
                    G,
                    1.6,
                )
            }
            curve(vec![project(0., 0., -1.6), project(0., 0., 1.7)], M, 2.);
            let u = (t / 5.).fract();
            let extract = s((t - 28.) / 7.);
            if t < 18. {
                curve(
                    (0..=960)
                        .map(|i| {
                            let v = i as f64 / 960.;
                            project(v, 0., signal(v))
                        })
                        .collect(),
                    fade(W, 1. - s((t - 8.) / 10.)),
                    4.,
                )
            }
            for (j, (f, a, c)) in [(2., 1., B), (5., 0.6, T), (9., 0.3, Y)]
                .into_iter()
                .enumerate()
            {
                let z = |v: f64| {
                    let th = TAU * f * v;
                    let val = if j == 2 { th.cos() } else { th.sin() };
                    (1. - split) * signal(v) + split * a * val
                };
                if split > 0. {
                    curve(
                        (0..=720)
                            .map(|i| {
                                let v = i as f64 / 720.;
                                project(v, f * split, z(v))
                            })
                            .collect(),
                        fade(c, split * (1. - 0.85 * extract)),
                        4.,
                    )
                }
                if extract > 0. {
                    curve(
                        vec![project(0.5, f, 0.), project(0.5, f, a * extract)],
                        c,
                        10.,
                    )
                }
            }
            let p = project(u, 0., signal(u));
            if t < 9. {
                self.glow([p[0], p[1]], Y)
            }
            for (j, (label, c)) in [
                ("2 Hz   /   1.0", B),
                ("5 Hz   /   0.6", T),
                ("9 Hz   /   0.3", Y),
            ]
            .into_iter()
            .enumerate()
            {
                self.txt(475. + j as f64 * 485., 903., 30., fade(c, split), label)
            }
            self.txt(
                960.,
                164.,
                28.,
                M,
                if t < 6. {
                    "Time   /   0 to 1 second"
                } else if t < 28. {
                    "Time    ×    Frequency    ×    Value"
                } else {
                    "Amplitude from the complex coefficient"
                },
            );
            "$f(t)=sin(4 pi t)+0.6 sin(10 pi t)+0.3 cos(18 pi t)"
        } else {
            let knots = [
                (36., 0.),
                (48., 2.),
                (50., 2.),
                (55., 5.),
                (57., 5.),
                (62., 9.),
                (65., 9.),
                (75., 11.),
            ];
            let w = knots.windows(2).find(|w| w[1].0 >= t).unwrap();
            let x = w[0].1 + (w[1].1 - w[0].1) * s((t - w[0].0) / (w[1].0 - w[0].0));
            let u = (t / 5.).fract();
            let p = |z: C| [449. + 175. * z.re, 551. - 175. * z.im];
            self.axis(116., 551., 666., 302.);
            self.line([449., 250.], [449., 852.], M, 1.6);
            self.ring([449., 551.], 175., G, 2.);
            let start = Instant::now();
            let center = avg(x);
            let path = pts(1700, |v| p(wind(x, v)));
            self.math = start.elapsed().as_secs_f64();
            self.poly(path, B, 2.5);
            self.arrow([449., 551.], p(C::cis(-TAU * x * u)), V, 4.);
            self.glow(p(wind(x, u)), Y);
            self.dot(p(center), 9., R);
            self.lead(
                p(center),
                [635., 201.],
                R,
                "time average",
                s(t - 36.) * s(75. - t),
            );
            self.txt(435., 915., 25., M, "Complex plane");
            self.axis(964., 334., 812., 139.);
            self.poly(
                pts(800, |v| [964. + 812. * v, 334. - 76. * signal(v)]),
                T,
                3.,
            );
            self.glow([964. + 812. * u, 334. - 76. * signal(u)], Y);
            self.txt(1050., 180., 25., M, "Signal");
            self.txt(1520., 180., 26., V, "$e^(-i 2 pi xi t)");
            self.axis(964., 842., 812., 0.);
            self.line([964., 842.], [964., 576.], M, 1.8);
            self.poly(SPEC.clone(), B, 3.);
            let a = 964. + 812. * x / 11.;
            let b = 842. - 462. * center.magnitude();
            self.line([a, 842.], [a, b], Y, 3.);
            self.glow([a, b], Y);
            for f in [2., 5., 9.] {
                self.num(964. + 812. * f / 11., 878., 25., M, format!("{f}"))
            }
            self.txt(1760., 880., 24., M, "Hz");
            self.txt(1025., 529., 28., Y, "$xi =");
            self.num(1140., 529., 28., Y, format!("{x:.2}"));
            self.txt(1310., 529., 27., R, "$F_1 =");
            self.num(
                1560.,
                529.,
                27.,
                R,
                format!("{:+.4}{:+.4}i", center.re, center.im),
            );
            self.txt(
                1375.,
                924.,
                23.,
                W,
                "$T=1 quad A(xi)=2 abs(F_1(xi)) quad xi > 0",
            );
            if t < 42. {
                "$F(xi)=integral_(-infinity)^infinity f(t)e^(-i 2 pi xi t) dif t"
            } else {
                "$F_1(xi)=integral_0^1 f(t)e^(-i 2 pi xi t) dif t"
            }
        }
    }
    fn conv(&mut self, t: f64) -> &'static str {
        if t < 48. {
            let a = 1. - 2. * s((t - 6.) / 6.);
            let shift = if t < 18. {
                -2.55 * s((t - 12.) / 6.)
            } else {
                -2.55 + 6.15 * s((t - 18.) / 30.)
            };
            let x = |u: f64| 915. + 140. * u;
            for (y, k, c) in [
                (332., "$f(tau)", B),
                (596., "$f(tau) g(t-tau)", Y),
                (883., "$(f * g)(t)", T),
            ] {
                self.axis(270., y, 1290., 0.);
                self.line([915., y + 13.], [915., y - 169.], G, 2.);
                self.fit(137., y - 57., 29., c, k, 232.)
            }
            self.poly(
                vec![
                    [270., 332.],
                    [x(-1.25), 332.],
                    [x(-1.25), 190.],
                    [x(1.25), 190.],
                    [x(1.25), 332.],
                    [1560., 332.],
                ],
                B,
                3.,
            );
            self.poly(
                pts(380, |q| {
                    let u = q * 9. - 4.5;
                    [x(u), 332. - 142. * tri(u)]
                }),
                fade(V, 0.5),
                2.5,
            );
            self.poly(
                [-0.40, 0.68, 1.76]
                    .into_iter()
                    .map(|u| [x(shift + a * u), 332. - 142. * tri(u)])
                    .collect(),
                V,
                4.,
            );
            self.txt(
                1720.,
                250.,
                31.,
                V,
                if t < 6. {
                    "$g(tau)"
                } else if t < 12. {
                    "$g(-tau)"
                } else {
                    "$g(t-tau)"
                },
            );
            let v = conv_value(shift);
            let on = s(t - 17.);
            let mut poly = vec![[x(-1.25), 596.]];
            poly.extend(pts(700, |q| {
                let u = 2.5 * q - 1.25;
                [x(u), 596. - 142. * tri(shift - u)]
            }));
            poly.push([x(1.25), 596.]);
            self.fill(poly.clone(), fade(Y, 0.3 * on));
            self.poly(poly, fade(Y, on), 3.);
            if t < 18. {
                let u = (t / 6.).fract() * 2.16 - 0.4;
                self.glow([x(shift + a * u), 332. - 142. * tri(u)], V);
                self.glow([x(u), 332. - 142. * tri(u)], Y)
            }
            self.txt(1720., 478., 24., M, "AREA");
            self.num(1720., 537., 33., fade(Y, on), format!("{v:.4}"));
            self.txt(1720., 751., 24., M, "SHIFT");
            self.num(1720., 808., 33., W, format!("{shift:+.3}"));
            if t >= 18. {
                self.poly(
                    pts(800, |q| {
                        let u = -2.55 + q * (shift + 2.55);
                        [x(u), 883. - 128. * conv_value(u)]
                    }),
                    T,
                    4.,
                );
                self.glow([x(shift), 883. - 128. * v], Y);
                self.lead(
                    [x(shift), 883. - 128. * v],
                    [1327., 655.],
                    T,
                    "accumulated area",
                    s(t - 20.) * s(48. - t),
                )
            }
            "$(f * g)(t)=integral_(-infinity)^infinity f(tau)g(t-tau) dif tau"
        } else {
            let q = (t - 48.) / 12.;
            for j in 0..3 {
                let yy = 351. + j as f64 * 275.;
                let f = |u: f64| {
                    let a = 2.5 * sinc(u * 2.5);
                    let b = 1.08 * sinc(u * 1.08).powi(2);
                    [
                        405. + 1320. * u,
                        yy - 176. * [a.abs() / 2.5, b / 1.08, (a * b).abs() / 2.7][j],
                    ]
                };
                let c = [B, V, T][j];
                self.axis(405., yy, 1320., 0.);
                self.txt(
                    202.,
                    yy - 88.,
                    32.,
                    c,
                    ["$abs(F(xi))", "$abs(G(xi))", "$abs(F(xi) G(xi))"][j],
                );
                self.poly(pts(700, f), c, 4.);
                self.glow(f(q), c);
                self.num(
                    1810.,
                    yy - 75.,
                    24.,
                    c,
                    format!("{:.3}", (yy - f(q)[1]) / 176. * [2.5, 1.08, 2.7][j]),
                )
            }
            self.line([405. + 1320. * q, 151.], [405. + 1320. * q, 914.], Y, 2.);
            self.txt(1010., 931., 22., M, "Frequency   /   0 to 1 Hz");
            "$F_(f * g)(xi) = F(xi) dot G(xi)"
        }
    }
    fn land(&mut self, t: f64) -> &'static str {
        if t < 12. {
            self.surface(
                128,
                0.,
                0.9 * s(t / 12.),
                0.98 * s(t / 9.),
                s(t / 6.),
                true,
                true,
            );
            "$z=f(x,y)"
        } else if t < 36. {
            let a = (t - 12.) / 24.;
            let n = 256;
            let x = 3. * s((t - 15.) / 4.) + 9. * s((t - 23.) / 5.);
            let y = 3. - 3. * s((t - 12.) / 4.) + 5. * s((t - 19.) / 4.);
            for j in 0..3 {
                let mut v = vec![];
                for k in 0..n * n {
                    let u = (k % n) as f64 / n as f64;
                    let w = (k / n) as f64 / n as f64;
                    let b = (TAU * (x * u + y * w - a * 2.)).cos();
                    let c = (TAU * (-4. * u + 2. * w + a * 3.)).cos();
                    v.push(gray(
                        0.5 + 0.47
                            * [b, c, (b + c * s((t - 27.) / 5.)) / (1. + s((t - 27.) / 5.))][j],
                    ))
                }
                self.images.push((100 + 600 * j, 274, 520, n, v));
                self.txt(
                    360. + 600. * j as f64,
                    207.,
                    30.,
                    [B, V, T][j],
                    ["Wave A", "Wave B", "Weighted sum"][j],
                )
            }
            self.num(960., 877., 31., Y, format!("({x:.2}, {y:.2})"));
            self.txt(601., 877., 25., M, "Wave A   /   (u, v)");
            "$cos(2 pi (u x + v y)+phi)"
        } else {
            let (k, q) = if t < 53. {
                (0, (t - 36.) / 17.)
            } else if t < 60. {
                (1, (t - 53.) / 7.)
            } else if t < 66. {
                (2, (t - 60.) / 6.)
            } else if t < 71. {
                (3, (t - 66.) / 5.)
            } else if t < 77. {
                (4, (t - 71.) / 6.)
            } else {
                (5, (t - 77.) / 8.)
            };
            self.image(512, k, q, true);
            "$F(u,v)=integral integral f(x,y)e^(-i 2 pi (u x+v y)) dif x dif y"
        }
    }
    fn heat(&mut self, t: f64) -> &'static str {
        if t < 48. {
            let time = if t < 24. {
                1.85 * (t / 24.).powi(4)
            } else {
                0.78 * ((t - 24.) / 24.).powi(4)
            };
            let terms = [
                (1., 0.62),
                (3., -0.16),
                (5., 0.105),
                (9., 0.067),
                (15., 0.034),
            ];
            let h = |x: f64, k: f64, a: f64| {
                a * (PI * k * x).sin() * (-0.14 * (PI * k).powi(2) * time).exp()
            };
            let f = |x: f64| terms.iter().map(|&(k, a)| h(x, k, a)).sum::<f64>();
            let y = if t < 24. { 710. } else { 459. };
            let scale = if t < 24. { 485. } else { 297. };
            self.axis(217., y, 1486., 0.);
            self.line([217., y], [217., y - scale], M, 2.);
            self.poly(pts(980, |q| [217. + 1486. * q, y - scale * f(q)]), Y, 4.);
            let rod = y + 35.;
            for i in 0..744 {
                self.rect(
                    217. + i as f64 * 2.,
                    rod,
                    2.1,
                    53.,
                    temp(f(i as f64 / 743.)),
                )
            }
            for x in [217., 1703.] {
                self.dot([x, y], 6., B);
                self.txt(x, rod + 93., 23., M, "0")
            }
            self.txt(1500., 183., 24., M, "TIME");
            self.num(1665., 183., 27., W, format!("{time:.4}"));
            if t < 24. {
                let u = t / 24.;
                self.glow([217. + 1486. * u, y - scale * f(u)], T);
                self.lead(
                    [217. + 1486. * u, y - scale * f(u)],
                    [555., 175.],
                    T,
                    "temperature",
                    s(t / 2.) * s(24. - t),
                );
                self.txt(
                    960.,
                    887.,
                    26.,
                    W,
                    "Unit length   /   endpoints held at zero",
                )
            } else {
                for (j, (k, a)) in terms.into_iter().enumerate() {
                    let x = 85. + j as f64 * 357.;
                    let c = [B, T, Y, V, R][j];
                    self.num(x + 153., 646., 26., c, format!("n={k}"));
                    self.line([x, 762.], [x + 308., 762.], G, 2.);
                    self.poly(
                        pts(300, |u| [x + 308. * u, 762. - 67. * h(u, k, a) / a.abs()]),
                        c,
                        3.,
                    );
                    self.num(
                        x + 153.,
                        877.,
                        23.,
                        c,
                        format!("{:.5}", (-0.14 * (PI * k).powi(2) * time).exp()),
                    )
                }
                self.txt(
                    960.,
                    927.,
                    22.,
                    M,
                    "Relative amplitude   /   each mode starts at 1",
                );
                self.txt(1000., 165., 35., R, "$e^(-alpha n^2 pi^2 t)");
                self.lead(
                    [1014., 150.],
                    [703., 184.],
                    R,
                    "rate grows as n²",
                    s((t - 34.) / 2.) * s(48. - t),
                )
            }
            if t < 24. {
                "$(∂ u)/(∂ t)=alpha (∂^2 u)/(∂ x^2)"
            } else {
                "$u=sum_(n=1)^infinity b_(n) sin(n pi x/L) e^(-alpha (n pi/L)^2 t)"
            }
        } else {
            let q = (t - 48.) / 62.;
            let time = 0.02 * q + 0.22 * q.powi(3) + 2.2 * q.powi(12);
            let tilt = 1.01 * s((t - 53.) / 12.);
            self.surface(
                128,
                time,
                4.4 * q * s((t - 54.) / 14.),
                tilt,
                s((t - 52.) / 12.),
                false,
                true,
            );
            if t < 53. {
                let k = s((t - 48.) / 5.);
                for draw in &mut self.f.draws {
                    if let Shape::LitMesh { vertices, .. } = &mut draw.shape {
                        for p in vertices {
                            p[0] = 675. + 240. * (1. - k) + (p[0] - 675.) * (2.42 - 1.42 * k);
                            p[1] = 550. + (p[1] - 550.) * (0.088 + 0.912 * k)
                        }
                    } else {
                        draw.opacity = k
                    }
                }
            }
            if t < 84. {
                "$(∂ u)/(∂ t)=alpha ((∂^2 u)/(∂ x^2)+(∂^2 u)/(∂ y^2))"
            } else {
                "$b_(m n)(t)=b_(m n)(0) e^(-alpha pi^2(m^2+n^2)t)"
            }
        }
    }
    fn end(&mut self, t: f64) -> &'static str {
        let j = if t < 4. {
            0
        } else if t < 6. {
            1
        } else if t < 10. {
            2
        } else if t < 13. {
            3
        } else if t < 17. {
            4
        } else if t < 22. {
            5
        } else {
            6
        };
        match j {
            0 => self.rotation(25. + t * 2.),
            1 => self.waves(36. + (t - 4.) * 14.),
            2 => self.chain(5, 1000, (t - 6.) / 4., 1., 1., true),
            3 => {
                self.frequency(11. + (t - 10.) * 7.);
            }
            4 => self.image(512, 0, (t - 13.) / 4., true),
            5 => self.surface(
                128,
                0.086 * (t - 17.).powi(2),
                t * 0.4,
                0.95,
                1.,
                false,
                true,
            ),
            _ => {
                let a = 0.58 * (t - 22.);
                let p = [960. + 222. * a.cos(), 473. - 222. * a.sin()];
                self.ring([960., 473.], 222., B, 3.);
                self.arrow([960., 473.], p, Y, 5.);
                self.glow(p, Y);
                self.txt(
                    960.,
                    800.,
                    60.,
                    fade(W, s((t - 23.) / 2.)),
                    "$e^(i theta)=cos theta+i sin theta",
                );
                self.txt(
                    960.,
                    897.,
                    27.,
                    fade(T, s(t - 25.)),
                    "Countless simple rotations can draw a complex world.",
                )
            }
        }
        let boundaries = [0., 4., 6., 10., 13., 17., 22., 30.];
        let a = s((t - boundaries[j]) / 0.31).min(s((boundaries[j + 1] - t) / 0.31));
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
        ""
    }
}
