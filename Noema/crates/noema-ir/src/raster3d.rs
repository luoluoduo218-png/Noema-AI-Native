//! Orthographic, tile-binned 3D raster shared by native export and the web player.
use crate::{Draw, Shape};
use std::sync::OnceLock;

const TILE: usize = 16;
const SAMPLES: usize = 4;
const TILE_SAMPLES: usize = TILE * TILE * SAMPLES;
// A rotated grid has four distinct sample positions along either axis.
const OFFSETS: [[f64; 2]; SAMPLES] = [
    [0.375, 0.125],
    [0.875, 0.375],
    [0.125, 0.625],
    [0.625, 0.875],
];
type Bounds = [usize; 4];
type Point3 = [f64; 3];
type Transform = [f64; 6];

pub fn viewport_transform(viewport: [f64; 2], width: u32, height: u32) -> Option<[f64; 6]> {
    let [vw, vh] = viewport;
    if !viewport.iter().all(|v| v.is_finite() && *v > 0.) {
        return None;
    }
    let scale = (f64::from(width) / vw).min(f64::from(height) / vh);
    Some([
        scale,
        0.,
        0.,
        scale,
        (f64::from(width) - vw * scale) / 2.,
        (f64::from(height) - vh * scale) / 2.,
    ])
}

pub fn pixel_bytes(width: u32, height: u32) -> Option<usize> {
    if width == 0 || height == 0 {
        return None;
    }
    (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)
        .filter(|v| *v <= isize::MAX as usize)
}

pub fn unpremultiply(buf: &mut [u8]) {
    for pixel in buf.as_chunks_mut::<4>().0 {
        let a = u32::from(pixel[3]);
        if (1..255).contains(&a) {
            for channel in &mut pixel[..3] {
                *channel = ((u32::from(*channel) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

pub fn effective_color(draw: &Draw) -> [u8; 4] {
    let mut color = draw.color;
    color[3] = (f64::from(color[3]) * draw.opacity.clamp(0., 1.)).round() as u8;
    color
}

/// Paints all depth-tested shapes, in order for equal depth, onto a
/// premultiplied sRGB buffer. Smaller depth values are closer to the viewer.
///
/// Translucent triangles use stable, back-to-front mean-depth sorting. They are
/// tested against opaque geometry and do not modify its depth. Intersecting
/// translucent triangles whose actual order varies across pixels are approximate.
pub fn paint(
    draws: &[Draw],
    target: &mut [u8],
    width: u32,
    height: u32,
    transform: [f64; 6],
    mask: bool,
) -> Result<(), String> {
    if Some(target.len()) != pixel_bytes(width, height) {
        return Err("invalid 3D frame buffer".into());
    }
    let size = [width as usize, height as usize];
    let cols = size[0].div_ceil(TILE);
    let mut bins = Bins {
        tiles: (0..cols * size[1].div_ceil(TILE))
            .map(|_| Bin::default())
            .collect(),
        cols,
        size,
        sources: Vec::new(),
        transform,
    };
    for draw in draws {
        let color = if mask {
            [255; 4]
        } else {
            effective_color(draw)
        };
        if color[3] == 0 {
            continue;
        }
        match &draw.shape {
            Shape::Mesh { vertices, faces } => {
                bins.mesh(vertices, faces.iter().copied(), None, color)?
            }
            Shape::LitMesh {
                vertices,
                faces,
                normals,
                vertex_colors,
            } => {
                if normals.len() != vertices.len()
                    || (!vertex_colors.is_empty() && vertex_colors.len() != vertices.len())
                {
                    return Err("invalid lit mesh attributes".into());
                }
                bins.mesh(
                    vertices,
                    faces.iter().copied(),
                    (!mask).then_some((normals, vertex_colors)),
                    color,
                )?;
            }
            Shape::Grid {
                size: [nx, ny],
                vertices,
                normals,
                vertex_colors,
            } => {
                if !crate::valid_grid(
                    [*nx, *ny],
                    vertices.len(),
                    normals.len(),
                    vertex_colors.len(),
                ) {
                    return Err("invalid grid dimensions or attributes".into());
                }
                let cells = (0..ny - 1).flat_map(|y| {
                    (0..nx - 1).flat_map(move |x| {
                        let i = y * nx + x;
                        [[i, i + 1, i + nx], [i + 1, i + nx + 1, i + nx]]
                    })
                });
                bins.mesh(
                    vertices,
                    cells,
                    (!mask).then_some((normals, vertex_colors)),
                    color,
                )?;
            }
            Shape::SurfaceCurve {
                points,
                width,
                depth_bias,
            } => {
                let radius = width * transform[0].hypot(transform[1]) * 0.5;
                if radius <= 0. || points.len() < 2 {
                    continue;
                }
                let sort_depth =
                    points.iter().map(|p| p[2]).sum::<f64>() / points.len() as f64 - depth_bias;
                let src = bins.source(points, None, color, Some((radius, *depth_bias)))?;
                for i in 1..points.len() {
                    let v = &bins.sources[src as usize].vertices;
                    if let Some(bounds) = clip_bounds(&v[i - 1..=i], radius, size) {
                        bins.insert(
                            src,
                            [(i - 1) as u32, i as u32, 0],
                            bounds,
                            sort_depth,
                            color[3] == 255,
                        );
                    }
                }
            }
            _ => {}
        }
    }
    for (i, bin) in bins.tiles.iter_mut().enumerate() {
        if bin.opaque.is_empty() && bin.transparent.is_empty() {
            continue;
        }
        bin.transparent.sort_by(|a, b| b.0.total_cmp(&a.0));
        let left = i % cols * TILE;
        let top = i / cols * TILE;
        let rect = [
            left,
            top,
            (left + TILE).min(size[0]),
            (top + TILE).min(size[1]),
        ];
        paint_tile(bin, &bins.sources, rect, target, size[0]);
    }
    Ok(())
}

fn project([x, y, z]: Point3, [sx, ky, kx, sy, tx, ty]: Transform) -> Point3 {
    [sx * x + kx * y + tx, ky * x + sy * y + ty, z]
}

fn clip_bounds(points: &[Point3], margin: f64, [w, h]: [usize; 2]) -> Option<Bounds> {
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for &[x, y, z] in points {
        if !(x.is_finite() && y.is_finite() && z.is_finite()) {
            return None;
        }
        min = [min[0].min(x), min[1].min(y)];
        max = [max[0].max(x), max[1].max(y)];
    }
    let bounds = [
        ((min[0] - margin).floor() as usize).min(w),
        ((min[1] - margin).floor() as usize).min(h),
        ((max[0] + margin).ceil() as usize).min(w),
        ((max[1] + margin).ceil() as usize).min(h),
    ];
    (bounds[0] < bounds[2] && bounds[1] < bounds[3]).then_some(bounds)
}

// Keep attributes once per vertex. Only indices and a tile-local clip are
// duplicated for faces crossing tile boundaries. Edges live on the stack.
struct Source<'a> {
    vertices: std::borrow::Cow<'a, [Point3]>,
    lighting: Option<Vec<LightVertex>>,
    color: [u8; 4],
    stroke: Option<(f64, f64)>,
}
struct Hit {
    src: u32,
    ids: [u32; 3],
    clip: [u8; 4],
}
#[derive(Default)]
struct Bin {
    opaque: Vec<Hit>,
    transparent: Vec<(f64, Hit)>,
}
struct Bins<'a> {
    tiles: Vec<Bin>,
    cols: usize,
    size: [usize; 2],
    sources: Vec<Source<'a>>,
    transform: Transform,
}
impl Hit {
    fn rect(&self, left: usize, top: usize) -> Bounds {
        let [a, b, c, d] = self.clip.map(usize::from);
        [left + a, top + b, left + c, top + d]
    }
    fn geometry(&self, src: &Source<'_>) -> Geometry {
        let [a, b, c] = self.ids.map(|i| src.vertices[i as usize]);
        if let Some((radius, bias)) = src.stroke {
            Geometry::Segment(Segment::new(a, b, radius, bias))
        } else {
            Geometry::Triangle(Triangle {
                edges: [Edge::new(b, c), Edge::new(c, a), Edge::new(a, b)],
                inverse_area: 1. / area(a, b, c),
                depths: [a[2], b[2], c[2]],
            })
        }
    }
    fn material<'a>(&self, src: &'a Source<'_>) -> Option<[&'a LightVertex; 3]> {
        src.lighting
            .as_ref()
            .map(|v| self.ids.map(|i| &v[i as usize]))
    }
}
fn area(p: Point3, q: Point3, r: Point3) -> f64 {
    (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
}
enum Geometry {
    Triangle(Triangle),
    Segment(Segment),
}

struct Edge {
    x: f64,
    y: f64,
    c: f64,
    inclusive: bool,
}

impl Edge {
    fn new(a: Point3, b: Point3) -> Self {
        let x = a[1] - b[1];
        let y = b[0] - a[0];
        Self {
            x,
            y,
            c: a[0] * b[1] - a[1] * b[0],
            inclusive: x > 0. || (x == 0. && y > 0.),
        }
    }

    fn at(&self, x: f64, y: f64) -> f64 {
        self.x * x + self.y * y + self.c
    }

    fn offsets(&self) -> [f64; SAMPLES] {
        OFFSETS.map(|[x, y]| self.x * x + self.y * y)
    }

    fn contains(&self, value: f64) -> bool {
        value > 0. || (value == 0. && self.inclusive)
    }
}

struct Triangle {
    edges: [Edge; 3],
    inverse_area: f64,
    depths: [f64; 3],
}

#[derive(Clone, Copy)]
struct LightVertex {
    normal: [f32; 3],
    albedo: [f32; 3],
}

type Attributes<'a> = (&'a [Point3], &'a [[u8; 3]]);

impl<'a> Bins<'a> {
    fn source(
        &mut self,
        v: &'a [Point3],
        attributes: Option<Attributes<'_>>,
        color: [u8; 4],
        stroke: Option<(f64, f64)>,
    ) -> Result<u32, String> {
        use std::borrow::Cow;
        let index = u32::try_from(self.sources.len()).map_err(|_| "too many 3D draws")?;
        if v.len() > u32::MAX as usize {
            return Err("too many vertices".into());
        }
        let vertices = if self.transform == [1., 0., 0., 1., 0., 0.] {
            Cow::Borrowed(v)
        } else {
            Cow::Owned(v.iter().map(|&p| project(p, self.transform)).collect())
        };
        let lighting = attributes.map(|(normals, colors)| {
            let lookup = &color_tables().linear;
            normals
                .iter()
                .enumerate()
                .map(|(i, n)| LightVertex {
                    normal: n.map(|v| v as f32),
                    albedo: colors
                        .get(i)
                        .copied()
                        .unwrap_or([color[0], color[1], color[2]])
                        .map(|v| lookup[v as usize]),
                })
                .collect::<Vec<_>>()
        });
        self.sources.push(Source {
            vertices,
            lighting,
            color: premultiply(color),
            stroke,
        });
        Ok(index)
    }
    fn insert(&mut self, src: u32, ids: [u32; 3], [l, t, r, b]: Bounds, depth: f64, opaque: bool) {
        for y in t / TILE..=(b - 1) / TILE {
            for x in l / TILE..=(r - 1) / TILE {
                let tile = &mut self.tiles[y * self.cols + x];
                let (u, v) = (x * TILE, y * TILE);
                let hit = Hit {
                    src,
                    ids,
                    clip: [
                        l.saturating_sub(u),
                        t.saturating_sub(v),
                        (r - u).min(TILE),
                        (b - v).min(TILE),
                    ]
                    .map(|i| i as u8),
                };
                if opaque {
                    tile.opaque.push(hit)
                } else {
                    tile.transparent.push((depth, hit))
                }
            }
        }
    }
    fn mesh(
        &mut self,
        vertices: &'a [Point3],
        faces: impl Iterator<Item = [usize; 3]>,
        attrs: Option<Attributes<'_>>,
        color: [u8; 4],
    ) -> Result<(), String> {
        let src = self.source(vertices, attrs, color, None)?;
        for [a, mut b, mut c] in faces {
            let v = &self.sources[src as usize].vertices;
            if a >= v.len() || b >= v.len() || c >= v.len() {
                return Err("invalid mesh face index".into());
            }
            let det = area(v[a], v[b], v[c]);
            if det == 0. || !det.is_finite() {
                continue;
            }
            if det < 0. {
                std::mem::swap(&mut b, &mut c)
            }
            let points = [v[a], v[b], v[c]];
            let Some(bounds) = clip_bounds(&points, 0., self.size) else {
                continue;
            };
            let depth = if color[3] == 255 {
                0.
            } else {
                (points[0][2] + points[1][2] + points[2][2]) / 3.
            };
            self.insert(
                src,
                [a as u32, b as u32, c as u32],
                bounds,
                depth,
                color[3] == 255,
            );
        }
        Ok(())
    }
}

struct Segment {
    start: Point3,
    delta: Point3,
    inverse_length_squared: f64,
    radius_squared: f64,
}

impl Segment {
    fn new(mut a: Point3, b: Point3, radius: f64, bias: f64) -> Self {
        let delta = std::array::from_fn(|i| b[i] - a[i]);
        let length_squared = delta[0] * delta[0] + delta[1] * delta[1];
        a[2] = if length_squared == 0. {
            a[2].min(b[2])
        } else {
            a[2]
        } - bias;
        Self {
            start: a,
            delta,
            inverse_length_squared: if length_squared > 0. {
                1. / length_squared
            } else {
                0.
            },
            radius_squared: radius * radius,
        }
    }
}

impl Geometry {
    #[inline]
    fn samples(
        &self,
        rect: Bounds,
        left: usize,
        top: usize,
        mut sample: impl FnMut(usize, f64, [f64; 2], usize, usize),
    ) {
        let [x0, y0, x1, y1] = rect;
        match self {
            Self::Triangle(tri) => {
                let [e0, e1, e2] = &tri.edges;
                let offsets_a = e0.offsets();
                let offsets_b = e1.offsets();
                let offsets_c = e2.offsets();
                let [z0, z1, z2] = tri.depths;
                let dz1 = z1 - z0;
                let dz2 = z2 - z0;
                for y in y0..y1 {
                    for x in x0..x1 {
                        let index = ((y - top) * TILE + x - left) * SAMPLES;
                        let a0 = e0.at(x as f64, y as f64);
                        let b0 = e1.at(x as f64, y as f64);
                        let c0 = e2.at(x as f64, y as f64);
                        for i in 0..SAMPLES {
                            let a = a0 + offsets_a[i];
                            let b = b0 + offsets_b[i];
                            let c = c0 + offsets_c[i];
                            if e0.contains(a) && e1.contains(b) && e2.contains(c) {
                                let u = b * tri.inverse_area;
                                let v = c * tri.inverse_area;
                                sample(index + i, z0 + u * dz1 + v * dz2, [u, v], x, y);
                            }
                        }
                    }
                }
            }
            Self::Segment(seg) => {
                let [ax, ay, z0] = seg.start;
                let [vx, vy, vz] = seg.delta;
                for y in y0..y1 {
                    for x in x0..x1 {
                        let index = ((y - top) * TILE + x - left) * SAMPLES;
                        for (i, [dx, dy]) in OFFSETS.into_iter().enumerate() {
                            let px = x as f64 + dx - ax;
                            let py = y as f64 + dy - ay;
                            let u =
                                ((px * vx + py * vy) * seg.inverse_length_squared).clamp(0., 1.);
                            let mx = px - u * vx;
                            let my = py - u * vy;
                            if mx * mx + my * my <= seg.radius_squared {
                                sample(index + i, z0 + u * vz, [0.; 2], x, y);
                            }
                        }
                    }
                }
            }
        }
    }
}
fn paint_tile(bin: &Bin, sources: &[Source<'_>], rect: Bounds, target: &mut [u8], width: usize) {
    let [left, top, right, bottom] = rect;
    let mut depth = [f64::INFINITY; TILE_SAMPLES];
    let mut colors = [[0; 4]; TILE_SAMPLES];
    // Only the winning sample needs lighting. Keep references to the hit
    // instead of copying the normals and albedo into the depth buffer.
    let mut lighting = [None; TILE_SAMPLES];
    for hit in &bin.opaque {
        let src = &sources[hit.src as usize];
        hit.geometry(src)
            .samples(hit.rect(left, top), left, top, |i, z, uv, _, _| {
                if z <= depth[i] {
                    depth[i] = z;
                    colors[i] = src.color;
                    lighting[i] = src.lighting.is_some().then_some((hit, uv));
                }
            });
    }
    for (i, entry) in lighting.iter().enumerate() {
        if let Some((hit, uv)) = entry {
            let pixel = i / SAMPLES;
            let material = hit.material(&sources[hit.src as usize]).unwrap();
            colors[i] = shade(material, *uv, 255, left + pixel % TILE, top + pixel / TILE);
        }
    }
    let bin = &bin.transparent;
    let mut cursor = 0;
    while let Some((_, hit)) = bin.get(cursor) {
        let src = &sources[hit.src as usize];
        if src.stroke.is_some() {
            // A join belongs to the same stroke. Composite it only once.
            let mut covered = [false; TILE_SAMPLES];
            while let Some((_, part)) = bin.get(cursor).filter(|(_, p)| p.src == hit.src) {
                part.geometry(src)
                    .samples(part.rect(left, top), left, top, |i, z, _, _, _| {
                        covered[i] |= z <= depth[i]
                    });
                cursor += 1;
            }
            for (dst, covered) in colors.iter_mut().zip(covered) {
                if covered {
                    *dst = over(src.color, *dst)
                }
            }
        } else {
            let material = hit.material(src);
            hit.geometry(src)
                .samples(hit.rect(left, top), left, top, |i, z, uv, x, y| {
                    if z <= depth[i] {
                        let color =
                            material.map_or(src.color, |m| shade(m, uv, src.color[3], x, y));
                        colors[i] = over(color, colors[i]);
                    }
                });
            cursor += 1;
        }
    }
    for y in top..bottom {
        for x in left..right {
            let i = ((y - top) * TILE + x - left) * SAMPLES;
            let [a, b, c, d] = [colors[i], colors[i + 1], colors[i + 2], colors[i + 3]];
            if a[3] | b[3] | c[3] | d[3] == 0 {
                continue;
            }
            let src = std::array::from_fn(|j| {
                ((u16::from(a[j]) + u16::from(b[j]) + u16::from(c[j]) + u16::from(d[j]) + 2) / 4)
                    as u8
            });
            let i = (y * width + x) * 4;
            let dst = &mut target[i..i + 4];
            dst.copy_from_slice(&over(src, [dst[0], dst[1], dst[2], dst[3]]));
        }
    }
}

fn mul_alpha(color: u8, alpha: u8) -> u8 {
    ((u16::from(color) * u16::from(alpha) + 127) / 255) as u8
}

fn premultiply([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    if a == 255 {
        [r, g, b, a]
    } else {
        [mul_alpha(r, a), mul_alpha(g, a), mul_alpha(b, a), a]
    }
}

fn over(src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
    if src[3] == 255 {
        src
    } else {
        std::array::from_fn(|i| src[i] + mul_alpha(dst[i], 255 - src[3]))
    }
}

const COLOR_STEPS: usize = 4096;
struct ColorTables {
    linear: [f32; 256],
    srgb: [f32; COLOR_STEPS + 1],
}

fn color_tables() -> &'static ColorTables {
    static TABLES: OnceLock<ColorTables> = OnceLock::new();
    TABLES.get_or_init(|| ColorTables {
        linear: std::array::from_fn(|i| {
            let x = i as f32 / 255.;
            if x <= 0.04045 {
                x / 12.92
            } else {
                libm::powf((x + 0.055) / 1.055, 2.4)
            }
        }),
        srgb: std::array::from_fn(|i| {
            let x = i as f32 / COLOR_STEPS as f32;
            255. * if x <= 0.0031308 {
                x * 12.92
            } else {
                1.055 * libm::powf(x, 1. / 2.4) - 0.055
            }
        }),
    })
}

fn shade([a, b, c]: [&LightVertex; 3], [u, v]: [f64; 2], alpha: u8, x: usize, y: usize) -> [u8; 4] {
    let (u, v) = (u as f32, v as f32);
    let interpolate = |a: [f32; 3], b: [f32; 3], c: [f32; 3]| {
        std::array::from_fn(|i| a[i] + u * (b[i] - a[i]) + v * (c[i] - a[i]))
    };
    let [nx, ny, nz] = interpolate(a.normal, b.normal, c.normal);
    let length = (nx * nx + ny * ny + nz * nz).sqrt();
    // Camera-space light from the upper left. The halfway direction includes
    // the orthographic viewer along -z.
    let inverse = 1. / length.max(f32::MIN_POSITIVE);
    let diffuse = ((-0.4233 * nx - 0.5644 * ny - 0.7082 * nz) * inverse).max(0.);
    let halfway = ((-0.2290 * nx - 0.3054 * ny - 0.9243 * nz) * inverse).max(0.);
    let halfway2 = halfway * halfway;
    let halfway4 = halfway2 * halfway2;
    let halfway8 = halfway4 * halfway4;
    let halfway16 = halfway8 * halfway8;
    let shine = 0.19 * halfway16 * halfway8;
    let light = 0.29 + 0.68 * diffuse;
    let linear = interpolate(a.albedo, b.albedo, c.albedo);

    // A fixed Bayer pattern decorrelates 8-bit rounding from the color
    // gradient, without temporal flicker or noise in flat legacy materials.
    const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let dither = (f32::from(BAYER[y % 4][x % 4]) + 0.5) / 16. - 0.5;
    let table = &color_tables().srgb;
    let rgb = linear.map(|channel| {
        let coord = (channel * light + shine).clamp(0., 1.) * COLOR_STEPS as f32;
        let i = (coord as usize).min(COLOR_STEPS - 1);
        let encoded = table[i] + (coord - i as f32) * (table[i + 1] - table[i]);
        (encoded + dither).round().clamp(0., 255.) as u8
    });
    premultiply([rgb[0], rgb[1], rgb[2], alpha])
}
