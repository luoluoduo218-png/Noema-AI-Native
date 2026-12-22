//! Native, ordered screen layers. Buffers can be shared across frames without
//! converting samples to vector paths, depth-tested meshes or serialized keys.
use kurbo::Affine;
use noema_ir::{Color, Point, Rect};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub enum Sampling {
    Nearest,
    Bilinear,
}

#[derive(Clone)]
pub struct Image {
    size: [usize; 2],
    pixels: Arc<Vec<Color>>,
    opaque: bool,
}
fn check([w, h]: [usize; 2], len: usize) -> Result<(), String> {
    if w == 0 || h == 0 || w.checked_mul(h) != Some(len) {
        Err("invalid image dimensions or pixel count".into())
    } else {
        Ok(())
    }
}
impl Image {
    /// Row-major straight-alpha RGBA. Storage is premultiplied once, before filtering.
    pub fn rgba(size: [usize; 2], mut pixels: Vec<Color>) -> Result<Self, String> {
        check(size, pixels.len())?;
        let mut opaque = true;
        for p in &mut pixels {
            if p[3] != 255 {
                opaque = false;
                *p = pre(*p)
            }
        }
        Ok(Self {
            size,
            pixels: Arc::new(pixels),
            opaque,
        })
    }
    pub fn from_scalar(
        size: [usize; 2],
        values: &[f64],
        map: impl Fn(f64) -> Color,
    ) -> Result<Self, String> {
        check(size, values.len())?;
        if !values.iter().all(|x| x.is_finite()) {
            return Err("nonfinite image value".into());
        }
        Self::rgba(size, values.iter().copied().map(map).collect())
    }
    pub fn size(&self) -> [usize; 2] {
        self.size
    }

    fn paint(&self, dst: &mut [u8], [w, h]: [usize; 2], rect: Rect, sampling: Sampling) {
        let [x, y, wide, high] = rect;
        let [nx, ny] = self.size;
        let bound = |a: f64, lim| ((a - 0.5).ceil() as usize).min(lim);
        let (l, r, t, b) = (
            bound(x, w),
            bound(x + wide, w),
            bound(y, h),
            bound(y + high, h),
        );
        if l >= r || t >= b {
            return;
        }
        let dx = nx as f64 / wide;
        let dy = ny as f64 / high;
        let lerp = |u: f64, n: usize| {
            let v = (u - 0.5).clamp(0., (n - 1) as f64);
            let i = v as usize;
            (
                i,
                (i + 1).min(n - 1),
                ((v - i as f64) * 256.).round() as u32,
            )
        };
        match sampling {
            Sampling::Nearest => {
                let xs: Vec<_> = (l..r)
                    .map(|i| (((i as f64 + 0.5 - x) * dx) as usize).min(nx - 1))
                    .collect();
                for j in t..b {
                    let row = (((j as f64 + 0.5 - y) * dy) as usize).min(ny - 1) * nx;
                    let line = &mut dst[(j * w + l) * 4..(j * w + r) * 4];
                    if self.opaque && wide == nx as f64 && x.fract() == 0. {
                        let start = row + xs[0];
                        line.copy_from_slice(self.pixels[start..start + r - l].as_flattened());
                    } else {
                        for (out, &i) in line.as_chunks_mut::<4>().0.iter_mut().zip(&xs) {
                            over(out, self.pixels[row + i])
                        }
                    }
                }
            }
            Sampling::Bilinear => {
                let xs: Vec<_> = (l..r)
                    .map(|i| lerp((i as f64 + 0.5 - x) * dx, nx))
                    .collect();
                for j in t..b {
                    let (a, b, v) = lerp((j as f64 + 0.5 - y) * dy, ny);
                    let line = &mut dst[(j * w + l) * 4..(j * w + r) * 4];
                    for (out, &(i, k, u)) in line.as_chunks_mut::<4>().0.iter_mut().zip(&xs) {
                        let blend = |row: usize, c: usize| {
                            u32::from(self.pixels[row * nx + i][c]) * (256 - u)
                                + u32::from(self.pixels[row * nx + k][c]) * u
                        };
                        over(
                            out,
                            std::array::from_fn(|c| {
                                ((blend(a, c) * (256 - v) + blend(b, c) * v + 32768) >> 16) as u8
                            }),
                        );
                    }
                }
            }
        }
    }
}
#[inline]
fn mul(x: u8, a: u8) -> u8 {
    ((u16::from(x) * u16::from(a) + 127) / 255) as u8
}
#[inline]
fn pre([r, g, b, a]: Color) -> Color {
    [mul(r, a), mul(g, a), mul(b, a), a]
}
#[inline]
fn over(dst: &mut [u8], s: Color) {
    if s[3] == 255 {
        dst.copy_from_slice(&s)
    } else if s[3] != 0 {
        for k in 0..4 {
            dst[k] = s[k] + mul(dst[k], 255 - s[3]);
        }
    }
}

/// An ordered cloud of equal-radius dots with independent straight-alpha colors.
/// Large dots have a one-pixel edge ramp. Subpixel dots distribute their
/// area over adjacent samples to keep their brightness stable during motion.
pub struct PointBatch {
    radius: f64,
    points: Vec<(Point, Color)>,
}
impl PointBatch {
    pub fn new(radius: f64, points: Vec<(Point, Color)>) -> Result<Self, String> {
        if !(radius > 0. && radius.is_finite())
            || points.iter().any(|(p, _)| p.iter().any(|v| !v.is_finite()))
        {
            return Err("invalid point radius or center".into());
        }
        Ok(Self { radius, points })
    }
    fn paint(&self, dst: &mut [u8], [w, h]: [usize; 2], s: f64, tx: f64, ty: f64) {
        let radius = self.radius * s;
        let outer = radius + 0.5;
        if radius < 0.5 {
            let area = std::f64::consts::PI * radius * radius;
            for &([a, b], [r, g, blue, alpha]) in &self.points {
                let (x, y) = (a * s + tx - 0.5, b * s + ty - 0.5);
                if !(x > -1. && x < w as f64 && y > -1. && y < h as f64) {
                    continue;
                }
                let (l, t) = (x.floor(), y.floor());
                let (u, v) = (x - l, y - t);
                for (j, wy) in [(t, 1. - v), (t + 1., v)] {
                    for (i, wx) in [(l, 1. - u), (l + 1., u)] {
                        if i < 0. || j < 0. || i >= w as f64 || j >= h as f64 {
                            continue;
                        }
                        let off = (j as usize * w + i as usize) * 4;
                        let coverage = (area * wx * wy * alpha as f64).round() as u8;
                        over(&mut dst[off..off + 4], pre([r, g, blue, coverage]));
                    }
                }
            }
            return;
        }
        let max_alpha = (std::f64::consts::PI * radius * radius).min(1.);
        for &([a, b], c) in &self.points {
            let (x, y) = (a * s + tx, b * s + ty);
            let l = (x - radius).floor() as usize;
            let r = ((x + radius).ceil() as usize).min(w);
            if l >= r || c[3] == 0 {
                continue;
            }
            for j in (y - radius).floor() as usize..((y + radius).ceil() as usize).min(h) {
                let dy = (j as f64 + 0.5 - y) as f32;
                let mut dx = (l as f64 + 0.5 - x) as f32;
                for d in dst[(j * w + l) * 4..(j * w + r) * 4].as_chunks_mut::<4>().0 {
                    let dist2 = dx * dx + dy * dy;
                    dx += 1.;
                    if dist2 >= (outer * outer) as f32 {
                        continue;
                    }
                    let coverage = (outer as f32 - dist2.sqrt()).min(max_alpha as f32);
                    let alpha = (coverage * c[3] as f32 + 0.5) as u8;
                    if alpha == 255 {
                        d.copy_from_slice(&c)
                    } else {
                        over(d, pre([c[0], c[1], c[2], alpha]))
                    }
                }
            }
        }
    }
}

enum Content<'a> {
    Picture(Rect, &'a Image, Sampling),
    Pixels([i32; 2], &'a Image),
    Cloud(&'a PointBatch),
}
/// Insert before the indexed draw, or at draws.len() for a foreground overlay.
pub struct Layer<'a> {
    pub(crate) before: usize,
    content: Content<'a>,
}
impl<'a> Layer<'a> {
    pub fn image(before: usize, rect: Rect, image: &'a Image, sampling: Sampling) -> Self {
        Self {
            before,
            content: Content::Picture(rect, image, sampling),
        }
    }
    /// One image sample per device pixel, independent of the scene viewport.
    pub fn pixels(before: usize, origin: [i32; 2], pic: &'a Image) -> Self {
        Self {
            before,
            content: Content::Pixels(origin, pic),
        }
    }
    pub fn points(before: usize, cloud: &'a PointBatch) -> Self {
        Self {
            before,
            content: Content::Cloud(cloud),
        }
    }
    pub(crate) fn paint(&self, dst: &mut [u8], w: u32, h: u32, tr: Affine) -> Result<(), String> {
        let [s, _, _, _, tx, ty] = tr.as_coeffs();
        let size = [w as usize, h as usize];
        match self.content {
            Content::Picture([x, y, a, b], pic, filter) => {
                let rect = [x * s + tx, y * s + ty, a * s, b * s];
                if a <= 0. || b <= 0. || !rect.iter().all(|x| x.is_finite()) {
                    return Err("invalid image rectangle".into());
                }
                pic.paint(dst, size, rect, filter)
            }
            Content::Pixels([x, y], pic) => pic.paint(
                dst,
                size,
                [x as f64, y as f64, pic.size[0] as f64, pic.size[1] as f64],
                Sampling::Nearest,
            ),
            Content::Cloud(points) => points.paint(dst, size, s, tx, ty),
        }
        Ok(())
    }
}
