fn thermal(u: f64) -> Color {
    let q = sat(u) * 2.;
    let (a, b, f) = if q < 1. { (B, G, q) } else { (G, R, q - 1.) };
    let mut c = W;
    for i in 0..3 {
        c[i] = (a[i] as f64 * (1. - f) + b[i] as f64 * f) as u8
    }
    c
}
fn surface(p: &mut Page, n: usize, data: &[f64], turn: f64, rise: f64, moon: bool, test: bool) {
    let (a, b) = turn.sin_cos();
    let proj = |x: f64, y: f64, z: f64| {
        let front = x * a + y * b;
        [
            if moon || test { 800. } else { 550. } + 337. * (x * b - y * a),
            500. + front * (216. - 117. * rise) + rise * (75. - 294. * z),
            -front - 0.51 * z,
        ]
    };
    let mut vertices = Vec::with_capacity(n * n);
    let mut colors = Vec::with_capacity(n * n);
    for (i, &v) in data.iter().enumerate() {
        let x = 2. * (i % n) as f64 / (n - 1) as f64 - 1.;
        let y = 2. * (i / n) as f64 / (n - 1) as f64 - 1.;
        vertices.push(proj(x, y, v));
        let [r, g, b, _] = if moon {
            [
                (200. * v + 20.) as u8,
                (207. * v + 35.) as u8,
                (190. * v + 64.) as u8,
                255,
            ]
        } else {
            thermal(v)
        };
        colors.push([r, g, b])
    }
    p.add(Shape::lit_grid([n, n], vertices, colors).unwrap(), W);
    if !moon && !test {
        for (v, name) in [
            ([1., -1., 0.], "x"),
            ([-1., 1., 0.], "y"),
            ([-1., -1., 1.], "u"),
        ] {
            if name == "u" && rise < 0.65 {
                continue;
            }
            let [x, y, _] = proj(v[0], v[1], v[2]);
            let [a, b, _] = proj(-1., -1., 0.);
            p.line([a, b], [x, y], M, 1.5);
            p.label(x, y.clamp(220., 752.) + 16., W, name)
        }
    }
}
fn plate(n: usize, t: f64) -> Vec<f64> {
    let mut field = vec![0.; n * n];
    for (m, k, b) in [
        (1, 1, 0.74),
        (3, 1, 0.34),
        (1, 3, -0.13),
        (3, 3, -0.07),
        (2, 2, 0.13),
    ] {
        let mode = |j: u32| {
            (0..n)
                .map(|i| {
                    if i == n - 1 {
                        0.
                    } else {
                        (j as f64 * PI * i as f64 / (n - 1) as f64).sin()
                    }
                })
                .collect::<Vec<_>>()
        };
        let x = mode(m);
        let y = mode(k);
        let amp = b * heat_decay(m, k, 0.01, t);
        for (row, &v) in field.chunks_exact_mut(n).zip(&y) {
            for (a, &u) in row.iter_mut().zip(&x) {
                *a += amp * v * u
            }
        }
    }
    field
}
fn heat(p: &mut Page, t: f64, n: usize) {
    if t < 50.7 {
        p.math(if t < 16.9 {
            "$∂ u / ∂ t = alpha (∂^2 u)/(∂ x^2)"
        } else {
            "$u(x,t) = sum_(n=1)^oo b_n sin(n pi x) e^(-alpha pi^2 n^2 t)"
        });
        let tau = if t < 16.9 {
            0.8 * s(t / 16.9)
        } else {
            0.8 + 26. * ((t - 16.9) / 33.8).powi(3)
        };
        let mode = |k: u32, x: f64| {
            [0.68, 0.19, 0.13][(k / 2) as usize]
                * (PI * x * k as f64).sin()
                * heat_decay(k, 0, 0.01, tau)
        };
        let val = |x: f64| mode(1, x) + mode(3, x) + mode(5, x);
        let g = |x: f64| [110. + 940. * x, 618. - 406. * val(x)];
        p.axis(110., 618., 940., 45.);
        for i in 0..470 {
            let v = i as f64 / 470.;
            p.line([g(v)[0], 632.], [g(v)[0], 682.], thermal(val(v)), 2.3)
        }
        p.curve(600, W, 4., g);
        let x = (t / 11.).fract();
        p.line(g(x), [g(x)[0], 653.], M, 1.5);
        p.pen(g(x), thermal(val(x)));
        p.label(540., 742., G, &format!("t = {tau:0.3}     /     α = 0.01"));
        for i in 0..3 {
            let y = 322. + 163. * i as f64;
            let k = 1 + i as u32 * 2;
            p.axis(1140., y, 365., 41.);
            p.curve(240, COL[i], 3., |v| {
                [1140. + 365. * v, y - 102. * mode(k, v)]
            });
            p.label(
                1320.,
                y + 57.,
                COL[i],
                &format!("n = {k}     × {:0.4}", heat_decay(k, 0, 0.01, tau)),
            )
        }
        if t > 24. {
            p.lead([1018., 133.], 1315., 207., "Rate scales as n²", G, t - 24.)
        }
    } else {
        let q = (t - 50.7) / 59.3;
        let tau = 19. * q.powi(3);
        let field = plate(n, tau);
        let rise = s((t - 56.) / 12.);
        p.math(if t < 84. {
            "$∂ u / ∂ t = alpha ((∂^2 u)/(∂ x^2) + (∂^2 u)/(∂ y^2))"
        } else {
            "$b_(m n)(t) = b_(m n)(0) e^(-alpha pi^2 (m^2+n^2)t)"
        });
        surface(p, n, &field, q * 4.3 * rise, rise, false, false);
        let max = field.iter().copied().fold(0., f64::max);
        let mut colors = vec![];
        for (i, &u) in field.iter().enumerate() {
            let bin = |j: usize| (field[j] / max * 8.).floor();
            colors.push(if i > n && (bin(i) != bin(i - 1) || bin(i) != bin(i - n)) {
                [32, 52, 81, 255]
            } else {
                thermal(u)
            })
        }
        p.images.push((
            [1110., 258., 367., 367.],
            Image::rgba([n, n], colors).unwrap(),
        ));
        p.label(1294., 215., M, "Cold edges    /    u = 0");
        p.label(1294., 671., G, &format!("Peak   {max:0.5}"));
        p.label(1294., 730., W, &format!("t   {tau:0.4}"));
        for (i, x) in [n / 4, n / 2].into_iter().enumerate() {
            p.dot([1110. + 367. * x as f64 / (n - 1) as f64, 442.], 5., W);
            p.label(
                356. + 385. * i as f64,
                774.,
                A,
                &format!(
                    "x = {:0.2}    u = {:0.4}",
                    x as f64 / (n - 1) as f64,
                    field[n / 2 * n + x]
                ),
            )
        }
    }
}
