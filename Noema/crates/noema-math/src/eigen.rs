use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}
impl Complex {
    fn real(re: f64) -> Self {
        Self { re, im: 0.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Eigen2 {
    /// Descending eigenvalues, repeated on a defective block.
    pub values: [f64; 2],
    /// Unit eigenvectors paired with values. A defective root has one direction.
    pub vectors: [[f64; 2]; 2],
    pub defective: bool,
}

fn binary_scale(m: f64) -> f64 {
    if m == 0.0 {
        1.0
    } else {
        libm::scalbn(1.0, libm::frexp(m).1 - 1)
    }
}
fn roots(a: f64, b: f64, c: f64, d: f64) -> [Complex; 2] {
    if b == 0.0 || c == 0.0 {
        return [Complex::real(a), Complex::real(d)];
    }
    let scale = binary_scale(a.abs().max(b.abs()).max(c.abs()).max(d.abs()));
    let (a, b, c, d) = (a / scale, b / scale, c / scale, d / scale);
    let h = (a - d) * 0.5;
    let disc = libm::fma(h, h, b * c) + libm::fma(b, c, -(b * c));
    let half_tr = (a + d) * 0.5;
    if disc < 0.0 {
        let im = libm::sqrt(-disc) * scale;
        return [
            Complex {
                re: half_tr * scale,
                im,
            },
            Complex {
                re: half_tr * scale,
                im: -im,
            },
        ];
    }
    let q = half_tr + libm::copysign(libm::sqrt(disc), half_tr);
    if q == 0.0 {
        return [Complex::real(0.0); 2];
    }
    let det = libm::fma(a, d, -(b * c)) - libm::fma(b, c, -(b * c));
    [Complex::real(q * scale), Complex::real((det / q) * scale)]
}

pub fn eigen2(matrix: [[f64; 2]; 2]) -> Result<Eigen2, String> {
    if !matrix.iter().flatten().all(|v| v.is_finite()) {
        return Err("non-finite matrix".into());
    }
    let [[a, b], [c, d]] = matrix;
    let roots = roots(a, b, c, d);
    if roots[0].im != 0.0 {
        return Err("matrix has a complex conjugate eigenpair".into());
    }
    let mut values = [roots[0].re, roots[1].re];
    if !values.iter().all(|v| v.is_finite()) {
        return Err("eigenvalue exceeds numeric range".into());
    }
    values.sort_by(|x, y| y.total_cmp(x));
    let scale = a
        .abs()
        .max(b.abs())
        .max(c.abs())
        .max(d.abs())
        .max(f64::MIN_POSITIVE);
    let (a, b, c, d) = (a / scale, b / scale, c / scale, d / scale);
    let mut vectors = [[0.0; 2]; 2];
    for (i, &l) in values.iter().enumerate() {
        let l = l / scale;
        let u = [b, l - a];
        let v = [l - d, c];
        let mut w = if libm::hypot(u[0], u[1]) >= libm::hypot(v[0], v[1]) {
            u
        } else {
            v
        };
        let norm = libm::hypot(w[0], w[1]);
        if norm == 0.0 {
            w[i] = 1.0;
        } else {
            let sign = if w[0] < 0.0 || (w[0] == 0.0 && w[1] < 0.0) {
                -1.0
            } else {
                1.0
            };
            w = [sign * w[0] / norm, sign * w[1] / norm];
        }
        vectors[i] = w;
    }
    Ok(Eigen2 {
        values,
        vectors,
        defective: values[0] == values[1] && (a != d || b != 0.0 || c != 0.0),
    })
}

fn dimension(a: &[Vec<f64>]) -> Result<usize, String> {
    let n = a.len();
    if !(2..=4).contains(&n)
        || a.iter()
            .any(|r| r.len() != n || !r.iter().all(|v| v.is_finite()))
    {
        return Err("expected a finite square matrix of order 2, 3 or 4".into());
    }
    Ok(n)
}

/// Fixed cyclic Jacobi sweeps. Vectors are returned as columns, in descending root order.
pub fn jacobi(input: &[Vec<f64>]) -> Result<(Vec<f64>, Vec<Vec<f64>>), String> {
    let n = dimension(input)?;
    if (0..n).any(|i| (0..i).any(|j| input[i][j] != input[j][i])) {
        return Err("Jacobi requires a symmetric matrix".into());
    }
    let scale = binary_scale(input.iter().flatten().fold(0.0_f64, |s, v| s.max(v.abs())));
    let mut a: Vec<Vec<_>> = input
        .iter()
        .map(|r| r.iter().map(|x| x / scale).collect())
        .collect();
    let mut v = vec![vec![0.0; n]; n];
    for i in 0..n {
        v[i][i] = 1.0;
    }
    for _ in 0..64 {
        let mut changed = false;
        for p in 0..n {
            for q in p + 1..n {
                let apq = a[p][q];
                if apq.abs() <= f64::EPSILON * (a[p][p].abs() + a[q][q].abs()) || apq == 0.0 {
                    continue;
                }
                changed = true;
                let delta = (a[q][q] - a[p][p]) * 0.5;
                let t = if delta == 0.0 {
                    1.0
                } else {
                    apq / (delta + libm::copysign(libm::hypot(delta, apq), delta))
                };
                let cs = 1.0 / libm::hypot(1.0, t);
                let sn = t * cs;
                a[p][p] -= t * apq;
                a[q][q] += t * apq;
                a[p][q] = 0.0;
                a[q][p] = 0.0;
                for k in 0..n {
                    if k != p && k != q {
                        let (x, y) = (a[k][p], a[k][q]);
                        a[k][p] = cs * x - sn * y;
                        a[p][k] = a[k][p];
                        a[k][q] = sn * x + cs * y;
                        a[q][k] = a[k][q];
                    }
                    let (x, y) = (v[k][p], v[k][q]);
                    v[k][p] = cs * x - sn * y;
                    v[k][q] = sn * x + cs * y;
                }
            }
        }
        if !changed {
            let mut order: Vec<_> = (0..n).collect();
            order.sort_by(|&i, &j| a[j][j].total_cmp(&a[i][i]));
            return Ok((
                order.iter().map(|&i| a[i][i] * scale).collect(),
                v.iter()
                    .map(|r| order.iter().map(|&i| r[i]).collect())
                    .collect(),
            ));
        }
    }
    Err("Jacobi eigensolver did not converge".into())
}

/// Orthogonal similarity H := (I-2vvᵀ) H (I-2vvᵀ).
fn reflect(h: &mut [Vec<f64>], start: usize, mut v: Vec<f64>) {
    let norm = v.iter().fold(0.0, |s, &x| libm::hypot(s, x));
    if norm == 0.0 {
        return;
    }
    v[0] += libm::copysign(norm, v[0]);
    let norm = v.iter().fold(0.0, |s, &x| libm::hypot(s, x));
    for x in &mut v {
        *x /= norm;
    }
    for j in 0..h.len() {
        let dot: f64 = v.iter().enumerate().map(|(i, x)| x * h[start + i][j]).sum();
        for (i, x) in v.iter().enumerate() {
            h[start + i][j] -= 2.0 * dot * x;
        }
    }
    for row in h {
        let dot: f64 = v.iter().enumerate().map(|(i, x)| x * row[start + i]).sum();
        for (i, x) in v.iter().enumerate() {
            row[start + i] -= 2.0 * dot * x;
        }
    }
}

fn francis(h: &mut [Vec<f64>], lo: usize, hi: usize, iter: usize) {
    let (a, b, c, d) = (h[hi - 1][hi - 1], h[hi - 1][hi], h[hi][hi - 1], h[hi][hi]);
    let (trace, det) = if iter % 24 == 23 {
        let shift = d + c.abs();
        (2.0 * shift, shift * shift)
    } else {
        (a + d, a * d - b * c)
    };
    let x = h[lo][lo];
    let y = h[lo + 1][lo];
    let first = vec![
        x * x + h[lo][lo + 1] * y - trace * x + det,
        y * (x + h[lo + 1][lo + 1] - trace),
        y * h[lo + 2][lo + 1],
    ];
    for k in lo..hi {
        let stop = (k + 2).min(hi);
        let v = if k == lo {
            first.clone()
        } else {
            (k..=stop).map(|i| h[i][k - 1]).collect()
        };
        reflect(h, k, v);
        if k > lo {
            for row in &mut h[k + 1..=stop] {
                row[k - 1] = 0.0;
            }
        }
    }
}

pub fn eigenvalues(input: &[Vec<f64>]) -> Result<Vec<Complex>, String> {
    let n = dimension(input)?;
    if n > 2 && (0..n).all(|i| (0..i).all(|j| input[i][j] == input[j][i])) {
        return Ok(jacobi(input)?.0.into_iter().map(Complex::real).collect());
    }
    let scale = binary_scale(input.iter().flatten().fold(0.0_f64, |s, v| s.max(v.abs())));
    let mut h: Vec<Vec<f64>> = input
        .iter()
        .map(|r| r.iter().map(|v| v / scale).collect())
        .collect();
    // Hessenberg reduction followed by implicit double-shift QR with bulge chasing.
    for k in 0..n - 2 {
        let v = (k + 1..n).map(|i| h[i][k]).collect();
        reflect(&mut h, k + 1, v);
        for row in &mut h[k + 2..] {
            row[k] = 0.0;
        }
    }
    let mut end = n;
    let mut out = Vec::new();
    let mut iter = 0;
    while end > 0 {
        let hi = end - 1;
        let mut lo = hi;
        while lo > 0 {
            let magnitude = h[lo - 1][lo - 1].abs() + h[lo][lo].abs();
            if h[lo][lo - 1].abs() <= f64::EPSILON * magnitude || h[lo][lo - 1] == 0.0 {
                h[lo][lo - 1] = 0.0;
                break;
            }
            lo -= 1;
        }
        match end - lo {
            1 => out.push(Complex::real(h[hi][hi])),
            2 => out.extend(roots(h[lo][lo], h[lo][hi], h[hi][lo], h[hi][hi])),
            _ => {
                if iter >= 128 {
                    return Err("Francis QR did not converge within 128 steps".into());
                }
                francis(&mut h, lo, hi, iter);
                iter += 1;
                continue;
            }
        }
        end = lo;
        iter = 0;
    }
    for root in &mut out {
        root.re *= scale;
        root.im *= scale;
        if !root.re.is_finite() || !root.im.is_finite() {
            return Err("eigenvalue exceeds numeric range".into());
        }
    }
    out.sort_by(|x, y| y.re.total_cmp(&x.re).then(y.im.total_cmp(&x.im)));
    Ok(out)
}

/// Unit real eigenvectors in descending eigenvalue order, as columns. General
/// matrices use the scalar QR roots and rank-revealing elimination of A - λI.
pub fn real_eigenvectors(input: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, String> {
    let n = dimension(input)?;
    if (0..n).all(|i| (0..i).all(|j| input[i][j] == input[j][i])) {
        return Ok(jacobi(input)?.1);
    }
    let roots = eigenvalues(input)?;
    if roots.iter().any(|z| z.im != 0.) {
        return Err("complex eigenbasis cannot be assigned to real vectors".into());
    }
    let scale = binary_scale(input.iter().flatten().fold(0.0_f64, |s, v| s.max(v.abs())));
    let threshold = 128. * f64::EPSILON * n as f64;
    let mut columns = vec![vec![0.; n]; n];
    let mut begin = 0;
    while begin < n {
        let lambda = roots[begin].re / scale;
        let end = (begin + 1..n)
            .find(|&k| (roots[k].re / scale - lambda).abs() > threshold)
            .unwrap_or(n);
        let mut m = input
            .iter()
            .enumerate()
            .map(|(i, r)| {
                r.iter()
                    .enumerate()
                    .map(|(j, v)| {
                        if i == j {
                            v / scale - lambda
                        } else {
                            v / scale
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let mut pivots = Vec::new();
        for j in 0..n {
            let row = pivots.len();
            let Some(pivot) = (row..n).max_by(|&a, &b| m[a][j].abs().total_cmp(&m[b][j].abs()))
            else {
                break;
            };
            if m[pivot][j].abs() <= threshold {
                continue;
            }
            m.swap(row, pivot);
            let diag = m[row][j];
            for x in &mut m[row][j..] {
                *x /= diag;
            }
            for i in 0..n {
                if i != row {
                    let factor = m[i][j];
                    for k in j..n {
                        m[i][k] -= factor * m[row][k];
                    }
                }
            }
            pivots.push(j);
        }
        let free: Vec<_> = (0..n).filter(|i| !pivots.contains(i)).collect();
        if free.len() < end - begin {
            return Err("defective or numerically unresolved eigenbasis".into());
        }
        for (k, &f) in free[..end - begin].iter().enumerate() {
            let mut v = vec![0.; n];
            v[f] = 1.;
            for (i, &j) in pivots.iter().enumerate() {
                v[j] = -m[i][f];
            }
            let norm = v.iter().fold(0., |a, &b| libm::hypot(a, b));
            let sign = if v
                .iter()
                .copied()
                .find(|v| v.abs() > threshold)
                .unwrap_or(1.)
                < 0.
            {
                -1.
            } else {
                1.
            };
            for i in 0..n {
                columns[i][begin + k] = v[i] * sign / norm;
            }
        }
        begin = end;
    }
    Ok(columns)
}
