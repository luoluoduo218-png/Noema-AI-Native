use noema_dsl::parse;
use noema_ir::Value;

fn scene(world: &str) -> noema_ir::Result<noema_ir::SemanticScene> {
    parse(&format!(
        r#"dsl_version = "0.2"
scene "test" {{
    world {{ {world} }}
    beat start {{ cue hold {{ }} }}
}}"#
    ))
}

#[test]
fn declares_fields_and_evaluates_gradients_laplacians_regions_and_bundles() {
    let s = scene(
        r#"
        scalar amplitude = 2
        field potential(x, y) = amplitude * x^2 + y^2
        scalar sample = at(potential, [-1, 2])
        vec direction = grad(potential, [-1, 2])
        field lap = laplacian(potential)
        scalar l = at(lap, [0, 0])
        region cell = infinitesimal_cell(center: [0, 0], field: potential, extent: 0.4)
        curve bundle = parallel_geodesics(count: 3, potential: potential, strength: 0.1)
        assert equal(sample, 6)
    "#,
    )
    .unwrap();
    assert_eq!(s.world["direction"].value, Value::Vector(vec![-4.0, 4.0]));
    assert_eq!(s.world["l"].value, Value::Scalar(6.0));
    assert!(matches!(&s.world["bundle"].value,Value::CurveBundle(paths) if paths.len()==3));
    assert_eq!(
        s.world["cell"].value,
        Value::Region {
            center: [0., 0.],
            extent: 0.4,
            field: "potential".into()
        }
    );
    assert!(scene("field f(x, x) = x + 1").is_err());
    assert!(scene("field f(x, y) = y + missing").is_err());
    assert!(scene("field f(x, y) = y + x; scalar d = at(f, [0])").is_err());
}

#[test]
fn validates_concrete_metric_and_checks_compound_tensor_arithmetic() {
    let s = scene(
        r#"
        tensor g(rank: [0, 2], symmetric: true) = [[-1, 0], [0, 2]]
        tensor T(rank: [0, 2], components: [[4, 3], [3, 6]])
        operator nabla = levi_civita_connection(g)
        scalar mass = component(T, [0, 0])
        scalar contracted = trace(g, T)
        tensor corrected = T - (1 / 2) * contracted * g
        assert non_singular(g)
        assert metric_compatible(nabla, g)
        assert divergence_free(nabla, corrected)
        assert equal(component(corrected, [1, 1]) + 1, 8)
        on_degenerate(g): compile_error
    "#,
    )
    .unwrap();
    assert_eq!(s.world["mass"].value, Value::Scalar(4.0));
    assert_eq!(s.world["contracted"].value, Value::Scalar(-1.0));
    assert!(!s.world.keys().any(|k| k.starts_with("!assumption:")));
    assert!(scene("tensor g(rank: [0, 2], symmetric: true) = [[1, 1], [0, 1]]").is_err());
    assert!(scene("tensor g = [[1, 2], [2, 4]]; operator n = levi_civita_connection(g)").is_err());
    assert!(scene(
        "tensor g(rank: [1, 1]) = [[1, 0], [0, 1]]; operator n = levi_civita_connection(g)"
    )
    .is_err());
    assert!(scene("tensor g = [[1, 0], [0, 1]]; scalar c = component(g,[2,0])").is_err());
}

#[test]
fn distinguishes_hypotheses_from_contracted_bianchi_with_explicit_provenance() {
    let source = r#"
        tensor g(rank: [0, 2], symmetric: true)
        tensor R_munu(rank: [0, 2], symmetric: true)
        tensor T(rank: [0, 2], symmetric: true)
        scalar R = trace(g, R_munu)
        tensor G = R_munu - (1 / 2) * R * g
        operator nabla = levi_civita_connection(g)
        assert non_singular(g)
        assert metric_compatible(nabla, g)
        assert divergence_free(nabla, T)
        assert divergence_free(nabla, G)
    "#;
    let assumptions = |source: &str| {
        scene(source)
            .unwrap()
            .world
            .into_values()
            .filter_map(|e| match e.value {
                Value::Assumption { statement } => Some(statement),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let assumed = assumptions(source);
    assert_eq!(assumed.len(), 3);
    assert!(assumed
        .iter()
        .any(|s| s.contains("divergence_free(nabla,G)")));
    let proven = assumptions(&source.replace(
        "tensor R_munu(rank: [0, 2], symmetric: true)",
        "tensor R_munu = ricci(g)",
    ));
    assert_eq!(proven.len(), 2);
    assert!(!proven
        .iter()
        .any(|s| s.contains("divergence_free(nabla,G)")));
}

#[test]
fn user_functions_inline_captured_values_and_preserve_their_display_labels() {
    let parsed = scene(
        r#"
        scalar h = 2
        fn f(x) = h * x^2 as "f(x)"
        field phi(x, y) = f(x) + f(y - 1) as "Phi(x, y)" @role(contrast)
        scalar v = f(-3) + at(phi, [1, 2])
        tensor R_munu(rank: [0, 2], symmetric: true) as "R_(mu nu)" @role(operator)
        assert equal(v, 22)
    "#,
    )
    .unwrap();
    assert_eq!(parsed.world["v"].value, Value::Scalar(22.));
    assert_eq!(
        parsed.world["!display:R_munu"].value,
        Value::Expression("R_(mu nu)".into())
    );
    assert_eq!(
        parsed.world["!display:phi"].value,
        Value::Expression("Phi(x, y)".into())
    );
    assert!(scene(r#"fn f(x) = x ; scalar v = f(1, 2)"#).is_err());
    assert!(scene(r##"field f(x) = x as "#not_math""##).is_err());
    assert!(scene(r#"field f(x) = x as "f(x""#).is_err());
}

#[test]
fn explicitly_symbolic_declarations_require_unproved_assertions_to_be_authored_premises() {
    let explicit = r#"
        symbolic tensor g(rank: [0, 2], symmetric: true)
        symbolic tensor T(rank: [0, 2], symmetric: true)
        operator n = levi_civita_connection(g)
    "#;
    let unproved = scene(&format!("{explicit} assert divergence_free(n, T)")).unwrap_err();
    assert_eq!(unproved.code, "E_UNPROVEN_ASSERTION");
    let parsed = scene(&format!(
        "{explicit} assume divergence_free(n, T) ; assert divergence_free(n, T)"
    ))
    .unwrap();
    assert_eq!(
        parsed.world["!assumption:divergence_free(n,T)"].role,
        "assumption_explicit"
    );
    assert!(scene("symbolic tensor g = [[1, 0], [0, 1]]").is_err());
    assert_eq!(
        scene("assume positive(-1)").unwrap_err().code,
        "E_MATH_ASSUMPTION"
    );
}

#[test]
fn probability_dsl_preserves_full_seed_and_draws_discrete_and_continuous_density() {
    let scene = scene(
        r#"
        dist coin = binomial(n: 8, p: 0.5)
        dist beta_law = beta(0.5, 0.5)
        dist gaussian = normal(0, 1)
        pointcloud p = samples(coin, 117, 18446744073709551615)
        samples q = samples(coin, n: 117, seed: 18446744073709551615)
        curve bars = density(coin, from: 0, to: 8)
        curve beta_pdf = density(beta_law, from: 0, to: 1)
        assert equal(density_at(gaussian, 0), 0.3989422804014327)
    "#,
    )
    .unwrap();
    assert_eq!(scene.world["p"].value, scene.world["q"].value);
    assert!(
        matches!(&scene.world["p"].value,Value::Geometry(noema_ir::GeometryRecipe::PointSet{points}) if points.len()==117&&points.iter().all(|p|p[0].fract()==0.0))
    );
    assert!(matches!(&scene.world["bars"].value,Value::CurveBundle(paths) if paths.len()==9));
    assert!(
        matches!(&scene.world["beta_pdf"].value,Value::CurveBundle(paths) if paths[0][0][0]>0.&&paths[0].last().unwrap()[0]<1.)
    );
}
