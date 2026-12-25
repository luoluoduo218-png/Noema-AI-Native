use noema_ir::Shape;
fn grid(n: usize) -> Shape {
    Shape::lit_grid(
        [n, n],
        (0..n * n)
            .map(|k| {
                let x = (k % n) as f64;
                let y = (k / n) as f64;
                [x, y, 2. * x - y]
            })
            .collect(),
        vec![],
    )
    .unwrap()
}

#[test]
fn linear_field_preserves_level_and_interpolates_depth() {
    let g = grid(9);
    let values: Vec<_> = (0..81).map(|k| (k % 9 + 2 * (k / 9)) as f64).collect();
    let levels = [0.25, 2., 7.5, 10., 22.2];
    let paths = g.surface_contours(&values, &levels).unwrap();
    assert_eq!(paths.len(), levels.len());
    for (line, level) in paths.iter().zip(levels) {
        assert_eq!(line.level, level);
        for p in &line.points {
            let [x, y, z] = p.position;
            assert!((x + 2. * y - level).abs() < 1e-12);
            assert!((2. * x - y - z).abs() < 1e-12);
            assert!((0.0..=1.0).contains(&p.fraction));
        }
        for p in [line.points.first().unwrap(), line.points.last().unwrap()] {
            let [x, y, _] = p.position;
            assert!(x == 0. || x == 8. || y == 0. || y == 8.);
        }
    }
}

#[test]
fn saddle_uses_the_rasterizer_diagonal_and_is_stable_under_reindexing_faces() {
    let values = [0., 1., 1., 0.];
    let g = grid(2);
    let a = g.surface_contours(&values, &[0.5]).unwrap();
    assert_eq!(a.len(), 2);
    let Shape::Grid { vertices, .. } = g else {
        unreachable!()
    };
    let m = Shape::Mesh {
        vertices,
        faces: vec![[2, 3, 1], [2, 1, 0]],
    };
    assert_eq!(a, m.surface_contours(&values, &[0.5]).unwrap());
    for p in &a[0].points {
        assert_eq!(p.position[0] + p.position[1], 0.5);
    }
    for p in &a[1].points {
        assert_eq!(p.position[0] + p.position[1], 1.5);
    }
}

#[test]
fn closed_ring_exact_vertex_plateau_and_shared_edge() {
    let mut values = [0.; 9];
    values[4] = 1.;
    let ring = grid(3).surface_contours(&values, &[0.5, 1.]).unwrap();
    assert_eq!(ring.len(), 1);
    assert_eq!(ring[0].points.len(), 7);
    assert_eq!(ring[0].points.first(), ring[0].points.last());
    assert!(grid(2)
        .surface_contours(&[1.; 4], &[1.])
        .unwrap()
        .is_empty());
    let ridge = grid(2).surface_contours(&[0., 1., 1., 0.], &[1.]).unwrap();
    assert_eq!(ridge.len(), 1);
    assert_eq!(ridge[0].points.len(), 2);
    let paths = grid(3)
        .surface_contours(&[0., 1., 2., 0., 1., 2., 0., 1., 2.], &[1.])
        .unwrap();
    assert_eq!(paths.len(), 1);
    assert_eq!(paths[0].points.len(), 3);
}

#[test]
fn no_bridging_across_coincident_sheets_or_branch_vertices() {
    let m = Shape::Mesh {
        vertices: vec![
            [0., 0., 0.],
            [1., 0., 0.],
            [0., 1., 0.],
            [0., 0., 0.],
            [1., 0., 0.],
            [0., 1., 0.],
        ],
        faces: vec![[0, 1, 2], [3, 4, 5]],
    };
    let paths = m
        .surface_contours(&[0., 1., 1., 0., 1., 1.], &[0.5])
        .unwrap();
    assert_eq!(paths.len(), 2);
    let fan = Shape::Mesh {
        vertices: vec![
            [0., 0., 0.],
            [1., 0., 0.],
            [0., 1., 0.],
            [-1., 0., 0.],
            [0., -1., 0.],
        ],
        faces: vec![[0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 1]],
    };
    let paths = fan
        .surface_contours(&[0., 1., -1., 1., -1.], &[0.])
        .unwrap();
    assert_eq!(paths.len(), 4);
    assert!(paths.iter().all(|p| p.points.len() == 2));
}

#[test]
fn validation_and_extreme_range() {
    let m = grid(2);
    assert!(m.surface_contours(&[0.; 3], &[0.]).is_err());
    assert!(m.surface_contours(&[f64::NAN; 4], &[0.]).is_err());
    assert!(m.surface_contours(&[0.; 4], &[1., 1.]).is_err());
    assert!(m.surface_contours(&[0.; 4], &[f64::INFINITY]).is_err());
    let bad = Shape::Mesh {
        vertices: vec![[0.; 3]; 3],
        faces: vec![[0, 1, 3]],
    };
    assert!(bad.surface_contours(&[0.; 3], &[0.]).is_err());
    let lines = m
        .surface_contours(&[-f64::MAX, f64::MAX, -f64::MAX, f64::MAX], &[0.])
        .unwrap();
    assert!(lines[0].points.iter().all(|p| p.position[0] == 0.5));
}
