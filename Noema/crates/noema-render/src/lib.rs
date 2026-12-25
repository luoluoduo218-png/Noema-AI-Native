//! Deterministic stateless CPU frames, bounded frame streaming, and optional Vello rendering.
mod geometry;
mod layers;
mod objects;
pub use layers::{Image, Layer, PointBatch, Sampling};
mod holds;
pub use holds::hold_ranges;
mod movie;
mod pipeline;
#[cfg(feature = "desktop")]
mod player;
mod streaming;
pub use movie::movie_stats;
mod preview;
pub use pipeline::{
    mark_updated, render_stream, Capacity, FrameTiming, StreamConfig, StreamReport,
};
#[cfg(feature = "desktop")]
pub use player::{measure_playback, play};
pub use preview::{preview_blit, preview_frames, preview_layout, Preview};
#[cfg(feature = "gpu")]
mod gpu;
use geometry::PathCache;
#[cfg(feature = "gpu")]
pub use gpu::{gpu_png, GpuRenderer};
use kurbo::{Affine, BezPath, PathEl};
use noema_ir::raster3d;
use noema_ir::{Draw, FrameScene, ResolvedScene};
use std::path::Path;
pub use streaming::{
    encode_chapters, encode_frames, encode_plan, encode_plan_with_config, export_video_stream,
    export_video_stream_with_config, video, video_with_config, ChapterInput, VideoPlan,
    VideoProfile, CHUNK_SIZE,
};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, PixmapMut, Stroke, Transform,
};

pub trait RendererBackend: Send + Sync {
    fn render_frame(
        &self,
        scene: &FrameScene,
        width: u32,
        height: u32,
        rgba: &mut [u8],
    ) -> Result<(), String>;
}
// Convert immutable glyph outlines once per scene, before sharing across workers.
type RasterPaths = PathCache<tiny_skia::Path>;
fn raster_paths(asset: &noema_ir::Asset) -> Vec<tiny_skia::Path> {
    geometry::asset_paths(asset)
        .iter()
        .filter_map(skpath)
        .collect()
}
pub struct CpuRenderer {
    assets: RasterPaths,
    objects: objects::Objects,
    depth: raster3d::DepthCache,
}
impl CpuRenderer {
    pub fn from_assets(assets: &std::collections::BTreeMap<String, noema_ir::Asset>) -> Self {
        Self {
            objects: Default::default(),
            depth: Default::default(),
            assets: assets
                .iter()
                .map(|(k, v)| (k.clone(), raster_paths(v)))
                .collect(),
        }
    }
    pub fn new(ir: &ResolvedScene) -> Self {
        Self::from_assets(&ir.assets)
    }
}
pub(crate) fn bytes(w: u32, h: u32) -> Result<usize, String> {
    if w == 0 || h == 0 {
        return Err("width and height must be positive".into());
    }
    raster3d::pixel_bytes(w, h).ok_or_else(|| "frame size overflows address space".into())
}
fn skpath(p: &BezPath) -> Option<tiny_skia::Path> {
    let mut path = PathBuilder::new();
    for el in p.elements() {
        match *el {
            PathEl::MoveTo(p) => path.move_to(p.x as f32, p.y as f32),
            PathEl::LineTo(p) => path.line_to(p.x as f32, p.y as f32),
            PathEl::QuadTo(a, b) => path.quad_to(a.x as f32, a.y as f32, b.x as f32, b.y as f32),
            PathEl::CurveTo(a, b, c) => path.cubic_to(
                a.x as f32, a.y as f32, b.x as f32, b.y as f32, c.x as f32, c.y as f32,
            ),
            PathEl::ClosePath => path.close(),
        }
    }
    path.finish()
}
fn skcolor([r, g, b, a]: [u8; 4]) -> Color {
    Color::from_rgba8(r, g, b, a)
}
fn raster(
    cache: &RasterPaths,
    d: &Draw,
    cached: Option<&tiny_skia::Path>,
    buf: &mut PixmapMut<'_>,
    transform: Affine,
    color: [u8; 4],
    halo: Option<[u8; 4]>,
) -> Result<(), String> {
    let mut paint = Paint::default();
    paint.set_color(skcolor(color));
    paint.anti_alias = true;
    let mut emit = |path: &tiny_skia::Path, local: Affine, width: Option<f64>| {
        let [sx, ky, kx, sy, tx, ty] = (transform * local).as_coeffs().map(|v| v as f32);
        let tr = Transform::from_row(sx, ky, kx, sy, tx, ty);
        if let Some(c) = halo {
            let mut under = Paint::default();
            under.set_color(skcolor(c));
            let pen = Stroke {
                width: (geometry::HALO_WIDTH_VU / local.as_coeffs()[0].abs().max(1e-9)) as f32,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            buf.stroke_path(path, &under, &pen, tr, None);
        }
        if let Some(w) = width {
            let stroke = Stroke {
                width: w as f32,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            buf.stroke_path(path, &paint, &stroke, tr, None)
        } else {
            buf.fill_path(path, &paint, FillRule::Winding, tr, None)
        }
    };
    if let Some(path) = cached {
        let width = match &d.shape {
            noema_ir::Shape::Polyline {
                width, fill: false, ..
            } => Some(*width),
            _ => None,
        };
        emit(path, Affine::IDENTITY, width);
        Ok(())
    } else {
        geometry::paths(cache, d, |p| skpath(&p), emit)
    }
}
impl RendererBackend for CpuRenderer {
    fn render_frame(
        &self,
        scene: &FrameScene,
        w: u32,
        h: u32,
        out: &mut [u8],
    ) -> Result<(), String> {
        self.render_layers(scene, &[], w, h, out)
    }
}
impl CpuRenderer {
    /// CPU composition in draw-list order. Depth-tested draws retain their
    /// existing shared pass at the first depth-tested shape.
    pub fn render_layers(
        &self,
        scene: &FrameScene,
        mut layers: &[Layer<'_>],
        w: u32,
        h: u32,
        out: &mut [u8],
    ) -> Result<(), String> {
        pipeline::mark_raster();
        if layers
            .windows(2)
            .any(|pair| pair[0].before > pair[1].before)
            || layers.last().is_some_and(|v| v.before > scene.draws.len())
        {
            return Err("unordered or out-of-range layer".into());
        }
        if out.len() != bytes(w, h)? {
            return Err("invalid frame buffer length".into());
        }
        let mut pix = PixmapMut::from_bytes(out, w, h).ok_or("unsupported pixmap dimensions")?;
        let tr = geometry::view(scene.viewport, w, h)?;
        let reuse = self
            .objects
            .lookup(scene, layers, [w, h], pix.data_mut().len());
        let mut depth_painted = false;
        let composite = |layer: &Layer<'_>, pixels: &mut [u8], painted: &mut bool| {
            layer.paint(pixels, w, h, tr, |prefix, fixed, dst| {
                if prefix.is_empty() {
                    return Ok(());
                }
                if *painted || prefix.iter().any(|d| !d.shape.is_depth_tested()) {
                    return Err("place one depth layer before dynamic 3D geometry".into());
                }
                *painted = true;
                if let Some(fixed) = fixed {
                    return self.depth.paint(
                        fixed,
                        &scene.draws[layer.before..],
                        dst,
                        [w, h],
                        tr.as_coeffs(),
                    );
                }
                raster3d::paint(
                    prefix.iter().chain(&scene.draws[layer.before..]),
                    dst,
                    w,
                    h,
                    tr.as_coeffs(),
                    false,
                )
            })
        };
        let capture = reuse.capture_after();
        let mut first = 0;
        if let Some((count, used)) = reuse.restore(pix.data_mut()) {
            first = count;
            layers = &layers[used..];
        } else {
            pix.fill(skcolor(scene.background));
            if capture == Some(0) {
                composite(&layers[0], pix.data_mut(), &mut depth_painted)?;
                layers = &layers[1..];
                reuse.capture(pix.data_mut());
            }
        }
        for (i, draw) in scene.draws.iter().enumerate().skip(first) {
            while let Some((layer, rest)) = layers.split_first() {
                if layer.before != i {
                    break;
                }
                composite(layer, pix.data_mut(), &mut depth_painted)?;
                layers = rest;
            }
            if draw.shape.is_depth_tested() {
                if !depth_painted {
                    raster3d::paint(
                        &scene.draws[i..],
                        pix.data_mut(),
                        w,
                        h,
                        tr.as_coeffs(),
                        false,
                    )?;
                    depth_painted = true;
                }
            } else {
                let halo = geometry::halo(draw, &scene.draws[..i], scene.background);
                raster(
                    &self.assets,
                    draw,
                    reuse.path(i, draw),
                    &mut pix,
                    tr,
                    geometry::color(draw),
                    halo,
                )?;
                if capture == Some(i + 1) {
                    reuse.capture(pix.data_mut());
                }
            }
        }
        for layer in layers {
            composite(layer, pix.data_mut(), &mut depth_painted)?
        }
        if scene.background[3] < 255 {
            raster3d::unpremultiply(out);
        }
        Ok(())
    }
}
pub fn draw_mask(
    ir: &ResolvedScene,
    draw: &Draw,
    clip: [f64; 4],
    pixels_per_vu: f64,
) -> Result<(u32, u32, Vec<u8>), String> {
    if !clip.iter().all(|v| v.is_finite()) || !pixels_per_vu.is_finite() || pixels_per_vu <= 0. {
        return Err("invalid mask crop or scale".into());
    }
    let w = (clip[2] * pixels_per_vu).ceil() as u32;
    let h = (clip[3] * pixels_per_vu).ceil() as u32;
    let mut data = vec![0; bytes(w, h)?];
    let mut buf = PixmapMut::from_bytes(&mut data, w, h).ok_or("unsupported mask dimensions")?;
    let tr = Affine::scale(pixels_per_vu) * Affine::translate((-clip[0], -clip[1]));
    let mut assets = RasterPaths::new();
    if let noema_ir::Shape::Asset { key, .. } = &draw.shape {
        let asset = ir
            .assets
            .get(key)
            .ok_or_else(|| format!("missing asset {key}"))?;
        assets.insert(key.clone(), raster_paths(asset));
    }
    if draw.shape.is_depth_tested() {
        raster3d::paint(
            std::slice::from_ref(draw),
            buf.data_mut(),
            w,
            h,
            tr.as_coeffs(),
            true,
        )?;
    } else {
        raster(
            &assets,
            draw,
            None,
            &mut buf,
            tr,
            [255; 4],
            (draw.semantic == "overlay_with_halo").then_some([255; 4]),
        )?;
    }
    let mask = data.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
    Ok((w, h, mask))
}
pub fn rgba(ir: &ResolvedScene, t: f64, w: u32, h: u32) -> Result<Vec<u8>, String> {
    if !t.is_finite() {
        return Err("seek time must be finite".into());
    }
    let mut data = vec![0; bytes(w, h)?];
    CpuRenderer::new(ir).render_frame(&noema_ir::eval(ir, t), w, h, &mut data)?;
    Ok(data)
}
pub fn png(ir: &ResolvedScene, t: f64, w: u32, h: u32, output: &Path) -> Result<(), String> {
    save_png(&rgba(ir, t, w, h)?, w, h, output)
}
pub fn save_png(data: &[u8], w: u32, h: u32, output: &Path) -> Result<(), String> {
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    {
        let mut enc = png::Encoder::new(file.as_file_mut(), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(data).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
    }
    file.persist(output).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod mixed_tests {
    use super::*;
    use noema_ir::{Shape, VisualInstanceId};
    #[test]
    fn borrowed_depth_matches_inline_geometry_across_cold_and_warm_frames() {
        let draw = |shape, color| Draw {
            id: VisualInstanceId {
                math_id: String::new(),
                instance_path: String::new(),
            },
            layer: 0,
            shape,
            color,
            opacity: 1.,
            semantic: String::new(),
            screen_offset: [0.; 2],
            camera_origin: None,
        };
        let mesh = draw(
            Shape::Mesh {
                vertices: vec![[1., 1., 0.], [30., 2., 0.], [16., 17., 0.]],
                faces: vec![[0, 1, 2]],
            },
            [80, 120, 170, 255],
        );
        let segment = |x, z| {
            draw(
                Shape::SurfaceCurve {
                    points: vec![[x, 1., z], [x, 17., z]],
                    width: 1.5,
                    depth_bias: 0.1,
                },
                [250, 180, 60, 135],
            )
        };
        let mut prefix = std::sync::Arc::new(vec![mesh, segment(7., -1.), segment(17., 1.)]);
        let cpu = CpuRenderer::from_assets(&Default::default());
        for i in 0..10 {
            if i == 8 {
                std::sync::Arc::make_mut(&mut prefix)[0].color = [190, 120, 30, 133];
            }
            let frame = FrameScene {
                draws: vec![segment(
                    (i * 7 % 32) as f64,
                    if i % 2 == 0 { 0. } else { 2. },
                )],
                viewport: if i == 6 { [48., 22.] } else { [32., 18.] },
                background: [4, i, 6, 255],
                camera: [0.; 3],
            };
            let mut all = frame.clone();
            all.draws.splice(0..0, prefix.iter().cloned());
            let mut expected = vec![0; 64 * 36 * 4];
            let mut actual = vec![255; 64 * 36 * 4];
            CpuRenderer::from_assets(&Default::default())
                .render_frame(&all, 64, 36, &mut expected)
                .unwrap();
            cpu.render_layers(&frame, &[Layer::depth(0, &prefix)], 64, 36, &mut actual)
                .unwrap();
            assert_eq!(actual, expected);
            cpu.render_layers(
                &frame,
                &[Layer::fixed_depth(0, &prefix)],
                64,
                36,
                &mut actual,
            )
            .unwrap();
            assert_eq!(actual, expected, "cached depth {i}");
        }
    }
}
