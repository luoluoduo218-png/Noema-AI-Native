//! Native, ordered screen layers. Buffers can be shared across frames without
//! converting samples to vector paths, depth-tested meshes or serialized keys.
use kurbo::Affine;
use noema_ir::{Color, Draw, Point, Rect};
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
    /// Decode a local PNG without round-tripping through unpremultiplied
    /// colors. Keep the same 8-bit premultiplied storage as the compositor.
    pub fn png(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
            return Err("expected PNG image".into());
        }
        let size =
            [16, 20].map(|i| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap()) as usize);
        if size[0]
            .checked_mul(size[1])
            .is_none_or(|n| n == 0 || n > 16 << 20)
        {
            return Err("PNG must contain 1..16777216 pixels".into());
        }
        let pic = tiny_skia::Pixmap::decode_png(bytes).map_err(|e| e.to_string())?;
        let pixels = pic.data().as_chunks::<4>().0;
        check(size, pixels.len())?;
        Ok(Self {
            size,
            opaque: pixels.iter().all(|p| p[3] == 255),
            pixels: Arc::new(pixels.to_vec()),
        })
    }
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
        // Both filters sample the original texels on an aligned 1:1 blit.
        // Nearest sampling also copies scanlines when only the height changes.
        if wide == nx as f64
            && x.fract() == 0.
            && (matches!(sampling, Sampling::Nearest) || (high == ny as f64 && y.fract() == 0.))
        {
            let offset = (l as f64 - x) as usize;
            for j in t..b {
                let row = (((j as f64 + 0.5 - y) * dy) as usize).min(ny - 1) * nx;
                let start = row + offset;
                let src = &self.pixels[start..start + (r - l)];
                let line = &mut dst[(j * w + l) * 4..(j * w + r) * 4];
                if self.opaque {
                    line.copy_from_slice(src.as_flattened());
                } else {
                    for (out, &pixel) in line.as_chunks_mut::<4>().0.iter_mut().zip(src) {
                        over(out, pixel);
                    }
                }
            }
            return;
        }
        match sampling {
            Sampling::Nearest => {
                let xs: Vec<_> = (l..r)
                    .map(|i| (((i as f64 + 0.5 - x) * dx) as usize).min(nx - 1))
                    .collect();
                for j in t..b {
                    let row = (((j as f64 + 0.5 - y) * dy) as usize).min(ny - 1) * nx;
                    let line = &mut dst[(j * w + l) * 4..(j * w + r) * 4];
                    for (out, &i) in line.as_chunks_mut::<4>().0.iter_mut().zip(&xs) {
                        over(out, self.pixels[row + i])
                    }
                }
            }
            Sampling::Bilinear => {
                let xs: Vec<_> = (l..r)
                    .map(|i| lerp((i as f64 + 0.5 - x) * dx, nx))
                    .collect();
                // Upscaled opaque maps reuse horizontal weights for many rows.
                // Keep the exact 8-bit fractional part until the final rounding.
                if self.opaque && dy <= 0.5 && r - l >= 64 && b - t >= 4 {
                    let mut top = vec![[0u16; 3]; xs.len()];
                    let mut bottom = top.clone();
                    let mut prior = None;
                    let fill = |row: usize, line: &mut [[u16; 3]]| {
                        let input = &self.pixels[row * nx..(row + 1) * nx];
                        for (out, &(i, k, u)) in line.iter_mut().zip(&xs) {
                            *out = std::array::from_fn(|c| {
                                u16::from(input[i][c]) * (256 - u as u16)
                                    + u16::from(input[k][c]) * u as u16
                            });
                        }
                    };
                    for j in t..b {
                        let (a, b, v) = lerp((j as f64 + 0.5 - y) * dy, ny);
                        if prior != Some((a, b)) {
                            if prior.is_some_and(|(_, k)| k == a) {
                                std::mem::swap(&mut top, &mut bottom);
                            } else {
                                fill(a, &mut top);
                            }
                            fill(b, &mut bottom);
                            prior = Some((a, b));
                        }
                        let line = &mut dst[(j * w + l) * 4..(j * w + r) * 4];
                        for ((out, p), q) in line
                            .as_chunks_mut::<4>()
                            .0
                            .iter_mut()
                            .zip(&top)
                            .zip(&bottom)
                        {
                            let mix = |i: usize| {
                                ((u32::from(p[i]) * (256 - v) + u32::from(q[i]) * v + 32768) >> 16)
                                    as u8
                            };
                            *out = [mix(0), mix(1), mix(2), 255];
                        }
                    }
                    return;
                }
                for j in t..b {
                    let (a, b, v) = lerp((j as f64 + 0.5 - y) * dy, ny);
                    let line = &mut dst[(j * w + l) * 4..(j * w + r) * 4];
                    let line = line.as_chunks_mut::<4>().0;
                    if self.opaque {
                        for (out, &x) in line.iter_mut().zip(&xs) {
                            let [r, g, b] = self.bilinear(x, (a, b, v));
                            *out = [r, g, b, 255];
                        }
                    } else {
                        for (out, &x) in line.iter_mut().zip(&xs) {
                            over(out, self.bilinear(x, (a, b, v)));
                        }
                    }
                }
            }
        }
    }
    // Use the same rounding for RGB and premultiplied RGBA. An opaque
    // source has a constant alpha channel and needs no destination read.
    #[inline(always)]
    fn bilinear<const N: usize>(
        &self,
        (i, k, u): (usize, usize, u32),
        (a, b, v): (usize, usize, u32),
    ) -> [u8; N] {
        let blend = |row: usize, c: usize| {
            u32::from(self.pixels[row * self.size[0] + i][c]) * (256 - u)
                + u32::from(self.pixels[row * self.size[0] + k][c]) * u
        };
        std::array::from_fn(|c| ((blend(a, c) * (256 - v) + blend(b, c) * v + 32768) >> 16) as u8)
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
    Depth(&'a [Draw]),
    Fixed(&'a Arc<Vec<Draw>>),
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
    /// Borrow geometry at its actual place in the screen stack. Dynamic
    /// depth shapes that follow are rasterized together with this slice.
    pub fn depth(before: usize, draws: &'a [Draw]) -> Self {
        Self {
            before,
            content: Content::Depth(draws),
        }
    }
    /// Keep the immutable geometry in one Arc across frames.
    pub fn fixed_depth(before: usize, draws: &'a Arc<Vec<Draw>>) -> Self {
        Self {
            before,
            content: Content::Fixed(draws),
        }
    }
    pub(crate) fn paint(
        &self,
        dst: &mut [u8],
        w: u32,
        h: u32,
        tr: Affine,
        depth: impl FnOnce(&[Draw], Option<&Arc<Vec<Draw>>>, &mut [u8]) -> Result<(), String>,
    ) -> Result<(), String> {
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
            Content::Depth(draws) => return depth(draws, None, dst),
            Content::Fixed(draws) => return depth(draws, Some(draws), dst),
        }
        Ok(())
    }
}

// Weak identity keeps the allocation unique without retaining a large source image.
pub(super) struct PictureKey(Rect, std::sync::Weak<Vec<Color>>);
impl PictureKey {
    pub fn matches(&self, l: &Layer<'_>) -> bool {
        matches!(l.content, Content::Picture(r,p,Sampling::Bilinear)
            if l.before==0 && r==self.0 && self.1.as_ptr()==Arc::as_ptr(&p.pixels))
    }
}
impl Layer<'_> {
    pub(super) fn backdrop(&self) -> Option<PictureKey> {
        match self.content {
            Content::Picture(r, p, Sampling::Bilinear) if self.before == 0 => {
                Some(PictureKey(r, Arc::downgrade(&p.pixels)))
            }
            _ => None,
        }
    }
}

#[test]
fn upscaled_rows_match_direct_bilinear_including_clipping() {
    for ny in [1, 2, 11] {
        let mut src = Image::rgba(
            [17, ny],
            (0..17 * ny)
                .map(|i| [(i * 89) as u8, (i * 53) as u8, 255, 255])
                .collect(),
        )
        .unwrap();
        for rect in [
            [0., 0., 114., 51.],
            [-3.8, -21.1, 115.9, 74.65],
            [2.5, 3.5, 75., 34.],
        ] {
            let mut actual = vec![47; 114 * 51 * 4];
            let mut expected = actual.clone();
            src.opaque = true;
            src.paint(&mut actual, [114, 51], rect, Sampling::Bilinear);
            src.opaque = false;
            src.paint(&mut expected, [114, 51], rect, Sampling::Bilinear);
            assert!(actual == expected, "{ny} {rect:?}");
        }
    }
}
