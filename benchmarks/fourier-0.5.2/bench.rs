pub fn draw(f: &Frame<'_>, rgba: &mut [u8]) -> Result<Measurements, String> {
    let n = f.param("n")? as usize;
    let b = f.param("b")? as u8;
    let t = TAU * f.q;
    let l = f.resources(|_| {
        let ids: Vec<_> = (0..200).map(|i| format!("P{:03}", i)).collect();
        Labels::new(
            &ids.iter()
                .map(|x| (x.as_str(), x.as_str(), 19.))
                .collect::<Vec<_>>(),
            &[
                ("sum", "sum_(k=1)^N", 42.),
                ("x", "x_k", 42.),
                ("x2", "x_k^2", 42.),
                ("y", "y_k", 42.),
                ("plus", "+", 42.),
                ("eq", "=", 42.),
                ("m", "mat(a,b;c,d)", 48.),
                ("mt", "mat(a,c;b,d)", 48.),
                ("open", "(", 46.),
                ("close", ")", 46.),
            ],
        )
    })?;
    let img;
    let pts;
    let mut s = Canvas::with_labels(View::fit([0., 1600.], [0., 900.], 0.)?, l);
    match b {
        0 => {
            let mut p = [800., 450.];
            for i in 1..=n {
                let r = 230. / (i as f64).powf(1.1);
                let q = plus(p, rot(r, t * i as f64 + i as f64 * 2.4));
                ring(&mut s, p, r, a(B, 0.6), 1.);
                line(&mut s, p, q, G, 1.);
                p = q
            }
            dot(&mut s, p, 5., Y)
        }
        1 => curve(
            &mut s,
            n - 1,
            |u| {
                [
                    90. + 1420. * u,
                    450. + 240. * (37. * u + t).sin() * (7. * u - t).cos(),
                ]
            },
            G,
            3.,
        ),
        2 => {
            let mut v = vec![];
            let mut c = vec![];
            for j in 0..n {
                for i in 0..n {
                    let x = i as f64 / (n - 1) as f64 - 0.5;
                    let y = j as f64 / (n - 1) as f64 - 0.5;
                    let z = (12. * x + t).sin() * (10. * y - t).cos();
                    v.push([
                        800. + 800. * (x - y * 0.6),
                        450. + 340. * (x * 0.6 + y) - 130. * z,
                        300. * (x * 0.6 + y) + z * 250.,
                    ]);
                    c.push([(130. + 120. * z) as u8, 180, (140. - 110. * z) as u8])
                }
            }
            s.shape(Shape::lit_grid([n, n], v, c)?, W)
        }
        3 => {
            pts = PointBatch::new(
                1.6,
                (0..n)
                    .map(|i| {
                        let r = (i as f64 / n as f64).sqrt();
                        (
                            plus(
                                [800., 450.],
                                rot(395. * r, 2.39996 * i as f64 + t * (1. + r)),
                            ),
                            a(G, 0.65),
                        )
                    })
                    .collect(),
            )?;
            s.points(&pts)
        }
        4 => {
            let q = smooth((f.q - 0.2) * 2.);
            for i in 0..4 {
                let y = 140. + i as f64 * 190.;
                txt(&mut s, "open", 335., y, 1., W);
                txt(&mut s, "close", 725., y, 1., W);
                for (id, x) in [
                    ("sum", 250.),
                    ("x", 410.),
                    ("plus", 540.),
                    ("y", 650.),
                    ("eq", 800.),
                    ("sum", 940.),
                    ("x", 1080.),
                    ("plus", 1190.),
                    ("y", 1490.),
                ] {
                    let col = if id == "x" {
                        G
                    } else if id == "y" {
                        Y
                    } else {
                        W
                    };
                    let dx = if x > 900. { -90. * (1. - q) } else { 0. };
                    txt(
                        &mut s,
                        id,
                        x + dx,
                        y,
                        1.,
                        a(col, if id == "x" { 1. - q } else { 1. }),
                    );
                    if id == "x" {
                        txt(&mut s, "x2", x, y, 1., a(G, q))
                    }
                }
                txt(&mut s, "sum", 1295. - 90. * (1. - q), y, 1., W)
            }
            for (id, u) in [("m", 1. - q), ("mt", q)] {
                txt(&mut s, id, 100., 450. + 60. * t.cos(), 0.87, a(V, u))
            }
        }
        5 => {
            let mut x: Vec<_> = (0..n * n)
                .map(|i| {
                    [
                        0.5 + 0.4
                            * ((i % n) as f64 * 0.13 + t).sin()
                            * ((i / n) as f64 * 0.2 - t).cos(),
                        0.,
                    ]
                })
                .collect();
            fft2(&mut x, n, false);
            for (i, p) in x.iter_mut().enumerate() {
                if (i % n).min(n - i % n).max((i / n).min(n - i / n)) as f64
                    > n as f64 * (0.04 + 0.035 * t.cos())
                {
                    *p = [0.; 2]
                }
            }
            fft2(&mut x, n, true);
            img = Image::rgba(
                [n as _, n as _],
                x.into_iter().map(|p| gray(p[0])).collect(),
            )?;
            s.image([400., 50., 800., 800.], &img, Sampling::Bilinear)
        }
        _ => {
            let cols = (n as f64 * 2.).sqrt().ceil() as usize;
            for i in 0..n {
                let x = 40. + 1520. * (i % cols) as f64 / cols as f64;
                let y = 55. + 820. * (i / cols) as f64 / n.div_ceil(cols) as f64;
                let p = plus([x, y], rot(14., t + i as f64));
                line(&mut s, p, [x + 23., y - 15.], D, 1.);
                dot(&mut s, p, 4., Y);
                txt(&mut s, &format!("P{:03}", i), x + 30., y - 24., 0.91, W)
            }
        }
    }
    f.updated();
    s.render(f, rgba)?;
    Ok(f.measurements(|| Measurements::from([("n".into(), n as f64)])))
}
