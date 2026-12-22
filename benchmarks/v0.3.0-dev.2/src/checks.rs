#[test]
fn independent_probes() {
    use std::io::Write;
    let mut f = std::fs::File::create("reports/probes.txt").unwrap();
    for n in [5, 10, 20, 50, 100, 500, 1000] {
        let x = PI / (2. * n as f64);
        writeln!(f, "peak {n} {x} {}", square(n, x)).unwrap()
    }
    for hz in [2., 5., 9.] {
        let z = wind(hz);
        writeln!(f, "tone {hz} {} {}", z.re, z.im).unwrap()
    }
    for i in -20..=25 {
        let t = i as f64 / 10.;
        writeln!(f, "area {t} {}", area(t)).unwrap()
    }
    for t in [0., 0.5, 1., 3., 9., 19.] {
        let data = plate(128, t);
        let mut max: f64 = 0.;
        let mut min: f64 = 0.;
        let mut edge: f64 = 0.;
        let mut e = 0.;
        for (i, &v) in data.iter().enumerate() {
            if matches!(i % 128, 0 | 127) || matches!(i / 128, 0 | 127) {
                edge = edge.max(v.abs())
            }
            max = max.max(v);
            min = min.min(v);
            e += v * v
        }
        writeln!(
            f,
            "plate {t} {max} {min} {edge} {e} {}",
            data[128 * 39 + 53]
        )
        .unwrap()
    }
    let (z, h) = &outlines()[5];
    for (i, &a) in z.iter().enumerate() {
        writeln!(f, "sample {i} {} {}", a.re, a.im).unwrap()
    }
    for n in [1, 3, 5, 10, 25, 50, 100, 250, 500, 1000] {
        let v = chain(&h[..=n], 0.326);
        let a = v[n];
        let e = h[n + 1..]
            .iter()
            .map(|a| a.1.magnitude().powi(2))
            .sum::<f64>()
            .sqrt();
        writeln!(f, "whale {n} {} {} {e}", a.re, a.im).unwrap()
    }
    let d = sky(512);
    for r in [5., 30., 100., 365.] {
        let mut z = d.h.clone();
        for (i, c) in z.iter_mut().enumerate() {
            if d.r[i] > r {
                *c = c.scale(0.)
            }
        }
        d.inv.apply(&mut z).unwrap();
        let err = (z
            .iter()
            .zip(&d.a)
            .map(|(c, v)| (c.re - v).powi(2))
            .sum::<f64>()
            / 262144.)
            .sqrt();
        writeln!(
            f,
            "image {r} {err} {} {}",
            z[3000].re,
            z.iter().map(|c| c.im.abs()).fold(0., f64::max)
        )
        .unwrap()
    }
    for i in 0..32 {
        let x = TAU * i as f64 / 32.;
        let a = C::cis(x);
        writeln!(f, "turn {x} {} {}", a.re, a.im).unwrap()
    }
}
