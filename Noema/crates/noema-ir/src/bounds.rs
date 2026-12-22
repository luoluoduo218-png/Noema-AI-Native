use super::*;

fn bbox_of_points(ps: &[Point], margin: f64) -> Rect {
    if ps.is_empty() {
        return [0.; 4];
    }
    let mut lo = ps[0];
    let mut hi = ps[0];
    for p in &ps[1..] {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    [
        lo[0] - margin,
        lo[1] - margin,
        hi[0] - lo[0] + 2. * margin,
        hi[1] - lo[1] + 2. * margin,
    ]
}
pub fn bounds(ir: &ResolvedScene, d: &Draw) -> Rect {
    match &d.shape {
        Shape::Mesh { vertices, .. } | Shape::LitMesh { vertices, .. } => bbox_of_points(
            &vertices.iter().map(|v| [v[0], v[1]]).collect::<Vec<_>>(),
            0.,
        ),
        Shape::SurfaceCurve { points, width, .. } => bbox_of_points(
            &points.iter().map(|v| [v[0], v[1]]).collect::<Vec<_>>(),
            width / 2.,
        ),
        Shape::Rect { rect, .. } => *rect,
        Shape::Circle { center, radius: r } => [center[0] - r, center[1] - r, 2. * r, 2. * r],
        Shape::Line { a, b, width } => bbox_of_points(&[*a, *b], width / 2.),
        Shape::Polyline { points, width, .. } => bbox_of_points(points, width / 2.),
        Shape::Asset { key, origin, scale } => ir
            .assets
            .get(key)
            .map(|a| {
                let r = [origin[0], origin[1], a.width * scale, a.height * scale];
                if d.semantic == "overlay_with_halo" {
                    [r[0] - 2., r[1] - 2., r[2] + 4., r[3] + 4.]
                } else {
                    r
                }
            })
            .unwrap_or([0.; 4]),
    }
}
