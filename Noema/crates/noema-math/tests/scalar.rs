use noema_math::*;
use std::collections::BTreeMap;

#[test]
fn full_table_eigenpairs_match_their_world_vectors() {
    for k in 0..394 {
        let a = nice_matrix("all", k).unwrap();
        let roots = eigen2(a).unwrap();
        for (&lambda, v) in roots.values.iter().zip(roots.vectors) {
            assert!((lambda - lambda.round()).abs() < 1e-12);
            for i in 0..2 {
                assert!((a[i][0] * v[0] + a[i][1] * v[1] - lambda * v[i]).abs() < 1e-12);
            }
        }
    }
    assert_eq!(
        nice_matrix("anisotropic_non_sym", 0).unwrap(),
        [[4.0, 1.0], [2.0, 3.0]]
    );
}
#[test]
fn stable_small_root_and_complex_or_defective_pair() {
    let e = eigen2([[1e12, 1.0], [1.0, 2e-12]]).unwrap();
    assert!((e.values[1] - 1e-12).abs() < 1e-26);
    assert!(eigen2([[1.0, 1.0], [0.0, 1.0]]).unwrap().defective);
    let z = eigenvalues(&[vec![0.0, -1.0], vec![1.0, 0.0]]).unwrap();
    assert_eq!(z[0], Complex { re: 0.0, im: 1.0 });
}
#[test]
fn francis_general_order_four_recovers_real_and_complex_blocks() {
    // Companion matrix for (x²+1)(x-2)(x+3) = x⁴+x³-5x²+x-6.
    let a = vec![
        vec![0., 0., 0., 6.],
        vec![1., 0., 0., -1.],
        vec![0., 1., 0., 5.],
        vec![0., 0., 1., -1.],
    ];
    let z = eigenvalues(&a).unwrap();
    for (re, im) in [(2., 0.), (-3., 0.), (0., 1.), (0., -1.)] {
        assert!(
            z.iter().any(|v| libm::hypot(v.re - re, v.im - im) < 1e-12),
            "{z:?}"
        );
    }
}
#[test]
fn jacobi_vectors_and_integer_construction_agree_with_matrix() {
    let p = [[1, 1, 0], [1, -2, 0], [0, 0, 1]];
    let a = construct_integer_3x3(p, [5, 2, -1]).unwrap();
    assert_eq!(a, [[4, 1, 0], [2, 3, 0], [0, 0, -1]]);
    assert!(construct_integer_3x3(p, [5, 1, -1]).is_err());
    let a = vec![vec![2., -1., 0.], vec![-1., 3., 1.], vec![0., 1., 3.]];
    let (w, v) = jacobi(&a).unwrap();
    for j in 0..3 {
        for i in 0..3 {
            let av: f64 = (0..3).map(|k| a[i][k] * v[k][j]).sum();
            assert!((av - w[j] * v[i][j]).abs() < 1e-12);
        }
    }
}
#[test]
fn elementary_derivatives_obey_chain_rule_and_precedence() {
    let vars = BTreeMap::from([("x".to_string(), 3.0)]);
    assert_eq!(Expr::parse("-x^2").unwrap().eval(&vars).unwrap(), -9.);
    assert_eq!(Expr::parse("x^2^2").unwrap().eval(&vars).unwrap(), 81.);
    let d = Expr::parse("sin(x^2)+exp(x)/x")
        .unwrap()
        .derivative("x")
        .eval(&vars)
        .unwrap();
    assert!((d - (6. * libm::cos(9.) + 2. * libm::exp(3.) / 9.)).abs() < 1e-12);
    assert!(Expr::parse("sqrt(-1)").unwrap().eval(&vars).is_err());
}
