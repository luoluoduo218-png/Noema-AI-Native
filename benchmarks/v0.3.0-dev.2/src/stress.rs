fn stress(p: &mut Page, id: &str, q: f64) {
    let n = id[1..].parse::<usize>().unwrap();
    match &id[..1] {
        "A" => draw(p, q, n),
        "B" => p.curve(n - 1, A, 3., |v| {
            [
                90. + 1420. * v,
                450. + 220. * (v * TAU * 6. + q * TAU).sin()
                    + 87. * (v * TAU * 13. - q * TAU).cos(),
            ]
        }),
        "C" => surface(p, n, &plate(n, 3. * q), q * TAU, 1., false, true),
        "D" => {
            p.cloud = Some(
                PointBatch::new(
                    1.5,
                    (0..n)
                        .map(|i| {
                            let r = 365. * ((i + 1) as f64 / n as f64).sqrt();
                            let (s, c) =
                                (i as f64 * 2.399963 + TAU * q * (1. + r / 365.)).sin_cos();
                            ([800. + r * c, 450. + r * s], COL[i % 3])
                        })
                        .collect(),
                )
                .unwrap(),
            )
        }
        "E" if n >= 2 => {
            let revised = n == 3;
            let split = s(q * 5.);
            let expand = s((q - 0.2) * 5.);
            let merge = s((q - 0.4) * 5.);
            let matrix = s((q - 0.6) * 5.);
            let swap = s((q - 0.8) * 5.);
            for i in 0..9 {
                let n = i + 1;
                let x = 295. + (i % 3) as f64 * 500.;
                let y = 154. + (i / 3) as f64 * 291.;
                let c = COL[i % 3];
                let term = format!("$c_{n}");
                let angle = format!("$e^(i {n} theta)");
                let dy = 52. * (split - merge);
                let a = if revised {
                    1. - matrix
                } else {
                    1. - s((q - 0.6) * 10.)
                };
                let matrix = if revised {
                    matrix
                } else {
                    s((matrix - 0.5) * 2.)
                };
                let y = y - if revised { 80. * matrix } else { 0. };
                p.txt(
                    x - 58. - 98. * expand,
                    y - dy,
                    34.,
                    alpha(c, a),
                    &term,
                    100.,
                );
                p.txt(
                    x + 52.,
                    y + dy,
                    34.,
                    alpha(
                        W,
                        a * if revised {
                            1. - s(expand * 2.)
                        } else {
                            1. - expand
                        },
                    ),
                    &angle,
                    188.,
                );
                p.txt(
                    x + 53.,
                    y + dy,
                    28.,
                    alpha(W, a * if revised { s(2. * expand - 1.) } else { expand }),
                    &format!("$ (cos({n} theta) + i sin({n} theta))"),
                    304.,
                );
                p.txt(
                    x,
                    y + if revised { 145. - 65. * matrix } else { 0. },
                    34.,
                    alpha(c, matrix),
                    "$mat(quad quad,quad quad;quad quad,quad quad)",
                    255.,
                );
                for k in 0..4 {
                    let xx = x + 58. * (2. * (k % 2) as f64 - 1.);
                    let yy = y
                        + if revised { 145. - 65. * matrix } else { 0. }
                        + 24. * (2. * (k / 2) as f64 - 1.);
                    let v = if k == 0 || k == 3 {
                        format!("$a_{n}")
                    } else if k == 1 {
                        format!("$-b_{n}")
                    } else {
                        format!("$b_{n}")
                    };
                    p.txt(xx, yy, 25., alpha(c, matrix), &v, 68.);
                }
                p.txt(
                    x,
                    y + if revised { 173. } else { 93. },
                    23.,
                    alpha(V, swap),
                    &format!("$a_{n}^2+b_{n}^2=abs(c_{n})^2"),
                    349.,
                );
            }
        }
        "E" => {
            let u = s(q * 2.);
            let v = s(q * 2. - 1.);
            for i in 0..12 {
                let x = 190. + 405. * (i % 4) as f64;
                let y = 170. + 268. * (i / 4) as f64;
                let n = i + 1;
                let d = 65. * (u - v);
                let c = COL[i % 3];
                p.txt(
                    x - d,
                    y - 45. * u,
                    34.,
                    c,
                    &format!("$c_{n} e^(i {n} theta)"),
                    224.,
                );
                p.txt(
                    x + d,
                    y + 58. * u,
                    31.,
                    alpha(W, u - v),
                    &format!("$a_{n} + i b_{n}"),
                    198.,
                );
                p.txt(
                    x,
                    y + 60.,
                    31.,
                    alpha(c, v),
                    &format!("$mat({n},0;0,{n}^2)"),
                    250.,
                )
            }
        }
        "F" => picture(p, q, n),
        "G" => {
            let cols = (n as f64 * 1.85).sqrt().ceil() as usize;
            let rows = n.div_ceil(cols);
            for i in 0..n {
                let x = 50. + 1500. * ((i % cols) as f64 + 0.5) / cols as f64;
                let y = 40. + 810. * ((i / cols) as f64 + 0.5) / rows as f64;
                let (a, b) = (TAU * q + i as f64).sin_cos();
                p.lead(
                    [x + 27. * a, y + 17. + 10. * b],
                    x,
                    y - 19.,
                    &format!("{:03}", i + 1),
                    COL[i % 3],
                    1.,
                )
            }
        }
        _ => panic!(),
    }
}
