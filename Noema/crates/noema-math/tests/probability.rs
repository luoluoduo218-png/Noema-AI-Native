use noema_math::Distribution;

#[test]
fn checks_gaussian_and_beta_reference_densities() {
    let normal = Distribution::normal(1.0, 2.0).unwrap();
    assert!((normal.density(1.0).unwrap() - 0.199_471_140_200_716_35).abs() < 1e-14);
    let beta = Distribution::beta(2.0, 3.0).unwrap();
    assert!((beta.density(0.5).unwrap() - 1.5).abs() < 1e-13);
    assert_eq!(
        Distribution::beta(1.0, 3.0).unwrap().density(0.0).unwrap(),
        3.0
    );
    assert!(Distribution::beta(0.5, 0.5).unwrap().density(1.0).is_err());
    assert!(Distribution::normal(0.0, 0.0).is_err());
}

#[test]
fn binomial_weights_are_normalized_even_when_tails_underflow() {
    let coin = Distribution::binomial(4, 0.5).unwrap();
    assert_eq!(coin.density(2.0).unwrap(), 0.375);
    assert_eq!(coin.density(2.1).unwrap(), 0.0);
    let many = Distribution::binomial(4096, 0.3).unwrap();
    let total: f64 = (0..=4096).map(|k| many.density(k as f64).unwrap()).sum();
    assert!((total - 1.0).abs() < 1e-13);
    assert!(Distribution::binomial(4, 1.0)
        .unwrap()
        .sample(8, 0)
        .unwrap()
        .iter()
        .all(|x| *x == 4.0));
    assert!(Distribution::binomial(4, 1.1).is_err());
}

#[test]
fn seeds_are_reproducible_for_normal_binomial_and_beta() {
    let normal = Distribution::normal(0.0, 1.0).unwrap();
    let binomial = Distribution::binomial(5, 0.5).unwrap();
    let beta = Distribution::beta(0.4, 0.6).unwrap();
    for distribution in [&normal, &binomial, &beta] {
        let first = distribution.sample(128, 0xfedc_ba98_7654_3210).unwrap();
        let next = distribution.sample(128, 0xfedc_ba98_7654_3210).unwrap();
        assert_eq!(first, next);
        assert_ne!(first, distribution.sample(128, 1234).unwrap());
    }
    assert!(beta
        .sample(128, 42)
        .unwrap()
        .iter()
        .all(|x| (0.0..=1.0).contains(x)));
    assert!(binomial
        .sample(128, 42)
        .unwrap()
        .iter()
        .all(|x| (0.0..=5.0).contains(x) && x.fract() == 0.0));
}
