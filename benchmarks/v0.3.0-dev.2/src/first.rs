fn rotate(p: &mut Page, t: f64) {
    let phase = |v: f64| {
        TAU / 8. * (v - 3. - 2. * (v - 40.).max(0.) + 3. * (v - 47.).max(0.) + (v - 53.).max(0.))
            + PI * 0.5 * s(v - 54.)
    };
    let h = phase(t);
    let r = 228. * s(t / 3.);
    let o = [350., 477.];
    let a = [350. + r * h.cos(), 477. - r * h.sin()];
    let z = s((t - 4.) / 4.);
    if t < 6. {
        let fade = s(t) * s(6. - t);
        p.txt(1060., 344., 60., alpha(W, fade), "Fourier's Magic", 785.);
        p.txt(
            1060.,
            420.,
            31.,
            alpha(A, fade),
            "How can circles draw the world?",
            805.,
        );
        p.txt(
            1060.,
            547.,
            25.,
            alpha(M, fade),
            "From Rotating Circles to the Heat Equation",
            802.,
        );
    } else {
        p.txt(
            643.,
            141.,
            39.,
            G,
            if t < 33. { "$z =" } else { "$e^(i theta) =" },
            200.,
        );
        p.txt(818., 141., 39., B, "$cos theta", 180.);
        p.txt(1000., 141., 39., A, "$+ i sin theta", 210.)
    }
    p.ring(o, r, B);
    for i in -2..=2 {
        let d = i as f64 * 114.;
        let c = alpha(D, z);
        p.line([350. + d, 211.], [350. + d, 742.], c, 2.);
        p.line([82., 477. + d], [620., 477. + d], c, 2.)
    }
    p.line(o, a, G, 4.);
    let u = s((t - 6.) / 2.) * s((17. - t) / 2.);
    if u > 0. {
        p.lead(a, 1010., 373., "Unit radius", G, u);
        p.txt(
            1050.,
            477.,
            34.,
            alpha(B, u),
            &format!("Real     {:+0.3}", h.cos()),
            425.,
        );
        p.txt(
            1050.,
            563.,
            34.,
            alpha(A, u),
            &format!("Imaginary     {:+0.3}", h.sin()),
            425.,
        )
    }
    if t > 39. {
        p.txt(
            350.,
            152.,
            23.,
            G,
            if t < 40. {
                "× 1"
            } else if t < 47. {
                "× −1"
            } else if t < 53. {
                "× 2"
            } else {
                "× 3    /    phase +π/2"
            },
            350.,
        )
    }
    p.curve(90, G, 2., |q| {
        [
            350. + 52. * (h.rem_euclid(TAU) * q).cos(),
            477. - 52. * (h.rem_euclid(TAU) * q).sin(),
        ]
    });
    if t > 5. {
        p.label(350., 205., A, "Im");
        p.label(648., 477., B, "Re");
        p.label(
            350.,
            765.,
            G,
            &format!("Angle   {:0.2} rad", h.rem_euclid(TAU)),
        )
    }
    for (im, y, c) in [(false, 336., B), (true, 640., A)] {
        let b = if im { [350., a[1]] } else { [a[0], 477.] };
        p.line(a, b, alpha(c, z), 2.);
        p.dot(b, 6. * z, c);
        let u = s((t - if im { 24. } else { 17. }) / 3.);
        if u > 0. {
            let f = |v: f64| if im { phase(v).sin() } else { phase(v).cos() };
            p.axis(762., y, 740. * u, 118. * u);
            let g = |v: f64| [762. + 740. * v * u, y - 101. * f(t - 10. * (1. - v) * u)];
            p.curve(500, c, 3.5, g);
            p.pen(g(1.), c);
            p.label(
                1010.,
                y - 133.,
                c,
                &format!("{}    {:+0.3}", if im { "sin θ" } else { "cos θ" }, f(t)),
            )
        }
    }
    p.pen(a, G)
}
fn square(n: usize, x: f64) -> f64 {
    let mut a = x.sin();
    let mut b = (3. * x).sin();
    let c = 2. * (2. * x).cos();
    let mut y = 0.;
    for k in 0..n {
        y += a / (2 * k + 1) as f64;
        (a, b) = (b, c * b - a)
    }
    4. / PI * y
}
fn waves(p: &mut Page, t: f64) {
    let u = (t / 8.75).fract();
    let x = 194. + 1240. * u;
    if t < 35. {
        p.math("$s(x) = sin x + (sin(3x))/3 + (sin(5x))/5 + (sin(7x))/7");
        let mut sum = 688.;
        let m = 1 + (t / 6.).min(3.) as usize;
        for k in 0..m {
            let n = (2 * k + 1) as f64;
            let c = [B, A, V, R][k];
            let y = 260. + 96. * k as f64;
            p.axis(194., y, 1240., 42.);
            p.label(115., y, c, &format!("1 / {n}"));
            let f = |v: f64| (TAU * n * v).sin() / n;
            p.curve(800, c, 3., |v| [194. + 1240. * v, y - 41. * f(v)]);
            p.dot([x, y - 41. * f(u)], 6., c);
            let next = sum - 90. * f(u);
            p.line([1490., sum], [1490., next], c, 9.);
            sum = next;
        }
        p.line([x, 207.], [x, 780.], M, 1.5);
        p.axis(194., 688., 1240., 94.);
        p.label(115., 688., G, "SUM");
        p.curve(750, G, 4., |v| {
            [
                194. + 1240. * u * v,
                688. - 90. * square(m, TAU * u * v) * PI / 4.,
            ]
        });
        p.pen([x, sum], G)
    } else {
        p.math("$f(x) = 4/pi sum_(k=0)^oo (sin((2k+1)x))/(2k+1)");
        let v = (t - 35.) / 35. * 9.;
        let n = [1, 2, 3, 5, 10, 20, 50, 100, 500][(v as usize).min(8)];
        let err = (1.
            - 8. / PI.powi(2)
                * (0..n)
                    .map(|k| 1. / ((2 * k + 1) as f64).powi(2))
                    .sum::<f64>())
        .sqrt();
        p.label(305., 242., A, &format!("Terms    {n}"));
        p.label(1310., 242., G, &format!("RMS error    {err:0.5}"));
        p.axis(120., 524., 1360., 240.);
        for i in 0..100 {
            let a = i as f64;
            let y = if i < 50 { 694. } else { 354. };
            p.line([120. + 13.6 * a, y], [128. + 13.6 * a, y], M, 2.)
        }
        let g = |v: f64| [120. + 1360. * v, 524. - 170. * square(n, TAU * (v - 0.5))];
        p.curve(2400 + n * 10, A, 3., g);
        p.pen(g(v.fract()), G);
        for (i, center) in [0.0, PI * 0.5].into_iter().enumerate() {
            let cx = 576. + 432. * i as f64;
            let cy = 237.;
            p.line([cx - 93., cy], [cx + 93., cy], D, 1.5);
            p.curve(401, B, 2., |a| {
                [
                    cx + 186. * (a - 0.5),
                    cy - 29. * square(n, center + (a - 0.5) * 0.25),
                ]
            });
        }
        p.line([800., 290.], [800., 758.], D, 2.)
    }
}
fn gibbs(p: &mut Page, t: f64) {
    let v = t / 50. * 7.;
    let k = (v as usize).min(6);
    let ns = [5, 10, 20, 50, 100, 500, 1000];
    let n = ns[k];
    let d = PI / (2. * n as f64);
    let peak = square(n, d);
    let span = if k == 0 {
        PI * 0.88 * (1. - s(v)) + 3. * d * s(v)
    } else {
        3. * d * (1. + (n as f64 / ns[k - 1] as f64 - 1.) * (1. - s(v.fract())))
    };
    p.math("$x_1 = pi/(2 N) quad (S_N(x_1)-1)/2 arrow.r 8.949 %");
    let f = |x: f64| [480. + 500. * x / span, 507. - 191. * square(n, x)];
    p.axis(80., 507., 940., 260.);
    p.poly(
        vec![[80., 698.], [480., 698.], [480., 316.], [1020., 316.]],
        M,
        2.,
    );
    for i in 0..410 {
        let x = i as f64 / 410. * span;
        let a = f(x);
        if a[1] < 316. {
            p.line(a, [a[0], 316.], alpha(R, 0.65), 1.5)
        }
    }
    p.curve(1600, A, 3., |u| f((1.88 * u - 0.8) * span));
    p.lead(f(d), 858., 213., &format!("Peak   {peak:0.6}"), G, v * 3.);
    p.line([480., 407.], [f(d)[0], 407.], G, 3.);
    p.label(830., 444., G, &format!("Width   {d:0.6}"));
    p.label(1290., 230., W, "FULL PERIOD");
    p.curve(2500, B, 2., |u| {
        [1080. + 420. * u, 390. - 90. * square(n, TAU * (u - 0.5))]
    });
    let w = 210. * span / PI;
    p.poly(
        vec![
            [1290. - 0.8 * w, 267.],
            [1290. + 1.08 * w, 267.],
            [1290. + 1.08 * w, 511.],
            [1290. - 0.8 * w, 511.],
            [1290. - 0.8 * w, 267.],
        ],
        G,
        2.,
    );
    p.label(1290., 575., W, &format!("N   =   {n}"));
    p.label(
        1290.,
        635.,
        R,
        &format!("Excess   {:0.5}%", 50. * (peak - 1.)),
    );
    p.label(1290., 695., M, "Jump height   =   2");
    let a = f(span * v.fract());
    p.pen(a, V);
    p.label(
        290.,
        760.,
        V,
        &format!("Local error   {:0.4}", ((507. - a[1]) / 191. - 1.).abs()),
    )
}
