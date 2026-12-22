//! Deterministic scalar mathematics used while compiling world declarations.
mod curve;
mod eigen;
pub mod spectral;
pub use curve::{sample_curve, CurveComponent, SampledCurve};
mod probability;
pub use probability::{Distribution, SampleLayout};
mod expr;
mod field;
mod matrix2;
pub use matrix2::Matrix2;
mod tensor;
pub use field::FieldKernel;
pub use tensor::{inverse_metric, metric_trace, non_singular_matrix, symmetric_components};
pub mod nice_2x2;
pub use eigen::{eigen2, eigenvalues, jacobi, real_eigenvectors, Complex, Eigen2};
pub use expr::Expr;
use nice_2x2::{ANISOTROPIC_NON_SYM, NICE_2X2, REFLECTION_STRETCH, SADDLE};

pub fn nice_matrix(tag: &str, pick: usize) -> Result<[[f64; 2]; 2], String> {
    let index = match tag {
        "all" => pick,
        "anisotropic_non_sym" | "saddle" | "reflection_stretch" => {
            let indices = match tag {
                "saddle" => SADDLE,
                "reflection_stretch" => REFLECTION_STRETCH,
                _ => ANISOTROPIC_NON_SYM,
            };
            *indices.get(pick).ok_or_else(|| {
                format!(
                    "pick {pick} outside {tag} catalogue ({} entries)",
                    indices.len()
                )
            })?
        }
        _ => return Err(format!("unknown matrix tag '{tag}'")),
    };
    let &[a, b, c, d] = NICE_2X2
        .get(index)
        .ok_or_else(|| format!("matrix index {index} exceeds catalogue"))?;
    Ok([[a as f64, b as f64], [c as f64, d as f64]])
}

/// Exact P diag(lambda) P^-1 using the RFC divisibility construction.
pub fn construct_integer_3x3(p: [[i32; 3]; 3], lambda: [i32; 3]) -> Result<[[i64; 3]; 3], String> {
    let p = p.map(|row| row.map(i128::from));
    let mut adj = [[0_i128; 3]; 3];
    for (i, row) in adj.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            let (a, b, c, d) = ((j + 1) % 3, (j + 2) % 3, (i + 1) % 3, (i + 2) % 3);
            *cell = p[a][c] * p[b][d] - p[a][d] * p[b][c];
        }
    }
    let det: i128 = (0..3).map(|k| p[0][k] * adj[k][0]).sum();
    if !(2..=6).contains(&det.abs()) {
        return Err("basis determinant magnitude must be in 2..=6".into());
    }
    if lambda
        .iter()
        .any(|&l| (i128::from(l) - i128::from(lambda[0])) % det != 0)
    {
        return Err("determinant does not divide all eigenvalue differences".into());
    }
    let mut out = [[0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let mut sum = 0_i128;
            for k in 0..3 {
                sum = sum
                    .checked_add(
                        p[i][k]
                            .checked_mul(i128::from(lambda[k]))
                            .and_then(|x| x.checked_mul(adj[k][j]))
                            .ok_or("integer overflow")?,
                    )
                    .ok_or("integer overflow")?;
            }
            out[i][j] = i64::try_from(sum / det).map_err(|_| "integer matrix out of range")?;
        }
    }
    Ok(out)
}

pub fn angle_degrees(u: &[f64], v: &[f64]) -> Result<f64, String> {
    if u.len() != v.len() || u.is_empty() {
        return Err("angle requires matching vector dimensions".into());
    }
    let norm = |x: &[f64]| x.iter().fold(0.0, |n, &a| libm::hypot(n, a));
    let (a, b) = (norm(u), norm(v));
    if a == 0.0 || b == 0.0 || !a.is_finite() || !b.is_finite() {
        return Err("angle requires finite nonzero vectors".into());
    }
    let cos: f64 = u.iter().zip(v).map(|(x, y)| (x / a) * (y / b)).sum();
    Ok(libm::acos(cos.clamp(-1.0, 1.0)).to_degrees())
}

/// Intersection of the infinite lines (p, p + u) and (q, q + v).
pub fn line_intersection(
    p: [f64; 2],
    u: [f64; 2],
    q: [f64; 2],
    v: [f64; 2],
) -> Result<[f64; 2], String> {
    if !p
        .iter()
        .chain(&q)
        .chain(&u)
        .chain(&v)
        .all(|x| x.is_finite())
    {
        return Err("nonfinite line coordinate".into());
    }
    let det = libm::fma(u[0], v[1], -u[1] * v[0]) - libm::fma(u[1], v[0], -u[1] * v[0]);
    if det == 0.0 {
        return Err("lines are parallel or coincident".into());
    }
    let d = [q[0] - p[0], q[1] - p[1]];
    let t = (d[0] * v[1] - d[1] * v[0]) / det;
    let result = [p[0] + u[0] * t, p[1] + u[1] * t];
    if result.iter().all(|x| x.is_finite()) {
        Ok(result)
    } else {
        Err("line intersection outside numeric range".into())
    }
}

/// Select the first small, well-separated integer basis satisfying divisibility.
pub fn nice_matrix_3x3(lambda: [i32; 3], det_max: i32) -> Result<[[i64; 3]; 3], String> {
    if !(2..=6).contains(&det_max) {
        return Err("det_p_max must lie in 2..=6".into());
    }
    if lambda[0] == lambda[1] || lambda[1] == lambda[2] || lambda[2] == lambda[0] {
        return Err("nice eigenvalues must be distinct".into());
    }
    let bases = [
        [[0, 0, 1], [1, 1, -1], [-1, 1, 0]],
        [[0, 1, 1], [1, -1, 1], [-1, 0, 1]],
        [[0, 0, 2], [1, 1, -1], [-1, 1, 0]],
        [[0, 1, 1], [1, -1, 2], [-1, 0, 2]],
        [[0, 1, 2], [1, -1, 1], [-1, -1, 1]],
    ];
    for p in &bases[..det_max as usize - 1] {
        if let Ok(a) = construct_integer_3x3(*p, lambda) {
            return Ok(a);
        }
    }
    Err("no permitted determinant divides all eigenvalue differences".into())
}
