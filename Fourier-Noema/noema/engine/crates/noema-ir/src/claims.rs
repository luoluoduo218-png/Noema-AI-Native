//! Shared numerical witness for DSL validation, rendered annotations and MCP.
use crate::{Diagnostic, Result, SemanticScene, Value};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct EigenWitness {
    pub verified: bool,
    pub eigenvalue: f64,
    pub projection_ratio: f64,
    pub residual_per_unit_vector: f64,
    pub tolerance: f64,
}

pub fn check_pair(a: &[Vec<f64>], v: &[f64], expected: Option<f64>) -> Result<EigenWitness> {
    let invalid = |msg: &str| Diagnostic::error("E_EIGENPAIR", "Pass1_Math", msg);
    if v.is_empty() || a.len() != v.len() || a.iter().any(|row| row.len() != v.len()) {
        return Err(invalid("Matrix and vector dimensions disagree."));
    }
    let norm = |v: &[f64]| v.iter().fold(0., |n, x| libm::hypot(n, *x));
    let n = norm(v);
    if n == 0. || !n.is_finite() {
        return Err(invalid("Eigenvectors must be finite and nonzero."));
    }
    let u: Vec<_> = v.iter().map(|x| x / n).collect();
    let dot = |x: &[f64], y: &[f64]| x.iter().zip(y).map(|(a, b)| a * b).sum::<f64>();
    let au: Vec<_> = a.iter().map(|row| dot(row, &u)).collect();
    let projection_ratio = dot(&au, &u);
    let eigenvalue = expected.unwrap_or(projection_ratio);
    let errors: Vec<_> = au.iter().zip(&u).map(|(y, x)| y - eigenvalue * x).collect();
    let residual_per_unit_vector = norm(&errors);
    let tolerance = 1e-10 * norm(&au).max(eigenvalue.abs()).max(1.);
    if !residual_per_unit_vector.is_finite()
        || !projection_ratio.is_finite()
        || !tolerance.is_finite()
    {
        return Err(invalid("Non-finite eigenpair calculation."));
    }
    Ok(EigenWitness {
        verified: residual_per_unit_vector <= tolerance,
        eigenvalue,
        projection_ratio,
        residual_per_unit_vector,
        tolerance,
    })
}

pub fn eigen_witness(
    scene: &SemanticScene,
    matrix: &str,
    vector: &str,
    expected: Option<f64>,
) -> Result<EigenWitness> {
    let get = |id: &str| scene.world.get(id).map(|e| &e.value);
    let (Some(Value::Matrix(a)), Some(Value::Vector(v))) = (get(matrix), get(vector)) else {
        return Err(Diagnostic::error(
            "E_EIGENPAIR",
            "Pass1_Math",
            "Expected a concrete matrix and a nonzero vector.",
        ));
    };
    check_pair(a, v, expected)
}
impl EigenWitness {
    pub fn require(&self, code: &str, label: &str) -> Result<()> {
        if self.verified {
            return Ok(());
        }
        let mut d = Diagnostic::error(
            code,
            "Pass1_Math",
            format!(
                "{label}: signed projection {}, expected {}, residual {}.",
                self.projection_ratio, self.eigenvalue, self.residual_per_unit_vector
            ),
        );
        d.metrics
            .insert("eigenpair".into(), serde_json::json!(self));
        d.suggestions.push("Check the matrix, nonzero vector and signed eigenvalue. Use a question caption for a false prediction.".into());
        Err(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_zero_repeated_and_wrong_pairs() {
        let a = [vec![-2., 0.], vec![0., 0.]];
        assert!(check_pair(&a, &[2., 0.], Some(-2.)).unwrap().verified);
        assert!(!check_pair(&a, &[2., 0.], Some(2.)).unwrap().verified);
        assert!(check_pair(&a, &[0., 1.], Some(0.)).unwrap().verified);
        assert!(!check_pair(&a, &[1., 1.], None).unwrap().verified);
        assert!(check_pair(&a, &[0., 0.], None).is_err());
        assert!(
            check_pair(&[vec![1., 0.], vec![0., 1.]], &[1., 2.], Some(1.))
                .unwrap()
                .verified
        );
    }
}
