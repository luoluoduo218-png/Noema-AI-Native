type Model = (Vec<C>, Vec<(i64, C)>);
fn outlines() -> &'static Vec<Model> {
    static DATA: OnceLock<Vec<Model>> = OnceLock::new();
    DATA.get_or_init(|| {
        (0..6)
            .map(|i| {
                let path: Vec<C> = if i == 5 {
                    include_str!("../outline.txt")
                        .lines()
                        .map(|l| {
                            let mut a = l.split_whitespace().map(|x| x.parse().unwrap());
                            C {
                                re: a.next().unwrap(),
                                im: a.next().unwrap(),
                            }
                        })
                        .collect()
                } else {
                    (0..=2048)
                        .map(|j| {
                            let h = j as f64 * TAU / 2048.;
                            let (a, b) = h.sin_cos();
                            match i {
                                0 => C::cis(h).scale(235.),
                                1 => C {
                                    re: b * 366.,
                                    im: a * 193.,
                                },
                                2 => C {
                                    re: 272. * a.powi(3),
                                    im: 16.
                                        * (13. * b
                                            - 5. * (2. * h).cos()
                                            - 2. * (3. * h).cos()
                                            - (4. * h).cos())
                                        + 35.,
                                },
                                3 => {
                                    C::cis(h + PI / 2.).scale(if j % 2 == 0 { 255. } else { 115. })
                                }
                                _ => {
                                    let r =
                                        118. * (1.1 - 0.7 * (4. * h).cos() + 0.23 * (6. * h).cos());
                                    C {
                                        re: 1.6 * r * b,
                                        im: r * a,
                                    }
                                }
                            }
                        })
                        .collect()
                };
                let mut path = path;
                if i == 3 {
                    path = (0..=10)
                        .map(|j| {
                            C::cis(PI / 2. + PI * j as f64 / 5.).scale(if j % 2 == 0 {
                                255.
                            } else {
                                115.
                            })
                        })
                        .collect()
                }
                let a = if i == 1 {
                    path[..2048].to_vec()
                } else {
                    arclength(&path, 8192).unwrap()
                };
                let h = harmonics(a.clone()).unwrap();
                (a, h)
            })
            .collect()
    })
}
fn draw(p: &mut Page, t: f64, stress: usize) {
    let test = stress > 0;
    let i = if test {
        5
    } else {
        ((t / 8.57) as usize).min(5)
    };
    let (a, h) = &outlines()[i];
    let v = ((t - 42.85) / 6.).max(0.);
    let n = if test {
        stress
    } else if i < 5 {
        [1, 2, 8, 31, 80][i]
    } else {
        [1, 3, 5, 10, 25, 50, 100, 250, 500, 1000][(v as usize).min(9)]
    };
    let u = if test {
        t
    } else if i < 5 {
        (t / 8.57).fract()
    } else if v < 9. {
        v.fract()
    } else {
        sat((t - 96.85) / 21.)
    };
    let coef = &h[..=n];
    let chain = chain(coef, u);
    let tip = *chain.last().unwrap();
    let z = if test {
        0.
    } else {
        s((t - 98.) / 6.) * s((113. - t) / 6.)
    };
    let zoom = 4500_f64.powf(z);
    let f = |x: C| {
        [
            660. + zoom * (x.re - tip.re) + (1. - z) * tip.re,
            490. - zoom * (x.im - tip.im) - (1. - z) * tip.im,
        ]
    };
    let fade = 1. - s((t - 115.) / 3.);
    let stroke = |p: &mut Page, data: &[C], c: Color, w: f64| {
        let mut line = vec![];
        for &x in data {
            let b = f(x);
            if b[0] > 15. && b[0] < 1210. && b[1] > 189. && b[1] < 790. {
                line.push(b)
            } else if line.len() > 1 {
                p.poly(std::mem::take(&mut line), c, w)
            } else {
                line.clear()
            }
        }
        if line.len() > 1 {
            p.poly(line, c, w)
        }
    };
    if !test {
        stroke(p, a, alpha(M, 0.31 * fade), 2.)
    }
    for (j, pair) in chain.windows(2).enumerate() {
        let b = f(pair[0]);
        let r = coef[j + 1].1.magnitude() * zoom;
        if test
            || r > 0.46 && b[0] + r > 0. && b[0] - r < 1210. && b[1] + r > 185. && b[1] - r < 796.
        {
            let c = if coef[j + 1].0 > 0 { B } else { V };
            p.ring(b, r, alpha(c, 0.48 * fade));
            p.line(b, f(pair[1]), alpha(G, 0.82 * fade), 1.4)
        }
    }
    if test {
        return;
    }
    if i == 5 && v >= 1. && v < 10. {
        let prev = [1, 3, 5, 10, 25, 50, 100, 250, 500][(v as usize - 1).min(8)];
        let mut prior = vec![C { re: 0., im: 0. }; a.len()];
        for &(k, c) in &h[..=prev] {
            prior[k.rem_euclid(a.len() as i64) as usize] = c.scale(a.len() as f64)
        }
        fft(&mut prior, true).unwrap();
        stroke(p, &prior, alpha(A, 0.46 * (1. - s(u * 2.))), 2.2)
    }
    let mut trace = vec![C { re: 0., im: 0. }; a.len()];
    for &(k, c) in coef {
        trace[k.rem_euclid(a.len() as i64) as usize] = c.scale(a.len() as f64)
    }
    fft(&mut trace, true).unwrap();
    trace.truncate((u * a.len() as f64) as usize + 1);
    trace.push(tip);
    stroke(p, &trace, A, 3.7);
    if fade > 0. {
        p.pen(f(tip), G)
    }
    if fade == 0. {
        return;
    }
    for rect in [
        [0., 0., 1600., 188.],
        [0., 795., 1600., 105.],
        [1212., 188., 388., 610.],
    ] {
        p.add(Shape::Rect { rect, radius: 0. }, BG)
    }
    p.math(if t < 43. {
        "$z(t) = x(t) + i y(t)"
    } else if t < 60. {
        "$c_n = ∫_0^1 z(t) e^(-i 2 pi n t) d t"
    } else {
        "$z(t) ≈ sum_n c_n e^(i 2 pi n t)"
    });
    p.label(
        1375.,
        238.,
        G,
        &format!("{n}  {}", if n == 1 { "CIRCLE" } else { "CIRCLES" }),
    );
    let rms = h[n + 1..]
        .iter()
        .map(|v| v.1.magnitude().powi(2))
        .sum::<f64>()
        .sqrt();
    p.label(1375., 295., W, &format!("RMS   {rms:0.5}"));
    p.label(1375., 382., M, "n       radius       phase");
    for (j, (k, c)) in coef.iter().skip(1).take(5).enumerate() {
        p.label(
            1375.,
            433. + 46. * j as f64,
            if *k > 0 { B } else { V },
            &format!("{k:+}       {:0.2}       {:+0.2}", c.magnitude(), c.phase()),
        )
    }
    p.label(1375., 715., A, &format!("View   ×{zoom:0.1}"))
}
