const HZ: [f64; 3] = [2., 5., 9.];
const AMP: [f64; 3] = [1., 0.6, 0.3];
const COL: [Color; 3] = [B, A, G];
fn tone(k: usize, t: f64) -> f64 {
    AMP[k] * (TAU * HZ[k] * t + if k == 2 { PI / 2. } else { 0. }).sin()
}
fn sound(t: f64) -> f64 {
    tone(0, t) + tone(1, t) + tone(2, t)
}
fn wind(f: f64) -> C {
    let mut z = C { re: 0., im: 0. };
    for i in 0..1024 {
        let x = i as f64 / 1024.;
        z = z + C::cis(-TAU * f * x).scale(sound(x) / 1024.)
    }
    z
}
fn signal(p: &mut Page, t: f64) {
    if t < 37.5 {
        p.math("$f(t) = sin(4 pi t) + 0.6 sin(10 pi t) + 0.3 cos(18 pi t)");
        let split = s((t - 6.) / 8.);
        let angle = s((t - 7.) / 23.) * 1.46;
        let (a, b) = angle.sin_cos();
        let extract = s((t - 23.) / 8.);
        let proj = |x: f64, y: f64, z: f64| {
            [
                800. + 1240. / (a + b) * ((x - 0.5) * b + (y - 0.5) * a),
                511. + 238. * ((x - 0.5) * a - (y - 0.5) * b) * split - 113. * z,
            ]
        };
        p.line(proj(0., 0., 0.), proj(1., 0., 0.), M, 2.);
        p.line(proj(0., 0., 0.), proj(0., 0., 2.), M, 2.);
        p.label(
            proj(1., 0., 0.)[0] + 55.,
            proj(1., 0., 0.)[1] + 63.,
            M,
            "time",
        );
        if split > 0. {
            p.line(proj(0., 0., 0.), proj(0., 1., 0.), M, 2.);
            let e = proj(0., 1., 0.);
            p.label(e[0], e[1] - 35., M, "Hz")
        }
        for k in 0..3 {
            let y = HZ[k] * 0.1 * split;
            let c = COL[k];
            let g = |v: f64| proj(v, y, (1. - split) * sound(v) + split * tone(k, v));
            if k == 0 || split > 0. {
                p.line(proj(0., y, 0.), proj(1., y, 0.), D, 2.);
                p.curve(850, alpha(c, 1. - 0.85 * extract), 3., g);
                p.pen(g((t / 6.).fract()), c)
            }
            if extract > 0. {
                let u = proj(0.5, y, 0.);
                let end = proj(0.5, y, AMP[k] * extract);
                p.line(u, end, c, 7.);
                p.dot(end, 7., c);
                p.label(
                    end[0],
                    end[1] - 36.,
                    c,
                    &format!("{} Hz    {:0.1}", HZ[k], AMP[k]),
                )
            }
        }
    } else {
        p.math("$F(xi) = ∫_0^1 f(t) e^(-i 2 pi xi t) d t");
        let xi = if t < 52. {
            2. * s((t - 37.5) / 13.)
        } else if t < 60. {
            2.
        } else if t < 67.5 {
            2. + 3. * s((t - 60.) / 5.)
        } else {
            5. + 4. * s((t - 67.5) / 5.)
        };
        let z = wind(xi);
        let u = (t / 5.).fract();
        p.axis(84., 331., 640., 116.);
        let g = |v: f64| [84. + 640. * v, 331. - 58. * sound(v)];
        p.curve(620, B, 3., g);
        p.pen(g(u), G);
        p.label(400., 209., W, "Time window    0 – 1 s");
        p.txt(1135., 205., 21., V, "$e^(-i 2 pi xi t)", 300.);
        let f = |z: C| [1140. + 135. * z.re, 478. - 135. * z.im];
        p.axis(859., 478., 560., 258.);
        p.line([1140., 216.], [1140., 739.], D, 2.);
        p.ring([1140., 478.], 135., D);
        let rot = |v: f64| C::cis(-TAU * xi * v);
        p.curve(1550, A, 2., |v| f(rot(v).scale(sound(v))));
        p.line(f(rot(0.).scale(0.)), f(rot(u)), V, 3.);
        p.pen(f(rot(u).scale(sound(u))), G);
        p.lead(f(z), 1410., 241., "Time mean", R, t - 37.5);
        p.pen(f(z), R);
        p.label(
            1140.,
            762.,
            W,
            &format!("F   =   {:+0.4}   {:+0.4} i", z.re, z.im),
        );
        static SPEC: OnceLock<Vec<P>> = OnceLock::new();
        p.axis(84., 697., 640., 77.);
        p.poly(
            SPEC.get_or_init(|| {
                pts(420, |v| {
                    [84. + 640. * v, 697. - 303. * wind(v * 11.).magnitude()]
                })
            })
            .clone(),
            G,
            3.,
        );
        let x = 84. + 640. * xi / 11.;
        p.line([x, 697.], [x, 697. - 303. * z.magnitude()], R, 3.);
        p.pen([x, 697. - 303. * z.magnitude()], R);
        p.label(385., 501., G, &format!("|F|       ξ = {xi:0.3} Hz"));
        p.label(385., 751., M, "Two-sided magnitude   /   positive half")
    }
}
fn tent(x: f64) -> f64 {
    if x < 0. {
        sat(1. + x * 2.)
    } else {
        sat(1. - x)
    }
}
fn area(x: f64) -> f64 {
    let primitive = |v: f64| {
        if v < 0. {
            (v + 0.5).max(0.).powi(2)
        } else {
            0.75 - 0.5 * (1. - v).max(0.).powi(2)
        }
    };
    primitive(x + 1.) - primitive(x - 1.)
}
fn conv(p: &mut Page, t: f64) {
    p.math(if t < 52.5 {
        "$(f ∗ g)(t) = ∫_(-∞)^∞ f(tau) g(t - tau) d tau"
    } else {
        "$F(f ∗ g) = F(f) F(g)"
    });
    let shift = if t < 15. {
        0.
    } else if t < 22.5 {
        -2. * s((t - 15.) / 7.5)
    } else {
        4.5 * s((t - 22.5) / 30.) - 2.
    };
    let flip = 1. - 2. * s((t - 7.5) / 6.);
    let l = |x: f64| 535. + 131. * x;
    for y in [355., 543., 740.] {
        p.axis(88., y, 894., 52.);
        p.line([535., y - 122.], [535., y + 12.], D, 1.5)
    }
    p.poly(
        vec![
            [88., 355.],
            [l(-1.), 355.],
            [l(-1.), 234.],
            [l(1.), 234.],
            [l(1.), 355.],
            [982., 355.],
        ],
        B,
        3.,
    );
    p.curve(360, M, 1.6, |u| {
        [l(6. * u - 3.), 355. - 121. * tent(6. * u - 3.)]
    });
    p.curve(360, A, 4., |u| {
        [
            l(shift + flip * (1.5 * u - 0.5)),
            355. - 121. * tent(1.5 * u - 0.5),
        ]
    });
    p.label(1250., 251., B, "Pulse    f");
    p.label(
        1250.,
        307.,
        A,
        if t < 7.5 {
            "Tent    g"
        } else {
            "Reflected tent"
        },
    );
    p.label(1250., 376., W, &format!("Shift    {shift:+0.3}"));
    if t >= 22.5 {
        let g = |u: f64| [l(2. * u - 1.), 543. - 122. * tent(shift - 2. * u + 1.)];
        for i in 0..300 {
            let a = g(i as f64 / 300.);
            p.line(a, [a[0], 543.], alpha(V, 0.53), 1.4)
        }
        p.curve(300, V, 3., g);
        let f = |x: f64| [l(x), 740. - 173. * area(x)];
        p.curve(540, G, 4., |v| f(-2. + (shift + 2.) * v));
        p.pen(f(shift), G);
        p.lead(
            [
                l(shift.clamp(-1., 1.)),
                543. - 60. * tent(shift - shift.clamp(-1., 1.)),
            ],
            1230.,
            473.,
            &format!("Area     {:0.4}", area(shift)),
            V,
            t - 22.5,
        )
    }
    if t > 52.5 {
        let u = (t - 52.5) / 7.5;
        let mag = |v: f64| {
            let mut z = C { re: 0., im: 0. };
            for i in 0..300 {
                let x = i as f64 / 200. - 0.5;
                z = z + C::cis(-TAU * v * x).scale(tent(x) / 200.)
            }
            let a = if v == 0. {
                2.
            } else {
                (TAU * v).sin().abs() / (PI * v)
            };
            [a, z.magnitude(), a * z.magnitude()]
        };
        for k in 0..3 {
            let g = |v: f64| [1060. + 450. * v, 737. - 84. * mag(2. * v)[k]];
            p.curve(250, COL[k], 2.5, g);
            p.pen(g(u), COL[k])
        }
        p.label(1285., 769., G, "Product of magnitudes")
    }
}
