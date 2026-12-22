use noema_math::{inverse_metric, metric_trace, non_singular_matrix, FieldKernel};
use std::collections::BTreeMap;

#[test]
fn fields_evaluate_their_analytic_partials_on_both_sides_of_zero() {
    let vars = ["x".to_owned(), "y".to_owned()];
    let values = BTreeMap::from([("mass".to_owned(), 2.0), ("unused".to_owned(), 9.0)]);
    let field = FieldKernel::new(&vars, "mass * x^2 + sin(y)", &values).unwrap();
    assert_eq!(
        field.parameters(),
        &BTreeMap::from([("mass".to_owned(), 2.0)])
    );
    assert_eq!(field.evaluate(&[-2.0, 0.0]).unwrap(), 8.0);
    assert_eq!(field.gradient(&[-2.0, 0.0]).unwrap(), vec![-8.0, 1.0]);
    assert_eq!(field.laplacian(&[-2.0, 0.0]).unwrap(), 4.0);
    let overrides = BTreeMap::from([("mass".to_owned(), 3.0), ("x".to_owned(), 200.0)]);
    assert_eq!(field.evaluate_with(&[-2.0, 0.0], &overrides).unwrap(), 12.0);
    assert_eq!(
        field.gradient_with(&[-2.0, 0.0], &overrides).unwrap(),
        vec![-12.0, 1.0]
    );
    let invalid = BTreeMap::from([("mass".to_owned(), f64::NAN)]);
    assert_eq!(field.evaluate_with(&[-2.0, 0.0], &invalid).unwrap(), 8.0);
    assert!(field.evaluate(&[0.0]).is_err());
    assert!(FieldKernel::new(&vars, "x + unidentified", &values).is_err());
}

#[test]
fn trajectories_respond_to_the_potential_and_preserve_reflection_symmetry() {
    let vars = ["x".to_owned(), "y".to_owned()];
    let kernel = FieldKernel::new(&vars, "-1 / sqrt(x^2 + y^2 + 0.5)", &BTreeMap::new()).unwrap();
    let flat = kernel.parallel_trajectories(4, 0.0).unwrap();
    let curved = kernel.parallel_trajectories(4, 1.0).unwrap();
    assert_eq!(curved.len(), 4);
    assert!(curved[1].last().unwrap()[1].abs() < flat[1][0][1].abs());
    for (one, other) in curved[0].iter().zip(&curved[3]) {
        assert!((one[0] - other[0]).abs() < 1e-12);
        assert!((one[1] + other[1]).abs() < 1e-12);
    }
}

#[test]
fn constant_metrics_are_inverted_with_signature_and_cross_terms_intact() {
    let metric = vec![vec![-1.0, 0.5], vec![0.5, 2.0]];
    let inverse = inverse_metric(&metric).unwrap();
    assert_eq!(
        inverse,
        vec![vec![-8. / 9., 2. / 9.], vec![2. / 9., 4. / 9.]]
    );
    let stress = vec![vec![4.0, 3.0], vec![3.0, 5.0]];
    assert_eq!(metric_trace(&metric, &stress).unwrap(), 0.0);
    assert!(inverse_metric(&[vec![1.0, 2.0], vec![2.0, 4.0]]).is_err());
    assert!(inverse_metric(&[vec![1.0, 1.0], vec![0.0, 1.0]]).is_err());
    assert!(non_singular_matrix(&[vec![1.0, 1.0], vec![0.0, 1.0]]).unwrap());
}
