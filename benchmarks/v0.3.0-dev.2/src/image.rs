struct Sky {
    a: Vec<f64>,
    b: Vec<f64>,
    h: Vec<C>,
    g: Vec<C>,
    r: Vec<f64>,
    inv: Fft2Plan,
    mag: Vec<Color>,
    phase: Vec<Color>,
}
fn gray(v: f64) -> Color {
    let x = (255. * sat(v)) as u8;
    [x, x, x, 255]
}
fn sky(n: usize) -> &'static Sky {
    static SKY: OnceLock<Sky> = OnceLock::new();
    SKY.get_or_init(|| {
        let a: Vec<_> = std::fs::read(format!("moon{n}.bin"))
            .unwrap()
            .chunks_exact(8)
            .map(|s| f64::from_le_bytes(s.try_into().unwrap()))
            .collect();
        let b: Vec<_> = (0..n * n)
            .map(|i| {
                let x = (i % n) as f64 / n as f64 - 0.5;
                let y = (i / n) as f64 / n as f64 - 0.5;
                let d = x.hypot(y);
                if d < 0.39 && d > 0.12 && ((y.atan2(x) * 6. + d * 10.).cos() > 0.15) {
                    0.93
                } else {
                    0.12
                }
            })
            .collect();
        let spec = |a: &[f64]| {
            let mut z: Vec<_> = a.iter().map(|&re| C { re, im: 0. }).collect();
            fft2(&mut z, n, false).unwrap();
            z
        };
        let h = spec(&a);
        let g = spec(&b);
        let r = (0..n * n)
            .map(|i| (frequency(i % n, n) as f64).hypot(frequency(i / n, n) as f64))
            .collect();
        let mut mag = vec![];
        let mut phase = vec![];
        for i in 0..n * n {
            let z = h[i ^ (n * n / 2 + n / 2)];
            mag.push(gray(z.magnitude().ln_1p() / 7.));
            let c = z.phase();
            phase.push([
                (126. + 110. * c.cos()) as u8,
                (126. + 110. * (c + 2.1).cos()) as u8,
                (126. + 110. * (c - 2.1).cos()) as u8,
                255,
            ])
        }
        Sky {
            a,
            b,
            h,
            g,
            r,
            inv: Fft2Plan::new([n, n], true).unwrap(),
            mag,
            phase,
        }
    })
}
fn picture(p: &mut Page, t: f64, n: usize) {
    let d = sky(n);
    let test = t <= 1. && std::env::args().nth(1).unwrap().starts_with('F');
    let u = t / 85. * 12.;
    let img = |p: &mut Page, x: f64, y: f64, w: f64, a: Vec<Color>| {
        p.images
            .push(([x, y, w, w], Image::rgba([n, n], a).unwrap()))
    };
    let mono = |a: &[f64]| a.iter().map(|&v| gray(v)).collect::<Vec<_>>();
    if !test && u < 2. {
        p.math("$z = f(x,y)");
        if u < 0.75 {
            let w = 556. - 80. * s(u);
            img(p, 800. - w / 2., 490. - w / 2., w, mono(&d.a));
            let x = (u * n as f64) as usize;
            let y = n / 3;
            p.lead(
                [800. + (u - 0.5) * w, 490. - w / 6.],
                1280.,
                362.,
                &format!("Light    {:0.3}", d.a[n * y + x]),
                G,
                t,
            )
        } else {
            let a: Vec<_> = (0..128 * 128)
                .map(|i| d.a[(i / 128) * 4 * n + i % 128 * 4])
                .collect();
            surface(p, 128, &a, (u - 0.75) * 1.25, s(u - 0.75), true, false)
        }
        return;
    }
    p.math("$F(u,v) = ∬ f(x,y) e^(-i 2 pi (u x + v y)) d x d y");
    if !test && u < 5. {
        let theta = PI / 2. * s((u - 2.) * 0.94) + 0.78 * s(u - 3.);
        for k in 0..3 {
            let mut colors = Vec::with_capacity(n * n);
            for i in 0..n * n {
                let x = (i % n) as f64 / n as f64;
                let y = (i / n) as f64 / n as f64;
                let a =
                    ((x * theta.sin() + y * theta.cos()) * TAU * (4. + 4. * s(u - 3.)) + t).cos();
                let b = (TAU * (3. * x - 6. * y) - t).cos();
                colors.push(gray(
                    0.5 + 0.48
                        * match k {
                            0 => a,
                            1 => b,
                            _ => (a + s(u - 4.) * b) / (1. + s(u - 4.)),
                        },
                ))
            }
            let x = 91. + 490. * k as f64;
            img(p, x, 252., 438., colors);
            p.label(
                x + 219.,
                743.,
                COL[k],
                ["Basis A", "Basis B", "Weighted sum"][k],
            )
        }
        return;
    }
    let radius = if test {
        n as f64 * (0.01 + 0.68 * t)
    } else if u < 7. {
        1. + 364. * ((u - 5.) / 2.).powi(3)
    } else if u < 8. {
        6. + 11. * s(u - 7.)
    } else if u < 9. {
        17. + 32. * s(u - 8.)
    } else {
        50. + 43. * ((u - 9.) * TAU).sin()
    };
    let hp = (8.0..9.0).contains(&u) && !test;
    let swap = u >= 10. && u < 11. && !test;
    let pair = u >= 11. && !test;
    let k = 3 + ((u - 11.) * 10.) as usize;
    let mut z = d.h.clone();
    for (i, c) in z.iter_mut().enumerate() {
        if swap {
            let (mag, phase) = if u > 10.5 {
                (d.g[i], d.h[i])
            } else {
                (d.h[i], d.g[i])
            };
            *c = C::cis(phase.phase()).scale(mag.magnitude())
        } else if if pair {
            i != k + 4 * n && i != n * n - 4 * n - k
        } else {
            (d.r[i] > radius) != hp
        } {
            *c = c.scale(0.)
        }
    }
    d.inv.apply(&mut z).unwrap();
    let gain = if pair {
        0.48 / z.iter().map(|a| a.re.abs()).fold(1e-10, f64::max)
    } else if hp {
        2.
    } else {
        1.
    };
    let out = z
        .iter()
        .map(|v| gray(v.re * gain + if hp || pair { 0.5 } else { 0. }))
        .collect();
    if test {
        img(p, 400., 50., 800., out);
        return;
    }
    let err = (z
        .iter()
        .zip(&d.a)
        .map(|(c, v)| (c.re - v).powi(2))
        .sum::<f64>()
        / (n * n) as f64)
        .sqrt();
    img(p, 67., 265., 392., mono(&d.a));
    img(p, 527., 217., 265., d.mag.clone());
    img(
        p,
        527.,
        502.,
        265.,
        if swap { mono(&d.b) } else { d.phase.clone() },
    );
    img(p, 945., 229., 488., out);
    p.label(263., 712., M, "Original    /    512 × 512");
    p.label(866., 334., A, "log |F|");
    p.label(866., 631., V, if swap { "Donor" } else { "Phase" });
    if pair {
        for sign in [-1., 1.] {
            p.dot(
                [659.5 + sign * k as f64 * 0.518, 349.5 + sign * 2.07],
                2.,
                G,
            )
        }
    } else if !swap {
        p.ring([659.5, 349.5], radius.min(255.) * 0.518, G)
    }
    p.txt(
        1210.,
        758.,
        22.,
        G,
        &format!(
            "{}     /     RMS {:0.5}",
            if swap {
                if u > 10.5 {
                    "B magnitude  ×  A phase".into()
                } else {
                    "A magnitude  ×  B phase".into()
                }
            } else if pair {
                format!("± ({k}, 4)    normalized")
            } else {
                format!(
                    "{}   r = {:0.1}",
                    if hp { "High pass  ×2" } else { "Low pass" },
                    radius
                )
            },
            err
        ),
        610.,
    )
}
