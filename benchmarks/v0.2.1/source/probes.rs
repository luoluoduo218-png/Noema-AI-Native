fn probes(m: &Model) {
    let mut out = std::fs::File::create("data/probes.csv").unwrap();
    writeln!(out, "measure,x,value").unwrap();
    let mut emit = |name: &str, x: f64, v: f64| writeln!(out, "{name},{x},{v:.16e}").unwrap();
    for n in [5, 10, 20, 50, 100, 500, 1000] {
        emit("peak", n as f64, square(n, PI / (2 * n) as f64));
    }
    for n in [1, 3, 5, 10, 25, 50, 100, 250, 500, 1000] {
        emit(
            "whale_rms",
            n as f64,
            m.coef[n + 1..]
                .iter()
                .map(|(_, z)| z.magnitude().powi(2))
                .sum::<f64>()
                .sqrt(),
        );
        let tip = chain(&m.coef[..=n], 0.314)[n];
        emit("tip_x", n as f64, tip.re);
        emit("tip_y", n as f64, tip.im)
    }
    for i in 0..21 {
        let t = i as f64 / 5.;
        let c = C::cis(t);
        emit("real", t, c.re);
        emit("imag", t, c.im);
        emit("wave", t, square(5, t));
        emit("heat", t, temp(0.25, 0.25, t));
        emit("edge", t, temp(1., 0.25, t));
        emit("decay", t, heat_decay(3, 1, 0.04, t));
        let x = t - 1.;
        let v = (0..512)
            .map(|j| {
                let a = x + 1. - (j as f64 + 0.5) / 256.;
                if a < 0. {
                    0.
                } else if a < 0.5 {
                    2. * a
                } else {
                    ((2. - a) / 1.5).max(0.)
                }
            })
            .sum::<f64>()
            / 256.;
        emit("area", x, v);
        let w = (0..2048)
            .map(|j| {
                let x = j as f64 / 2048.;
                C::cis(-TAU * (i as f64) * x).scale(sig(x))
            })
            .reduce(|a, b| a + b)
            .unwrap()
            .scale(1. / 2048.);
        emit("spectrum_re", i as f64, w.re);
        emit("spectrum_im", i as f64, w.im)
    }
    let mut p = image(512, "lake");
    fft2(&mut p, 512, true).unwrap();
    for (i, z) in p.iter().enumerate() {
        emit("inverse", i as f64, z.re);
    }
}
