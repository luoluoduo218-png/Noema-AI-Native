//! Vello rasterizes analytic HUDs at output resolution and composites the shared 3D pass.
use super::{bytes, geometry, raster3d, save_png};
use kurbo::{Affine, Cap, Join, Stroke};
use noema_ir::{FrameScene, ResolvedScene};
use std::{num::NonZeroUsize, path::Path, sync::Mutex};
use vello::{
    peniko::{Blob, Color, Fill, Image, ImageFormat, ImageQuality},
    util::RenderContext,
    wgpu, AaConfig, AaSupport, RenderParams, Renderer, RendererOptions, Scene,
};

enum Target<'a> {
    Texture(&'a wgpu::TextureView),
    #[cfg(feature = "desktop")]
    Surface(&'a wgpu::SurfaceTexture),
}
pub struct GpuRenderer {
    pub(crate) context: RenderContext,
    renderer: Mutex<Renderer>,
    assets: geometry::PathCache,
}
fn vcolor([r, g, b, a]: [u8; 4]) -> Color {
    Color::from_rgba8(r, g, b, a)
}
fn extent(w: u32, h: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    }
}
impl GpuRenderer {
    pub fn new(ir: &ResolvedScene) -> Result<Self, String> {
        let mut context = RenderContext::new();
        pollster::block_on(context.device(None)).ok_or("no compatible wgpu adapter")?;
        Self::with_context(ir, context, None)
    }
    pub(crate) fn with_context(
        ir: &ResolvedScene,
        context: RenderContext,
        format: Option<wgpu::TextureFormat>,
    ) -> Result<Self, String> {
        let device = &context.devices[0].device;
        let renderer = Renderer::new(
            device,
            RendererOptions {
                surface_format: format,
                use_cpu: false,
                antialiasing_support: AaSupport::area_only(),
                num_init_threads: NonZeroUsize::new(1),
            },
        )
        .map_err(|e| e.to_string())?;
        Ok(Self {
            context,
            renderer: Mutex::new(renderer),
            assets: geometry::assets(ir),
        })
    }
    pub fn adapter_name(&self) -> String {
        self.context.devices[0].adapter().get_info().name
    }
    fn texture(
        &self,
        w: u32,
        h: u32,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> wgpu::Texture {
        self.context.devices[0]
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: extent(w, h),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
    }
    fn compose(&self, frame: &FrameScene, w: u32, h: u32, target: Target) -> Result<(), String> {
        let handle = &self.context.devices[0];
        let tr = geometry::view(frame.viewport, w, h)?;
        let mut renderer = self
            .renderer
            .lock()
            .map_err(|_| "Vello renderer is unavailable")?;
        let mut scene = Scene::new();
        let mut depth_painted = false;
        for (i, draw) in frame.draws.iter().enumerate() {
            if draw.shape.is_depth_tested() {
                if !depth_painted {
                    let mut layer = vec![0; bytes(w, h)?];
                    raster3d::paint(&frame.draws[i..], &mut layer, w, h, tr.as_coeffs(), false)?;
                    raster3d::unpremultiply(&mut layer);
                    let img = Image::new(Blob::from(layer), ImageFormat::Rgba8, w, h)
                        .with_quality(ImageQuality::Low);
                    scene.draw_image(&img, Affine::IDENTITY);
                    depth_painted = true;
                }
                continue;
            }
            let color = vcolor(geometry::color(draw));
            let halo = geometry::halo(draw, &frame.draws[..i], frame.background);
            geometry::paths(&self.assets, draw, Some, |p, local, width| {
                if let Some(c) = halo {
                    let pen =
                        Stroke::new(geometry::HALO_WIDTH_VU / local.as_coeffs()[0].abs().max(1e-9))
                            .with_join(Join::Round);
                    scene.stroke(&pen, tr * local, vcolor(c), None, p);
                }
                if let Some(width) = width {
                    scene.stroke(
                        &Stroke::new(width)
                            .with_caps(Cap::Round)
                            .with_join(Join::Round),
                        tr * local,
                        color,
                        None,
                        p,
                    );
                } else {
                    scene.fill(Fill::NonZero, tr * local, color, None, p);
                }
            })?;
        }
        let params = RenderParams {
            base_color: vcolor(frame.background),
            width: w,
            height: h,
            antialiasing_method: AaConfig::Area,
        };
        match target {
            Target::Texture(v) => {
                renderer.render_to_texture(&handle.device, &handle.queue, &scene, v, &params)
            }
            #[cfg(feature = "desktop")]
            Target::Surface(s) => {
                renderer.render_to_surface(&handle.device, &handle.queue, &scene, s, &params)
            }
        }
        .map_err(|e| e.to_string())
    }
    #[cfg(feature = "desktop")]
    pub(crate) fn present(
        &self,
        frame: &FrameScene,
        w: u32,
        h: u32,
        surface: &wgpu::SurfaceTexture,
    ) -> Result<(), String> {
        self.compose(frame, w, h, Target::Surface(surface))
    }
    pub fn rgba(&self, frame: &FrameScene, w: u32, h: u32) -> Result<Vec<u8>, String> {
        let mut out = vec![0; bytes(w, h)?];
        self.render_frame(frame, w, h, &mut out)?;
        Ok(out)
    }
    pub fn render_frame(
        &self,
        frame: &FrameScene,
        w: u32,
        h: u32,
        out: &mut [u8],
    ) -> Result<(), String> {
        if out.len() != bytes(w, h)? {
            return Err("invalid output buffer".into());
        }
        let hw = &self.context.devices[0];
        if w.max(h) > hw.device.limits().max_texture_dimension_2d {
            return Err("GPU texture dimensions exceed adapter limits".into());
        }
        let tex = self.texture(
            w,
            h,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
        );
        self.compose(
            frame,
            w,
            h,
            Target::Texture(&tex.create_view(&Default::default())),
        )?;
        let row = (w * 4).div_ceil(256) * 256;
        let staging = hw.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut cmd = hw.device.create_command_encoder(&Default::default());
        cmd.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::ImageCopyBuffer {
                buffer: &staging,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            extent(w, h),
        );
        hw.queue.submit(Some(cmd.finish()));
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let slice = staging.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |v| {
            let _ = tx.send(v);
        });
        hw.device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let data = slice.get_mapped_range();
        for (dest, src) in out
            .chunks_exact_mut(w as usize * 4)
            .zip(data.chunks_exact(row as usize))
        {
            dest.copy_from_slice(&src[..dest.len()]);
        }
        drop(data);
        staging.unmap();
        Ok(())
    }
}
impl super::RendererBackend for GpuRenderer {
    fn render_frame(
        &self,
        frame: &FrameScene,
        w: u32,
        h: u32,
        out: &mut [u8],
    ) -> Result<(), String> {
        GpuRenderer::render_frame(self, frame, w, h, out)
    }
}
pub fn gpu_png(ir: &ResolvedScene, t: f64, w: u32, h: u32, output: &Path) -> Result<(), String> {
    if !t.is_finite() {
        return Err("seek time must be finite".into());
    }
    let renderer = GpuRenderer::new(ir)?;
    let data = renderer.rgba(&noema_ir::eval(ir, t), w, h)?;
    save_png(&data, w, h, output)
}
