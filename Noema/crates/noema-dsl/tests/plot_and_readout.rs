use noema_dsl::parse;
use noema_ir::{GeometryRecipe, Value};

const CUTS: &str = r#"dsl_version="0.2" scene "Open domains" {
    world { scalar cut = 0.125
        fn f(x) = x
        curve graph = plot(f, range:[-1,1], breaks:[-0.5,cut])
        region band = area_under(f, from:-1, to:1, breaks:[cut])
        curve orbit = parametric(f,f, t:[-1,1], breaks:[])
    }
    beat show { slot.canvas:[graph,band,orbit] }
}"#;

#[test]
fn static_exclusions_survive_serialization_and_old_recipes_still_load() {
    let scene = parse(CUTS).unwrap();
    for (id, cuts) in [
        ("graph", vec![-0.5, 0.125]),
        ("band", vec![0.125]),
        ("orbit", vec![]),
    ] {
        let Value::Geometry(recipe) = &scene.world[id].value else {
            panic!("expected geometry")
        };
        let json = serde_json::to_value(recipe).unwrap();
        let authored: Vec<f64> =
            serde_json::from_value(json.get("breaks").cloned().unwrap_or(serde_json::json!([])))
                .unwrap();
        assert_eq!(authored, cuts);
        assert_eq!(
            recipe,
            &serde_json::from_value::<GeometryRecipe>(json).unwrap()
        );
    }
    let legacy = serde_json::json!({"kind":"plot", "function":"f", "range":[-1.0,1.0]});
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<GeometryRecipe>(legacy.clone()).unwrap())
            .unwrap(),
        legacy
    );
}

#[test]
fn cut_coordinates_are_static_ordered_and_interior() {
    for invalid in [
        "[1]",
        "[-2]",
        "[0,0]",
        "[0.5,0.25]",
        "cut",
        "[cut,,0.5]",
        "[sqrt(-1)]",
    ] {
        let source = CUTS.replace("[-0.5,cut]", invalid);
        assert!(parse(&source).is_err(), "{invalid} should fail");
    }
    assert!(parse(&CUTS.replace("scalar cut = ", "param cut: f64 = ")).is_err());
}

#[test]
fn legacy_sample_curve_separates_disconnected_paths_even_for_reverse_sampling() {
    for domain in ["-1,1", "1,-1"] {
        let source = format!(
            r#"dsl_version="0.2" scene "Samples" {{
            world {{ expr f=1/(x-0.01) curve graph=sample_curve(f,x,{domain},17) }}
            beat show {{ slot.canvas:[graph] }}
        }}"#
        );
        let scene = parse(&source).unwrap();
        let Value::CurveBundle(paths) = &scene.world["graph"].value else {
            panic!("graph should have two branches")
        };
        assert_eq!(paths.len(), 2);
        assert!(paths
            .iter()
            .all(|path| path.iter().all(|p| p[0] < 0.01) || path.iter().all(|p| p[0] > 0.01)));
        assert_eq!(
            paths[0][0][0],
            if domain.starts_with('-') { -1.0 } else { 1.0 }
        );
    }
}

#[test]
fn index_readout_requires_one_declared_pointer_and_keeps_its_identity() {
    let source = include_str!("../../../skills/noema-pedagogy/examples/discrete-structures.noema");
    assert_eq!(
        parse(source).unwrap().beats[0].slots["banner"],
        ["!index_of:selected"]
    );
    for argument in ["@values", "@idx", "@missing", "", "@selected,@third"] {
        assert!(
            parse(&source.replace("index_of(@selected)", &format!("index_of({argument})")))
                .is_err()
        );
    }
}
