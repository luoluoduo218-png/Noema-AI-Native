const LEN: [f64; 10] = [0., 60., 70., 50., 120., 75., 60., 85., 110., 30.];
fn film(p: &mut Page, id: usize, t: f64) {
    let (mut head, mut sub) = ("", "");
    for line in include_str!("story.tsv").lines() {
        let mut s = line.split('\t');
        if s.next().unwrap().parse::<usize>().unwrap() == id
            && s.next().unwrap().parse::<f64>().unwrap() <= t
        {
            head = s.next().unwrap();
            sub = s.next().unwrap()
        }
    }
    let (j, u) = if id == 9 {
        match t as i32 {
            0..=2 => (1, 30. + t),
            3..=4 => (2, 48. + t),
            5..=9 => (4, 93. + (t - 5.) * 1.4),
            10..=13 => (5, 14. + t - 10.),
            14..=16 => (7, 31. + (t - 14.) * 4.),
            17..=20 => (8, 80. + (t - 17.) * 7.),
            _ => (1, 29. + t - 21.),
        }
    } else {
        (id, t)
    };
    if j != 1 || u >= 6. {
        p.line([1340., 185.], [1340., 879.], D, 2.);
    }
    match j {
        1 => rotation(p, u),
        2 => compose(p, u),
        3 => gibbs(p, u),
        4 => draw_whale(p, u, false),
        5 => frequencies(p, u),
        6 => convolve(p, u),
        7 => pictures(p, u),
        8 => thermal(p, u),
        _ => (),
    }
    p.rect([0., 0., 1920., 153.], BG);
    p.rect([0., 907., 1920., 173.], BG);
    p.text("FOURIER ANALYSIS", 210., 57., 24., 320., G);
    p.text(head, 820., 90., 54., 895., W);
    p.text(
        "FROM ROTATING CIRCLES TO THE HEAT EQUATION",
        1560.,
        64.,
        21.,
        610.,
        L,
    );
    p.num(format!("0{id}"), 112., 111., Y);
    p.line([197., 110.], [324., 110.], D, 3.);
    p.line([75., 943.], [1845., 943.], D, 2.);
    p.line([75., 943.], [75. + 1770. * t / LEN[id], 943.], G, 4.);
    p.text(sub, 960., 1002., 35., 1770., W);
    let a = if id == 1 && t < 1. {
        1. - ease(t)
    } else if id == 9 {
        ease((t - 28.4) / 1.55)
    } else {
        0.
    };
    if a > 0. {
        p.rect([0., 0., 1920., 1080.], fade([0, 0, 0, 255], a))
    }
}
fn right(p: &mut Page, key: &str, y: f64, c: Color) {
    p.text(
        key,
        1620.,
        y,
        if key.starts_with('@') { 40. } else { 28. },
        478.,
        c,
    )
}
fn read(p: &mut Page, key: &str, x: f64, y: f64, v: f64, c: Color) {
    p.text(key, x, y, 24., 260., L);
    p.num(format!("{v:.5}"), x, y + 49., c)
}
fn rotation(p: &mut Page, t: f64) {
    let o = [360., 525.];
    let r = 230. * ease((t - 1.) / 4.);
    let angle = |s: f64| {
        TAU / 8.
            * (s - 5. - 2. * (s - 38.).max(0.) + 3. * (s - 44.).max(0.) + (s - 50.).max(0.)
                - 2. * (s - 55.).max(0.))
            + PI / 2. * ease((s - 55.) / 1.)
    };
    let a = angle(t);
    let b = polar(o, r, a);
    let ax = [b[0], o[1]];
    let ay = [o[0], b[1]];
    if t < 6. {
        p.text(
            "How can rotating circles draw the world?",
            1350.,
            506.,
            48.,
            1020.,
            W,
        )
    }
    p.glow(b, Y);
    if t <= 1.1 {
        return;
    }
    p.path(points(241, |u| polar(o, r, TAU * u)), B, 3.);
    if t < 6. {
        return;
    }
    p.line([72., 525.], [654., 525.], L, 1.6);
    p.line([360., 233.], [360., 820.], L, 1.6);
    p.text("Real", 627., 560., 24., 82., B);
    p.text("Imaginary", 360., 205., 24., 150., G);
    p.path(points(64, |u| polar(o, 57., a.rem_euclid(TAU) * u)), Y, 3.);
    p.line(o, b, Y, 4.);
    p.line(b, ax, B, 2.);
    p.line(b, ay, G, 2.);
    p.dot(ax, 6., B);
    p.dot(ay, 6., G);
    right(
        p,
        if t < 30. {
            "@z = cos theta + i sin theta"
        } else {
            "@e^(i theta) = cos theta + i sin theta"
        },
        269.,
        W,
    );
    for (i, k, c) in [(0, "@cos theta", B), (1, "@sin theta", G)] {
        let y = 347. + i as f64 * 344.;
        let h = |s: f64| {
            if i == 0 {
                angle(s).cos()
            } else {
                angle(s).sin()
            }
        };
        read(p, k, 1615., 435. + 155. * i as f64, h(t), c);
        if t > if i == 0 { 11. } else { 17. } {
            p.axis(705., y, 560., 115.);
            let start = (t - 10.).max(5.);
            p.path(
                points(500, |q| {
                    [705. + 560. * q, y - 115. * h(start + (t - start) * q)]
                }),
                c,
                3.6,
            );
            p.glow([1265., y - 115. * h(t)], c);
            p.text(k, 793., y - 144., 28., 186., c)
        }
    }
    read(p, "Angle in radians", 1615., 748., a.rem_euclid(TAU), Y)
}
fn square(n: usize, x: f64) -> f64 {
    let (mut s, mut v) = (0., C::cis(x));
    let w = C::cis(2. * x);
    for j in 0..n {
        s += v.im / (2 * j + 1) as f64;
        v = v * w
    }
    4. * s / PI
}
fn compose(p: &mut Page, t: f64) {
    let q = (t / 8.).fract();
    let x = q * TAU;
    let a = 98. + 1120. * q;
    if t < 32. {
        let n = (1 + t as usize / 6).min(4);
        let mut y = 775.;
        for j in 0..n {
            let f = (2 * j + 1) as f64;
            let h = 245. + 117. * j as f64;
            let c = [B, G, Y, V][j];
            p.axis(98., h, 1120., 48.);
            p.path(
                points(512, |u| {
                    [98. + 1120. * u, h - 48. * (f * TAU * u).sin() / f]
                }),
                c,
                3.,
            );
            let v = (f * x).sin() / f;
            p.dot([a, h - 48. * v], 7., c);
            p.text(
                ["@sin x", "@sin(3 x)/3", "@sin(5 x)/5", "@sin(7 x)/7"][j],
                1590.,
                h,
                31.,
                370.,
                c,
            );
            let b = 1236. + 20. * j as f64;
            p.line([b, y], [b, y - 108. * v], c, 6.);
            p.dot([b, y - 108. * v], 5., c);
            p.line([b, y - 108. * v], [b + 20., y - 108. * v], L, 1.);
            y -= 108. * v
        }
        p.axis(98., 775., 1120., 109.);
        p.path(
            points(512, |u| {
                [98. + 1120. * u, 775. - 108. * square(n, TAU * u) * PI / 4.]
            }),
            W,
            4.,
        );
        p.line([a, 185.], [a, 884.], Y, 1.6);
        p.glow([a, y], Y);
        read(p, "Signed sum", 1615., 740., (775. - y) / 108., Y)
    } else {
        let n = [1, 2, 3, 5, 10, 20, 50, 100, 500][(((t - 32.) / 4.) as usize).min(8)];
        p.axis(90., 524., 1180., 199.);
        for j in 0..40 {
            let x = 90. + 29.5 * j as f64;
            let y = if j < 20 { 723. } else { 325. };
            p.line([x, y], [x + 19., y], L, 2.)
        }
        p.line([680., 325.], [680., 723.], L, 1.5);
        p.path(
            points(4097, |u| {
                [90. + 1180. * u, 524. - 199. * square(n, TAU * (u - 0.5))]
            }),
            B,
            3.,
        );
        let u = 0.5 + 0.385 * (t * 0.94).sin();
        p.glow(
            [90. + 1180. * u, 524. - 199. * square(n, TAU * (u - 0.5))],
            Y,
        );
        right(p, "@4/pi sum_(k=0)^(N-1) sin((2 k+1)x)/(2 k+1)", 272., W);
        right(p, "Odd harmonics", 444., L);
        p.num(n.to_string(), 1620., 494., Y);
        let err = 1.
            - 8. / PI.powi(2)
                * (0..n)
                    .map(|j| 1. / ((2 * j + 1) as f64).powi(2))
                    .sum::<f64>();
        read(p, "Mean squared error", 1620., 620., err, G);
        p.text("Target", 1160., 215., 24., 145., L);
        p.text("@0", 681., 820., 26., 70., W)
    }
}
fn gibbs(p: &mut Page, t: f64) {
    let n = [5, 10, 20, 50, 100, 500, 1000][(t as usize / 7).min(6)];
    let d = PI / (2 * n) as f64;
    let peak = square(n, d);
    let span = PI * (1. - ease(t / 6.)) + d * (4. + 2. * (t * 0.93).cos());
    let x = 676. + 559. * d / span;
    p.axis(117., 489., 1118., 184.);
    p.path(
        vec![[117., 673.], [676., 673.], [676., 305.], [1235., 305.]],
        L,
        2.,
    );
    p.path(
        points(1801, |u| {
            [
                117. + 1118. * u,
                489. - 184. * square(n, span * (2. * u - 1.)),
            ]
        }),
        B,
        3.6,
    );
    p.line([x, 305.], [x, 489. - 184. * peak], R, 6.);
    p.call(
        [x, 489. - 184. * peak],
        [1150., 203.],
        "First peak",
        t.min(50. - t),
    );
    p.line([676., 395.], [x, 395.], Y, 3.);
    p.text("@pi/(2 N)", (676. + x) / 2., 436., 26., 125., Y);
    p.path(
        points(2201, |u| {
            [117. + 1118. * u, 804. - 52. * square(n, TAU * (u - 0.5))]
        }),
        G,
        2.,
    );
    let r = 559. * span / PI;
    p.path(
        vec![
            [676. - r, 732.],
            [676. + r, 732.],
            [676. + r, 875.],
            [676. - r, 875.],
            [676. - r, 732.],
        ],
        Y,
        2.,
    );
    right(p, "Terms", 232., L);
    p.num(n.to_string(), 1620., 281., W);
    read(p, "Peak height", 1620., 370., peak, Y);
    read(p, "Peak distance", 1620., 493., d, B);
    read(p, "Excess / jump  (%)", 1620., 626., 50. * (peak - 1.), R);
    right(p, "Limit   8.949 %", 810., G)
}

fn draw_whale(p: &mut Page, t: f64, full: bool) {
    let first = t < 30.;
    let s = (t / 6.) as usize;
    let k = if t < 37. {
        0
    } else {
        (1 + ((t - 37.) / 7.) as usize).min(10)
    };
    let n = if first {
        [1, 2, 32, 60, 128][s]
    } else {
        [1, 1, 3, 5, 10, 25, 50, 100, 250, 500, 1000][k]
    };
    let u = if first {
        (t % 6.) / 6.
    } else if t >= 100. {
        ((t - 100.) / 16.).min(1.)
    } else {
        ((t - 30.) % 7.) / 7.
    };
    let simple;
    let co = if first {
        let v = (0..2048)
            .map(|i| {
                let a = i as f64 * TAU / 2048.;
                let x = a.cos();
                let y = a.sin();
                match s {
                    0 => C::cis(a).scale(0.52),
                    1 => C {
                        re: 0.72 * x,
                        im: 0.44 * y,
                    },
                    2 => C {
                        re: 0.48 * y.powi(3),
                        im: 0.03
                            * (13. * x
                                - 5. * (2. * a).cos()
                                - 2. * (3. * a).cos()
                                - (4. * a).cos()),
                    },
                    3 => {
                        let b = (10 * i / 2048) as f64;
                        let star = |j: f64| {
                            C::cis(PI / 2. + j * PI / 5.).scale(if j % 2. == 0. {
                                0.55
                            } else {
                                0.24
                            })
                        };
                        let q = i as f64 * 10. / 2048. - b;
                        star(b).scale(1. - q) + star(b + 1.).scale(q)
                    }
                    _ => C { re: y, im: x }.scale(0.108 * (x.exp() - 2. * (4. * a).cos() + 0.8)),
                }
            })
            .collect();
        simple = harmonics(v).unwrap();
        &simple
    } else {
        &p.m.coef
    };
    let z = chain(&co[..=n], u);
    let last = z[n];
    let zoom = if t >= 100. {
        ease((t - 100.) / 5.) * ease((114. - t) / 5.)
    } else {
        0.
    };
    let scale = 572. * (1. + 16. * zoom);
    let pos = |a: C| {
        [
            686. + scale * a.re - 572. * 17. * zoom * last.re,
            530. - scale * a.im + 572. * 17. * zoom * last.im,
        ]
    };
    let trace = |count: usize| {
        let mut v = vec![C::cis(0.).scale(0.); co.len()];
        for &(f, c) in &co[..=count] {
            v[f.rem_euclid(co.len() as i64) as usize] = c.scale(co.len() as f64)
        }
        fft(&mut v, true).unwrap();
        v
    };
    let alpha = ease((118. - t) / 3.);
    if alpha > 0. {
        p.path(
            trace(co.len() - 1).into_iter().map(pos).collect(),
            fade(L, 0.38 * alpha),
            2.,
        )
    }
    let mut v: Vec<_> = trace(n)
        .into_iter()
        .take(1 + (u * co.len() as f64) as usize)
        .map(pos)
        .collect();
    v.push(pos(last));
    p.path(v, Y, 4.);
    if alpha > 0. {
        for i in 1..=n {
            let (f, c) = co[i];
            let r = scale * c.magnitude();
            let a = pos(z[i - 1]);
            let b = pos(z[i]);
            if full || r > 0.65 {
                p.path(
                    points((r.sqrt() as usize * 7).clamp(20, 350), |v| {
                        polar(a, r, TAU * v)
                    }),
                    fade(if f > 0 { B } else { V }, 0.58 * alpha),
                    1.6,
                );
                p.line(a, b, fade(G, alpha), 2.)
            }
        }
        p.glow(pos(last), Y)
    }
    p.rect([1337., 151., 583., 760.], BG);
    p.line([1340., 185.], [1340., 879.], D, 2.);
    if t >= 118. {
        right(p, "The whale", 510., Y);
        return;
    }
    right(p, "Rotating circles", 209., L);
    p.num(n.to_string(), 1620., 258., Y);
    right(p, "@z(t) = sum_(n) c_(n) e^(i 2 pi n t)", 366., W);
    right(
        p,
        "@c_(n) = integral_0^1 z(t)e^(-i 2 pi n t) dif t",
        484.,
        W,
    );
    read(
        p,
        "RMS distance",
        1620.,
        596.,
        co[n + 1..]
            .iter()
            .map(|(_, a)| a.magnitude().powi(2))
            .sum::<f64>()
            .sqrt(),
        G,
    );
    right(p, "Leading frequencies", 753., L);
    for i in 1..=n.min(3) {
        p.num(
            format!("{:+}", co[i].0),
            1360. + 129. * i as f64,
            810.,
            if co[i].0 > 0 { B } else { V },
        )
    }
}
fn wave(x: f64, j: usize) -> f64 {
    let a = x * TAU;
    [(2. * a).sin(), 0.6 * (5. * a).sin(), 0.3 * (9. * a).cos()][j]
}
fn sig(x: f64) -> f64 {
    wave(x, 0) + wave(x, 1) + wave(x, 2)
}
fn frequencies(p: &mut Page, t: f64) {
    let cs = [B, G, V];
    if t < 32. {
        let sep = ease((t - 7.) / 10.);
        let a = 1.35 * ease((t - 14.) / 17.);
        let pr = |x: f64, f: f64, y: f64| {
            let u = (x - 0.5) * 927.;
            let v = (f - 4.5) * sep * 66.;
            [
                692. + u * a.cos() - v * a.sin(),
                532. + 0.48 * (u * a.sin() + v * a.cos()) - y * (152. - 47. * sep),
            ]
        };
        for f in [0., 2., 5., 9.] {
            p.line(pr(0., f, 0.), pr(1., f, 0.), D, 2.)
        }
        for x in [0., 0.25, 0.5, 0.75, 1.] {
            p.line(pr(x, 0., 0.), pr(x, 9., 0.), D, 2.)
        }
        let q = (t / 6.).fract();
        if t < 15. {
            p.path(points(700, |x| pr(x, 0., sig(x))), W, 3.);
            p.glow(pr(q, 0., sig(q)), Y)
        }
        if t > 7. {
            for j in 0..3 {
                let f = [2., 5., 9.][j];
                p.path(points(620, |x| pr(x, f, wave(x, j))), fade(cs[j], sep), 3.);
                p.glow(pr(q, f, wave(q, j)), cs[j]);
                p.text(
                    ["2 Hz", "5 Hz", "9 Hz"][j],
                    pr(1., f, 0.)[0] + 50.,
                    pr(1., f, 0.)[1],
                    25.,
                    85.,
                    cs[j],
                )
            }
        }
        for j in 0..3 {
            right(
                p,
                ["@sin(4 pi t)", "@0.6 sin(10 pi t)", "@0.3 cos(18 pi t)"][j],
                298. + 115. * j as f64,
                cs[j],
            );
        }
        right(p, "One second of sound", 715., L);
        right(p, "Time   /   Frequency   /   Value", 785., W)
    } else {
        let f = if t < 48. {
            (t - 32.) / 8.
        } else if t < 55. {
            2. + 3. * ease((t - 51.) / 4.)
        } else if t < 62. {
            5. + 4. * ease((t - 58.) / 4.)
        } else {
            9. + 1.2 * ease((t - 66.) / 7.)
        };
        let q = (t / 4.).fract();
        p.axis(110., 292., 1120., 95.);
        p.path(
            points(700, |x| [110. + 1120. * x, 292. - 50. * sig(x)]),
            W,
            3.,
        );
        p.glow([110. + 1120. * q, 292. - 50. * sig(q)], Y);
        let o = [403., 655.];
        let pos = |z: C| [o[0] + 121. * z.re, o[1] - 121. * z.im];
        let w = |x: f64| C::cis(-TAU * f * x).scale(sig(x));
        p.axis(154., 655., 498., 192.);
        p.path(points(1301, |x| pos(w(x))), B, 2.);
        p.line(o, pos(C::cis(-TAU * f * q)), G, 4.);
        p.dot(pos(w(q)), 6., W);
        let mean = (0..2048)
            .map(|i| w(i as f64 / 2048.))
            .reduce(|a, b| a + b)
            .unwrap()
            .scale(1. / 2048.);
        p.glow(pos(mean), Y);
        p.text("Complex mean", 400., 418., 24., 300., Y);
        p.text("Amplitude", 985., 435., 25., 250., G);
        p.line([738., 799.], [1260., 799.], L, 2.);
        for (j, h) in [1., 0.6, 0.3].into_iter().enumerate() {
            let x = 740. + 46. * [2., 5., 9.][j];
            p.rect([x - 7., 799. - 292. * h, 14., 292. * h], cs[j]);
            p.text(["2 Hz", "5 Hz", "9 Hz"][j], x, 832., 22., 86., cs[j])
        }
        p.glow([740. + 46. * f, 799. - 584. * mean.magnitude()], Y);
        right(p, "@F(xi)=integral_0^1 f(t)e^(-i 2 pi xi t) dif t", 246., W);
        read(p, "Frequency in Hz", 1620., 354., f, Y);
        read(p, "Real part", 1620., 478., mean.re, B);
        read(p, "Imaginary part", 1620., 610., mean.im, G);
        read(
            p,
            "Twice the magnitude",
            1620.,
            744.,
            2. * mean.magnitude(),
            V,
        )
    }
}
fn convolve(p: &mut Page, t: f64) {
    let g = |x: f64| {
        if x < 0. {
            0.
        } else if x < 0.5 {
            2. * x
        } else {
            ((2. - x) / 1.5).max(0.)
        }
    };
    let area = |s: f64| {
        (0..512)
            .map(|i| g(s + 1. - (i as f64 + 0.5) / 256.))
            .sum::<f64>()
            / 256.
    };
    if t < 43. {
        let s = if t < 14. {
            0.
        } else if t < 19. {
            -1.65 * ease((t - 14.) / 5.)
        } else {
            -1.65 + 5.25 * ease((t - 19.) / 24.)
        };
        let pos = |x: f64| 112. + (x + 3.) * 158.;
        for y in [383., 615., 846.] {
            p.axis(112., y, 1106., 61.)
        }
        let pulse = |x: f64| if x.abs() <= 1. { 1. } else { 0. };
        p.path(
            points(801, |u| {
                let x = u * 7. - 3.;
                [pos(x), 383. - 151. * pulse(x)]
            }),
            B,
            3.,
        );
        p.path(
            points(601, |u| {
                let x = 2. * u;
                [
                    pos(s + (1. - 2. * ease((t - 7.) / 6.)) * x),
                    383. - 151. * g(x),
                ]
            }),
            G,
            4.,
        );
        if t >= 14. {
            for i in 0..300 {
                let x = i as f64 / 150. - 1.;
                let y = g(s - x) * 161.;
                if y > 0. {
                    p.line([pos(x), 615.], [pos(x), 615. - y], fade(Y, 0.67), 1.35)
                }
            }
            p.path(
                points(801, |u| {
                    let x = u * 7. - 3.;
                    [pos(x), 615. - 161. * pulse(x) * g(s - x)]
                }),
                Y,
                3.,
            );
            p.path(
                points(451, |u| {
                    let x = 7. * u - 3.;
                    [pos(x), 846. - 155. * area(x)]
                }),
                V,
                3.,
            );
            p.glow([pos(s), 846. - 155. * area(s)], Y);
        } else {
            p.path(
                points(600, |u| {
                    let x = 2. * u;
                    [pos(x), 615. - 151. * g(x)]
                }),
                G,
                3.,
            );
            p.text("Original response", 840., 720., 32., 482., G)
        }
        right(p, "@f(tau)", 234., B);
        right(
            p,
            if t < 7. {
                "@g(tau)"
            } else if t < 14. {
                "@g(-tau)"
            } else {
                "@g(t-tau)"
            },
            318.,
            G,
        );
        right(p, "@integral f(tau)g(t-tau) dif tau", 475., W);
        read(p, "Shift", 1620., 590., s, G);
        if t >= 14. {
            read(p, "Area", 1620., 737., area(s), Y)
        }
    } else {
        let q = (t - 43.) / 17.;
        for j in 0..3 {
            let h = 396. + 220. * j as f64;
            let v = |u: f64| {
                let f = u * 2.5;
                let a = if f == 0. {
                    2.
                } else {
                    (TAU * f).sin() / (PI * f)
                };
                let b = (0..512)
                    .map(|i| {
                        let x = (i as f64 + 0.5) / 256.;
                        C::cis(-TAU * f * x).scale(g(x) / 256.)
                    })
                    .reduce(|a, b| a + b)
                    .unwrap()
                    .magnitude();
                [a.abs(), b, a.abs() * b][j]
            };
            p.axis(120., h, 1114., 53.);
            p.path(
                points(401, |u| [120. + 1114. * u, h - 80. * v(u)]),
                [B, G, Y][j],
                3.,
            );
            p.glow([120. + 1114. * q, h - 80. * v(q)], Y);
            right(
                p,
                ["@abs(F(xi))", "@abs(G(xi))", "@abs(F(xi)G(xi))"][j],
                h - 42.,
                [B, G, Y][j],
            );
        }
        p.line([120. + 1114. * q, 203.], [120. + 1114. * q, 854.], W, 1.5);
        right(p, "@hat(f ∗ g)=hat(f) hat(g)", 212., W)
    }
}

fn pictures(p: &mut Page, t: f64) {
    let n = p.m.n;
    let mut a = p.m.pic.clone();
    fft2(&mut a, n, true).unwrap();
    let gray = |v: &[C]| {
        v.iter()
            .map(|c| (255. * c.re).round() as u8)
            .collect::<Vec<_>>()
    };
    if t < 14. {
        p.tile(84, 293, 470, n, gray(&a));
        p.mesh(
            128,
            0.6 * t / 14.,
            1.1 * ease(t / 10.),
            [950., 605.],
            555.,
            |x, y| a[(y * 511.) as usize * n + (x * 511.) as usize].re * ease(t / 7.),
        );
        right(p, "@z=f(x,y)", 299., Y);
        right(p, "Brightness", 498., W);
        right(p, "512 by 512 samples", 573., L);
        right(p, "Black   0      White   1", 670., G);
        return;
    }
    if t < 28. {
        let mut total = vec![0.; n * n];
        let mut count = 0.;
        for j in 0..3 {
            let mut tile = vec![];
            let weight = ease((t - 14. - j as f64 * 3.) / 2.);
            count += weight;
            for i in 0..n * n {
                let x = (i % n) as f64 / n as f64;
                let y = (i / n) as f64 / n as f64;
                let h = (TAU * ([4. * x, 7. * y, 4. * x + 9. * y][j] - (t - 14.) * 0.24)).cos();
                total[i] += weight * h;
                tile.push((127.5 * (1. + h)) as u8)
            }
            p.tile(92 + 390 * j, 226, 300, n, tile)
        }
        p.tile(
            477,
            549,
            340,
            n,
            total
                .iter()
                .map(|v| (127.5 * (1. + v / count.max(1.))) as u8)
                .collect(),
        );
        right(p, "@cos(2 pi (u x+v y)+phi)", 336., G);
        right(p, "Direction and spacing", 498., L);
        right(p, "Phase shifts the crests", 647., Y);
        return;
    }
    let r = if t < 44. {
        2. + 254. * ((t - 28.) / 16.).powi(2)
    } else if t < 51. {
        21. - 19. * ease((t - 44.) / 7.)
    } else if t < 58. {
        3. + 30. * ease((t - 51.) / 7.)
    } else {
        125. + 120. * (t * 0.92).cos()
    };
    let mut spec = vec![0; n * n];
    let mut phase = spec.clone();
    let mut v = p.m.pic.clone();
    let high = (51. ..58.).contains(&t);
    let pair = (3 + ((t - 79.).max(0.) * 2.) as i64, 2);
    for (i, c) in v.iter_mut().enumerate() {
        let u = frequency(i % n, n);
        let w = frequency(i / n, n);
        let d = (u as f64).hypot(w as f64);
        let j = ((i / n + n / 2) % n) * n + (i % n + n / 2) % n;
        spec[j] = (c.magnitude().ln_1p() * 23.) as u8;
        phase[j] = ((c.phase() + PI) * 255. / TAU) as u8;
        if t >= 79. {
            if (u, w) != pair && (u, w) != (-pair.0, -pair.1) {
                *c = c.scale(0.)
            } else {
                spec[j] = 255
            }
        } else if t >= 65. {
            let z = p.m.other[i];
            let (mag, ang) = if t < 72. {
                (c.magnitude(), z.phase())
            } else {
                (z.magnitude(), c.phase())
            };
            let factor = ease(if t < 72. {
                (t - 65.) / 6.
            } else {
                (t - 72.) / 6.
            });
            let base = if t < 72. { *c } else { z };
            *c = base.scale(1. - factor) + C::cis(ang).scale(mag * factor)
        } else if (d <= r) == high {
            *c = c.scale(0.)
        }
    }
    if t >= 79. {
        for i in 0..n * n {
            let x = (i % n) as f64 - 256.;
            let y = (i / n) as f64 - 256.;
            spec[i] = if (x - pair.0 as f64 * 14.).hypot(y - 28.) < 10.
                || (x + pair.0 as f64 * 14.).hypot(y + 28.) < 10.
            {
                255
            } else if x.abs() < 2. || y.abs() < 2. {
                85
            } else {
                20
            }
        }
    }
    if t < 65. {
        for i in 0..n * n {
            if (((i % n) as f64 - 256.).hypot((i / n) as f64 - 256.) - r).abs() < 1.45 {
                spec[i] = 255
            }
        }
    }
    fft2(&mut v, n, true).unwrap();
    let err = (a
        .iter()
        .zip(&v)
        .map(|(x, y)| (x.re - y.re).powi(2))
        .sum::<f64>()
        / (n * n) as f64)
        .sqrt();
    let gain = if t >= 79. {
        0.49 / v.iter().map(|c| c.re.abs()).fold(1e-12, f64::max)
    } else if high {
        2.
    } else {
        1.
    };
    let pixels = v
        .iter()
        .map(|c| (255. * (c.re * gain + if high || t >= 79. { 0.5 } else { 0. })).round() as u8)
        .collect();
    if t >= 65. && t < 79. {
        let mut b = p.m.other.clone();
        fft2(&mut b, n, true).unwrap();
        p.tile(96, 247, 282, n, gray(&b))
    } else {
        p.tile(96, 247, 282, n, gray(&a))
    }
    p.tile(410, 247, 282, n, spec);
    p.tile(254, 598, 282, n, phase);
    p.tile(733, 298, 547, n, pixels);
    for (key, x, y) in [
        (
            if (65. ..79.).contains(&t) {
                "Second input"
            } else {
                "Original"
            },
            237.,
            210.,
        ),
        (
            if t >= 79. {
                "Selected bins (zoom)"
            } else {
                "Log magnitude"
            },
            551.,
            210.,
        ),
        ("Phase", 395., 559.),
        ("Reconstruction", 1007., 247.),
    ] {
        p.text(key, x, y, 25., 290., W)
    }
    right(p, "@F(u,v) = integral integral f(x,y)", 258., W);
    right(p, "@e^(-i 2 pi (u x+v y)) dif x dif y", 325., W);
    if t < 65. {
        read(p, "Cutoff in bins", 1620., 440., r, Y)
    } else {
        right(
            p,
            if t < 72. {
                "Phase from crescent"
            } else if t < 79. {
                "Phase from lake"
            } else {
                "One pair, contrast scaled"
            },
            458.,
            Y,
        )
    }
    read(p, "RMS versus lake", 1620., 575., err, G);
    right(
        p,
        if high {
            "Signed detail, gain 2"
        } else {
            "Inverse 2D FFT"
        },
        758.,
        L,
    )
}
fn temp(x: f64, y: f64, t: f64) -> f64 {
    let mut v = 0.;
    for (m, n, b) in [
        (1, 1, 0.79),
        (3, 1, 0.32),
        (1, 3, 0.28),
        (3, 3, 0.105),
        (2, 2, 0.095),
    ] {
        v += b * (m as f64 * PI * x).sin() * (n as f64 * PI * y).sin() * heat_decay(m, n, 0.04, t)
    }
    v
}
fn thermal(p: &mut Page, t: f64) {
    if t < 45. {
        let tm = if t < 18. {
            t * 0.085
        } else {
            ((t - 18.) / 27.).powi(2) * 7.
        };
        let term = |x: f64, j: usize| {
            let n = [1, 3, 7][j];
            [0.73, 0.285, 0.12][j] * (PI * x * n as f64).sin() * heat_decay(n, 0, 0.04, tm)
        };
        let h = |x: f64| term(x, 0) + term(x, 1) + term(x, 2);
        p.axis(113., 509., 1117., 105.);
        p.path(
            points(641, |u| [113. + 1117. * u, 509. - 301. * h(u)]),
            Y,
            4.,
        );
        for i in 0..560 {
            let x = i as f64 / 559.;
            let [r, g, b] = heatcolor(h(x));
            p.rect([113. + x * 1117., 527., 3.3, 46.], [r, g, b, 255])
        }
        p.text("0", 113., 602., 22., 60., W);
        p.text("1", 1230., 602., 22., 60., W);
        for j in 0..3 {
            let y = 679. + 79. * j as f64;
            let c = [B, G, V][j];
            p.line([208., y], [1224., y], D, 1.);
            p.text(["n = 1", "n = 3", "n = 7"][j], 146., y, 21., 95., c);
            p.path(
                points(501, |u| [208. + 1016. * u, y - 53. * term(u, j)]),
                c,
                3.,
            )
        }
        right(p, "@u_(t) = alpha u_(x x)", 254., W);
        right(
            p,
            "@sum_(n) b_(n) sin(n pi x)e^(-alpha n^2 pi^2 t)",
            387.,
            W,
        );
        right(p, "@n^2", 506., Y);
        right(p, "Decay rate multiplier", 561., Y);
        read(p, "Time", 1620., 668., tm, G);
        right(p, "Unit length    /    alpha = 0.04", 821., L)
    } else {
        let q = (t - 45.) / 65.;
        let tm = 6.2 * q.powf(2.55);
        let tilt = 1.14 * ease(q * 5.);
        let a = q * 4.3;
        let mut max = 0_f64;
        let mut map = vec![0.; 128 * 128];
        for i in 0..128 * 128 {
            let h = temp((i % 128) as f64 / 127., (i / 128) as f64 / 127., tm);
            map[i] = h;
            max = max.max(h)
        }
        p.mesh(128, a, tilt, [568., 552.], 638., |x, y| {
            map[(y * 127.).round() as usize * 128 + (x * 127.).round() as usize]
        });
        for j in 0..100 {
            for i in 0..100 {
                let h = map[(j * 127 / 99) * 128 + i * 127 / 99];
                let [r, g, b] = heatcolor(h);
                let col = if (h * 8.).fract() < 0.064 && h > 0.1 {
                    W
                } else {
                    [r, g, b, 255]
                };
                p.rect(
                    [1044. + i as f64 * 2.78, 586. + j as f64 * 2.78, 4.3, 4.3],
                    col,
                )
            }
        }
        p.text("Isotherms", 1185., 551., 23., 205., L);
        for (u, v, c) in [(0.25, 0.25, Y), (0.5, 0.5, G)] {
            p.dot([1044. + 278. * u, 586. + 278. * v], 7., c)
        }
        p.line([112., 780.], [112., 370.], L, 2.);
        p.text("u", 110., 344., 27., 60., G);
        for offset in [0., PI / 2.] {
            let pt = [
                112. + 84. * (a + offset).cos(),
                780. + 84. * (a + offset).sin() * tilt.cos(),
            ];
            p.line([112., 780.], pt, Y, 2.);
            p.text(
                if offset == 0. { "x" } else { "y" },
                pt[0],
                pt[1] + 21.,
                20.,
                44.,
                Y,
            )
        }
        right(p, "@u_(t) = alpha (u_(x x)+u_(y y))", 228., W);
        right(p, "@e^(-alpha pi^2 (m^2+n^2)t)", 319., W);
        read(p, "Time", 1620., 408., tm, W);
        read(p, "Grid maximum", 1620., 512., max, B);
        read(p, "Quarter point", 1620., 630., temp(0.25, 0.25, tm), Y);
        read(p, "Center", 1620., 746., temp(0.5, 0.5, tm), G)
    }
}
