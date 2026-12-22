//! Small constant rank-two tensors and metric contractions.

fn dimension(matrix: &[Vec<f64>]) -> Result<usize, String> {
    let n = matrix.len();
    if !(1..=4).contains(&n)
        || matrix.iter().any(|row| row.len() != n)
        || matrix.iter().flatten().any(|value| !value.is_finite())
    {
        return Err(
            "tensor components must form a finite square matrix of size 1 through 4".into(),
        );
    }
    Ok(n)
}

pub fn symmetric_components(matrix: &[Vec<f64>]) -> Result<bool, String> {
    let n = dimension(matrix)?;
    Ok((0..n).all(|i| (0..i).all(|j| matrix[i][j] == matrix[j][i])))
}

/// Invert a symmetric constant metric using scaled partial pivots.
/// Signs are unrestricted to allow Lorentzian as well as Riemannian metrics.
pub fn inverse_metric(matrix: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, String> {
    if !symmetric_components(matrix)? {
        return Err("a metric requires symmetric components".into());
    }
    inverse(matrix)
}

pub fn non_singular_matrix(matrix: &[Vec<f64>]) -> Result<bool, String> {
    dimension(matrix)?;
    Ok(inverse(matrix).is_ok())
}

fn inverse(matrix: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, String> {
    let n = dimension(matrix)?;
    let mut rows = Vec::with_capacity(n);
    for (i, row) in matrix.iter().enumerate() {
        let mut augmented = row.clone();
        augmented.extend((0..n).map(|j| if i == j { 1.0 } else { 0.0 }));
        let scale = row.iter().map(|value| value.abs()).fold(0.0, f64::max);
        if scale == 0.0 {
            return Err("metric is singular".into());
        }
        rows.push((augmented, scale));
    }

    for column in 0..n {
        let pivot = (column..n)
            .max_by(|&a, &b| {
                (rows[a].0[column].abs() / rows[a].1)
                    .total_cmp(&(rows[b].0[column].abs() / rows[b].1))
            })
            .expect("nonempty pivot range");
        rows.swap(column, pivot);
        let divisor = rows[column].0[column];
        if divisor.abs() / rows[column].1 <= 32.0 * f64::EPSILON {
            return Err("metric is singular or ill-conditioned in this chart".into());
        }
        for value in &mut rows[column].0 {
            *value /= divisor;
        }
        let pivot_row = rows[column].0.clone();
        for (i, (row, _)) in rows.iter_mut().enumerate() {
            if i == column {
                continue;
            }
            let weight = row[column];
            for (value, base) in row.iter_mut().zip(&pivot_row) {
                *value -= weight * base;
            }
        }
    }
    let inverse: Vec<Vec<f64>> = rows.into_iter().map(|(row, _)| row[n..].to_vec()).collect();
    if inverse.iter().flatten().any(|value| !value.is_finite()) {
        return Err("metric inverse is outside the finite number range".into());
    }
    Ok(inverse)
}

/// Contract a covariant rank-two tensor with the inverse metric.
pub fn metric_trace(metric: &[Vec<f64>], tensor: &[Vec<f64>]) -> Result<f64, String> {
    let n = dimension(tensor)?;
    let inverse = inverse_metric(metric)?;
    if inverse.len() != n {
        return Err("metric and tensor dimensions differ".into());
    }
    let mut trace = 0.0;
    for i in 0..n {
        for j in 0..n {
            trace += inverse[i][j] * tensor[j][i];
        }
    }
    if trace.is_finite() {
        Ok(trace)
    } else {
        Err("metric trace is outside the finite number range".into())
    }
}
