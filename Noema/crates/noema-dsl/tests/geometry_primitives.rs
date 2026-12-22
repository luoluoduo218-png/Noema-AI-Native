use noema_dsl::parse;
use noema_ir::{GeometryRecipe, Value};

const SCENE: &str = r#"dsl_version = "0.2"
scene "Typed geometry" {
    world {
        point O = [0,0]
        point A = point(2, 0)
        point B = point(x: 0, y: 2)
        curve edge = segment(O, A)
        curve axis = line(O, B)
        curve boundary = circle(center: O, radius: 1)
        curve quad = arc(center: O, radius: 1, from: 0deg, to: 90deg)
        curve angle = angle_arc(A, O, B, radius: 0.75)
        curve square = right_angle(A, O, B, size: 0.25)
        region triangle = polygon([O, A, B])
        region disk = region(boundary)
        region tiles = partition_rect([1,3], width: 4, height: 2)
    }
    beat geometry { slot.canvas: [O, A, B, edge, axis, boundary, quad, angle, square, triangle, disk, tiles] }
}"#;

#[test]
fn world_primitives_lower_to_strokes_regions_and_infinite_lines() {
    let scene = parse(SCENE).unwrap();
    let recipe = |id: &str| {
        let Value::Geometry(recipe) = &scene.world[id].value else {
            panic!("{id} is not a geometry recipe");
        };
        recipe
    };
    assert!(
        matches!(recipe("A"), GeometryRecipe::Stroke{points,closed:false,fill:false} if points==&vec![[2.,0.]])
    );
    assert!(
        matches!(recipe("edge"), GeometryRecipe::Stroke{points,closed:false,fill:false} if points==&vec![[0.,0.],[2.,0.]])
    );
    assert_eq!(
        recipe("axis"),
        &GeometryRecipe::InfiniteLine {
            from: [0., 0.],
            to: [0., 2.]
        }
    );
    assert!(
        matches!(recipe("boundary"), GeometryRecipe::Stroke {points,closed:true,fill:false} if points.len() == 96)
    );
    let GeometryRecipe::Stroke { points, .. } = recipe("quad") else {
        panic!("arc shape");
    };
    assert_eq!(points[0], [1., 0.]);
    let last = points.last().unwrap();
    assert!(last[0].abs() < 1e-15 && (last[1] - 1.).abs() < 1e-15);
    let GeometryRecipe::Stroke { points, .. } = recipe("angle") else {
        panic!("angle shape");
    };
    assert_eq!(points[0], [0.75, 0.]);
    assert!((points.last().unwrap()[1] - 0.75).abs() < 1e-15);
    assert!(
        matches!(recipe("square"), GeometryRecipe::Stroke {points,closed:false,fill:false} if points==&vec![[0.25,0.],[0.25,0.25],[0.,0.25]])
    );
    assert!(
        matches!(recipe("triangle"), GeometryRecipe::Stroke {points,closed:true,fill:true} if points.len() == 3)
    );
    assert!(
        matches!(recipe("disk"), GeometryRecipe::Stroke{points,closed:true,fill:true} if points.len()==96)
    );
    let GeometryRecipe::PolygonSet { paths, fill: true } = recipe("tiles") else {
        panic!("partition shape");
    };
    assert_eq!(paths[0], vec![[-2., -1.], [-1., -1.], [-1., 1.], [-2., 1.]]);
    assert_eq!(paths[1], vec![[-1., -1.], [2., -1.], [2., 1.], [-1., 1.]]);
}

#[test]
fn rejects_wrong_units_and_degenerate_geometry() {
    for (old, new) in [
        ("from: 0deg, to: 90deg", "from: 0s, to: 90deg"),
        ("to: 90deg", "to: 720deg"),
        ("radius: 1)", "radius: -1)"),
        ("line(O, B)", "line(O, O)"),
        ("right_angle(A, O, B", "right_angle(A, O, [1,2]"),
        ("polygon([O, A, B])", "polygon([O, [2,2], B, A])"),
        ("polygon([O, A, B])", "polygon([O, A, [4,0]])"),
        ("partition_rect([1,3]", "partition_rect([1,0]"),
    ] {
        assert!(parse(&SCENE.replace(old, new)).is_err(), "{new}");
    }
}
