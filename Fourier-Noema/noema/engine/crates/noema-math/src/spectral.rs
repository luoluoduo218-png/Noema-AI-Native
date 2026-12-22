//! Complex valued samples. Forward FFT is unscaled, inverse divides by N per axis.
use crate::Complex as C;
use std::f64::consts::{PI, TAU};
impl C {
    pub fn cis(t: f64) -> Self {
        Self {
            re: libm::cos(t),
            im: libm::sin(t),
        }
    }
    pub fn magnitude(self) -> f64 {
        libm::hypot(self.re, self.im)
    }
    pub fn phase(self) -> f64 {
        libm::atan2(self.im, self.re)
    }
    pub fn scale(self, s: f64) -> Self {
        Self {
            re: self.re * s,
            im: self.im * s,
        }
    }
}
impl std::ops::Add for C {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self {
            re: self.re + b.re,
            im: self.im + b.im,
        }
    }
}
impl std::ops::Mul for C {
    type Output = Self;
    fn mul(self, b: Self) -> Self {
        Self {
            re: self.re * b.re - self.im * b.im,
            im: self.im * b.re + self.re * b.im,
        }
    }
}
pub fn fft(z: &mut [C], inverse: bool) -> Result<(), String> {
    let n = z.len();
    if !n.is_power_of_two() || z.iter().any(|v| !v.re.is_finite() || !v.im.is_finite()) {
        return Err("FFT requires a finite power-of-two sample array".into());
    }
    if n == 1 {
        return Ok(());
    }
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - n.trailing_zeros());
        if i < j {
            z.swap(i, j)
        }
    }
    for stage in 1..=n.trailing_zeros() {
        let m = 1 << stage;
        let delta = C::cis(if inverse { TAU } else { -TAU } / m as f64);
        for block in z.chunks_exact_mut(m) {
            let mut w = C::cis(0.);
            for i in 0..m / 2 {
                let a = block[i];
                let b = block[i + m / 2] * w;
                block[i] = a + b;
                block[i + m / 2] = a + b.scale(-1.);
                w = w * delta
            }
        }
    }
    if inverse {
        for v in z.iter_mut() {
            *v = v.scale(1. / n as f64)
        }
    }
    Ok(())
}
pub fn fft2(z: &mut [C], width: usize, inverse: bool) -> Result<(), String> {
    if !width.is_power_of_two()
        || !z.len().is_multiple_of(width)
        || !(z.len() / width).is_power_of_two()
    {
        return Err("expected rectangular dyadic image".into());
    }
    for row in z.chunks_exact_mut(width) {
        fft(row, inverse)?
    }
    let mut col = vec![C::cis(0.); z.len() / width];
    for x in 0..width {
        for (j, r) in z.chunks_exact(width).enumerate() {
            col[j] = r[x]
        }
        fft(&mut col, inverse)?;
        for (j, r) in z.chunks_exact_mut(width).enumerate() {
            r[x] = col[j]
        }
    }
    Ok(())
}
pub fn frequency(k: usize, n: usize) -> i64 {
    if k <= n.saturating_sub(1) / 2 {
        k as i64
    } else {
        k as i64 - n as i64
    }
}
pub fn arclength(points: &[C], count: usize) -> Result<Vec<C>, String> {
    if points.len() < 2 || !(2..=1048576).contains(&count) {
        return Err("invalid sample count or path".into());
    }
    let mut s = vec![0.];
    for w in points.windows(2) {
        s.push(s.last().unwrap() + (w[1] + w[0].scale(-1.)).magnitude());
    }
    let len = s[s.len() - 1];
    if !len.is_finite() || len <= 0. {
        return Err("empty or non-finite curve".into());
    }
    Ok((0..count)
        .map(|i| {
            let d = len * (i as f64 / count as f64);
            let k = s.partition_point(|v| *v <= d).min(s.len() - 1);
            let q = (d - s[k - 1]) / (s[k] - s[k - 1]);
            points[k - 1].scale(1. - q) + points[k].scale(q)
        })
        .collect())
}
/// DC goes first, then signed harmonics in descending amplitude.
pub fn harmonics(mut z: Vec<C>) -> Result<Vec<(i64, C)>, String> {
    fft(&mut z, false)?;
    let n = z.len();
    let mut out: Vec<_> = z
        .into_iter()
        .enumerate()
        .map(|(k, c)| (frequency(k, n), c.scale(1. / n as f64)))
        .collect();
    out[1..].sort_by(|a, b| {
        b.1.magnitude()
            .total_cmp(&a.1.magnitude())
            .then(a.0.cmp(&b.0))
    });
    Ok(out)
}
pub fn chain(coef: &[(i64, C)], t: f64) -> Vec<C> {
    let mut v = C { re: 0., im: 0. };
    coef.iter()
        .map(|&(k, c)| {
            v = v + c * C::cis(TAU * t * k as f64);
            v
        })
        .collect()
}
/// Unit interval/square, homogeneous Dirichlet conditions, n=0 for a rod.
pub fn heat_decay(m: u32, n: u32, alpha: f64, t: f64) -> f64 {
    libm::exp(-alpha * PI * PI * ((m as f64).powi(2) + (n as f64).powi(2)) * t)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modes() {
        let z: Vec<_> = (0..128)
            .map(|k| C::cis(-3. * TAU * k as f64 / 128.) + C::cis(0.).scale(2.))
            .collect();
        let h = harmonics(z.clone()).unwrap();
        assert_eq!(h[1].0, -3);
        assert!((chain(&h[..2], 0.25)[1] + z[32].scale(-1.)).magnitude() < 1e-12);
        assert!((heat_decay(3, 0, 0.01, 1.) - heat_decay(1, 0, 0.01, 1.).powi(9)).abs() < 1e-12)
    }
    #[test]
    fn image() {
        let z: Vec<_> = (0..128)
            .map(|k| C {
                re: (k % 7) as f64,
                im: 0.,
            })
            .collect();
        let mut a = z.clone();
        fft2(&mut a, 16, false).unwrap();
        for i in 0..128 {
            let j = (8 - i / 16) % 8 * 16 + (16 - i % 16) % 16;
            assert!((a[i].re - a[j].re).abs() + (a[i].im + a[j].im).abs() < 1e-10)
        }
        fft2(&mut a, 16, true).unwrap();
        assert!(a
            .iter()
            .zip(z)
            .all(|(x, y)| (*x + y.scale(-1.)).magnitude() < 1e-10));
        assert!(fft(&mut a[..3], true).is_err());
    }
}
