use kurbo::{Affine, BezPath, Point, Rect, RoundedRect, Shape as _};
pub use noema_ir::raster3d::effective_color as color;
use noema_ir::{Draw, PathOp, Shape};
use std::collections::BTreeMap;

pub type PathCache<P = BezPath> = BTreeMap<String, Vec<P>>;
fn pt(p: [f64; 2]) -> Point {
    Point::new(p[0], p[1])
}
pub fn asset_paths(asset: &noema_ir::Asset) -> Vec<BezPath> {
    asset
        .parts
        .iter()
        .map(|part| {
            let mut path = BezPath::new();
            for op in &part.path {
                match *op {
                    PathOp::Move(p) => path.move_to(pt(p)),
                    PathOp::Line(p) => path.line_to(pt(p)),
                    PathOp::Quad(a, b) => path.quad_to(pt(a), pt(b)),
                    PathOp::Cubic(a, b, c) => path.curve_to(pt(a), pt(b), pt(c)),
                    PathOp::Close => path.close_path(),
                }
            }
            path
        })
        .collect()
}
#[cfg(feature = "gpu")]
pub fn assets(ir: &noema_ir::ResolvedScene) -> PathCache {
    ir.assets
        .iter()
        .map(|(key, asset)| (key.clone(), asset_paths(asset)))
        .collect()
}
pub fn view(v: [f64; 2], w: u32, h: u32) -> Result<Affine, String> {
    noema_ir::raster3d::viewport_transform(v, w, h)
        .map(Affine::new)
        .ok_or_else(|| "invalid logical viewport".into())
}
/// Yields fill paths (width None) and stroked centerlines in paint order.
pub fn paths<P>(
    cache: &PathCache<P>,
    d: &Draw,
    convert: impl FnOnce(BezPath) -> Option<P>,
    mut emit: impl FnMut(&P, Affine, Option<f64>),
) -> Result<(), String> {
    let mut p = BezPath::new();
    let width = match &d.shape {
        Shape::Mesh { .. }
        | Shape::Grid { .. }
        | Shape::LitMesh { .. }
        | Shape::SurfaceCurve { .. } => return Err("shape needs depth-tested rasterization".into()),
        Shape::Line { a, b, width } => {
            p.move_to(pt(*a));
            p.line_to(pt(*b));
            Some(*width)
        }
        Shape::Polyline {
            points,
            width,
            closed,
            fill,
        } => {
            if let Some((a, rest)) = points.split_first() {
                p.move_to(pt(*a));
                for q in rest {
                    p.line_to(pt(*q));
                }
                if *closed {
                    p.close_path();
                }
            }
            if *fill {
                None
            } else {
                Some(*width)
            }
        }
        Shape::Rect {
            rect: [x, y, w, h],
            radius,
        } => {
            let rect = Rect::new(*x, *y, x + w, y + h);
            p = RoundedRect::from_rect(rect, radius.max(0.)).to_path(0.01);
            None
        }
        Shape::Circle { center, radius } => {
            p = kurbo::Circle::new(pt(*center), *radius).to_path(0.01);
            None
        }
        Shape::Asset { key, origin, scale } => {
            let tr = Affine::translate((origin[0], origin[1])) * Affine::scale(*scale);
            for part in cache
                .get(key)
                .ok_or_else(|| format!("missing asset {key}"))?
            {
                emit(part, tr, None);
            }
            return Ok(());
        }
    };
    if let Some(path) = convert(p) {
        emit(&path, Affine::IDENTITY, width);
    }
    Ok(())
}

/// Resolve the enclosing panel's fill so annotations can cross an axis cleanly.
pub fn halo(draw: &Draw, previous: &[Draw], background: [u8; 4]) -> Option<[u8; 4]> {
    if draw.semantic != "overlay_with_halo" {
        return None;
    }
    let Shape::Asset { origin, .. } = &draw.shape else {
        return None;
    };
    let mut color = previous
        .iter()
        .rev()
        .find_map(|d| {
            if d.semantic != "panel" {
                return None;
            }
            match &d.shape {
                Shape::Rect {
                    rect: [x, y, w, h], ..
                } if origin[0] >= *x
                    && origin[0] <= x + w
                    && origin[1] >= *y
                    && origin[1] <= y + h =>
                {
                    Some(color(d))
                }
                _ => None,
            }
        })
        .unwrap_or(background);
    color[3] = (f64::from(color[3]) * draw.opacity.clamp(0., 1.)).round() as u8;
    Some(color)
}
pub const HALO_WIDTH_VU: f64 = 4.;
