//! Isolines of the piecewise-linear scalar field on the actual rendered triangles.
//! Topological edge IDs keep folded or coincident sheets separate.
use crate::Shape;

/// Intersection with an indexed edge. An exact vertex has identical endpoint IDs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfacePoint {
    pub position: [f64; 3],
    pub edge: [usize; 2],
    /// Weight of the second endpoint, also usable for interpolating UVs.
    pub fraction: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceContour {
    pub level: f64,
    /// A closed line repeats its first point. At branch vertices paths terminate.
    pub points: Vec<SurfacePoint>,
}

impl SurfaceContour {
    /// Consume a path as a depth-tested stroke. Bias is in vertex depth units.
    pub fn into_curve(self, width: f64, depth_bias: f64) -> Shape {
        Shape::SurfaceCurve {
            points: self.points.into_iter().map(|p| p.position).collect(),
            width,
            depth_bias,
        }
    }
}

pub(crate) fn grid_faces([nx, ny]: [usize; 2]) -> impl Iterator<Item = [usize; 3]> {
    (0..ny - 1).flat_map(move |y| {
        (0..nx - 1).flat_map(move |x| {
            let i = y * nx + x;
            [[i, i + 1, i + nx], [i + 1, i + nx + 1, i + nx]]
        })
    })
}

type Edge = [usize; 2];
type Cut = [Edge; 2];

impl Shape {
    /// Extract levels in increasing order from a Grid, Mesh or LitMesh.
    /// Supply one finite scalar per vertex, independent of projected depth.
    /// Flat triangles do not generate interior lines. Exact level edges of
    /// adjacent non-flat triangles are kept once. Isolated tangencies are omitted.
    pub fn surface_contours(
        &self,
        values: &[f64],
        levels: &[f64],
    ) -> Result<Vec<SurfaceContour>, String> {
        let vertices = match self {
            Self::Grid {
                size,
                vertices,
                normals,
                vertex_colors,
            } => {
                if !crate::valid_grid(*size, vertices.len(), normals.len(), vertex_colors.len()) {
                    return Err("invalid contour grid".into());
                }
                vertices
            }
            Self::Mesh { vertices, .. } | Self::LitMesh { vertices, .. } => vertices,
            _ => return Err("surface contours require a grid or triangle mesh".into()),
        };
        if vertices.len() != values.len()
            || values.iter().chain(levels).any(|v| !v.is_finite())
            || vertices.iter().flatten().any(|v| !v.is_finite())
            || levels.windows(2).any(|p| p[0] >= p[1])
        {
            return Err(
                "expected finite vertices, matching scalars and strictly increasing finite levels"
                    .into(),
            );
        }
        let mut cuts = vec![Vec::new(); levels.len()];
        let mut visit = |face: [usize; 3]| {
            let [a, b, c] = face.map(|k| values[k]);
            let lo = a.min(b).min(c);
            let hi = a.max(b).max(c);
            if lo == hi {
                return;
            }
            let first = levels.partition_point(|&l| l < lo);
            for i in first..levels.len() {
                let level = levels[i];
                if level > hi {
                    break;
                }
                let mut ends = [[0; 2]; 2];
                let mut n = 0;
                for j in 0..3 {
                    let u = face[j];
                    let v = face[(j + 1) % 3];
                    if values[u] == level {
                        ends[n] = [u, u];
                    } else if values[v] != level && (values[u] < level) != (values[v] < level) {
                        ends[n] = [u.min(v), u.max(v)];
                    } else {
                        continue;
                    }
                    n += 1;
                }
                if n == 2 && ends[0] != ends[1] {
                    if ends[0] > ends[1] {
                        ends.swap(0, 1);
                    }
                    cuts[i].push(ends);
                }
            }
        };
        match self {
            Self::Grid { size, .. } => grid_faces(*size).for_each(visit),
            Self::Mesh { faces, .. } | Self::LitMesh { faces, .. } => {
                for &face in faces {
                    if face.iter().any(|&i| i >= vertices.len()) {
                        return Err("invalid contour face index".into());
                    }
                    visit(face);
                }
            }
            _ => unreachable!(),
        }
        let mut lines = Vec::new();
        for (&level, mut segments) in levels.iter().zip(cuts) {
            if segments.is_empty() {
                continue;
            }
            let point = |edge: Edge| {
                let [a, b] = edge;
                let delta = values[b] - values[a];
                let fraction = if a == b {
                    0.
                } else if delta.is_finite() {
                    (level - values[a]) / delta
                } else {
                    (level * 0.5 - values[a] * 0.5) / (values[b] * 0.5 - values[a] * 0.5)
                };
                SurfacePoint {
                    edge,
                    fraction,
                    position: std::array::from_fn(|j| {
                        vertices[a][j] * (1. - fraction) + vertices[b][j] * fraction
                    }),
                }
            };
            join(&mut segments, level, point, &mut lines);
        }
        Ok(lines)
    }
}

// Consecutive indices 2k, 2k+1 belong to the same segment. Pair ends only
// at degree-two vertices, with open paths first and closed loops second.
fn join(
    cuts: &mut Vec<Cut>,
    level: f64,
    point: impl Fn(Edge) -> SurfacePoint,
    out: &mut Vec<SurfaceContour>,
) {
    cuts.sort_unstable();
    cuts.dedup();
    let ends = cuts.as_flattened();
    let mut order: Vec<_> = (0..ends.len()).collect();
    order.sort_unstable_by_key(|&i| ends[i]);
    let mut next = vec![usize::MAX; ends.len()];
    for group in order.chunk_by(|&a, &b| ends[a] == ends[b]) {
        if let &[a, b] = group {
            next[a] = b;
            next[b] = a;
        }
    }
    let mut used = vec![false; cuts.len()];
    for start in (0..ends.len())
        .filter(|&i| next[i] == usize::MAX)
        .chain(0..ends.len())
    {
        if used[start / 2] {
            continue;
        }
        let mut points = vec![point(ends[start])];
        let mut i = start;
        while i != usize::MAX && !used[i / 2] {
            used[i / 2] = true;
            points.push(point(ends[i ^ 1]));
            i = next[i ^ 1];
        }
        out.push(SurfaceContour { level, points });
    }
}
