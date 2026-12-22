//! Vsync-paced desktop playback. Space pauses, arrow keys seek, Home/End jump.
use crate::GpuRenderer;
use noema_ir::{eval, ResolvedScene};
use std::{sync::Arc, time::Instant};
use vello::{
    util::{RenderContext, RenderSurface},
    wgpu::{PresentMode, SurfaceError},
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};
struct Display {
    gpu: GpuRenderer,
    surface: RenderSurface<'static>,
    window: Arc<Window>,
}
struct Player {
    ir: ResolvedScene,
    display: Option<Display>,
    requested: PhysicalSize<u32>,
    offset: f64,
    playing: Option<Instant>,
    error: Option<String>,
    frame_limit: Option<u32>,
    presented: u32,
    first_present: Option<Instant>,
    elapsed: Option<f64>,
}
impl Player {
    fn time(&self) -> f64 {
        (self.offset + self.playing.map_or(0., |t| t.elapsed().as_secs_f64())).min(self.ir.duration)
    }
    fn seek(&mut self, t: f64) {
        self.offset = t.clamp(0., self.ir.duration);
        if self.playing.is_some() {
            self.playing = Some(Instant::now());
        }
    }
    fn open(&self, event_loop: &ActiveEventLoop) -> Result<Display, String> {
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title(format!("Noema · {}", self.ir.name))
                        .with_inner_size(self.requested),
                )
                .map_err(|e| e.to_string())?,
        );
        let mut context = RenderContext::new();
        let size = window.inner_size();
        let surface = pollster::block_on(context.create_surface(
            window.clone(),
            size.width.max(1),
            size.height.max(1),
            PresentMode::Fifo,
        ))
        .map_err(|e| e.to_string())?;
        let gpu = GpuRenderer::with_context(&self.ir, context, Some(surface.format))?;
        Ok(Display {
            gpu,
            surface,
            window,
        })
    }
    fn render(&mut self, event_loop: &ActiveEventLoop) {
        let time = self.time();
        let Some(display) = &mut self.display else {
            return;
        };
        let size = display.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let target = match display.surface.surface.get_current_texture() {
            Ok(t) => t,
            Err(SurfaceError::Outdated | SurfaceError::Lost) => {
                display
                    .gpu
                    .context
                    .resize_surface(&mut display.surface, size.width, size.height);
                display.window.request_redraw();
                return;
            }
            Err(SurfaceError::Timeout) => {
                display.window.request_redraw();
                return;
            }
            Err(e) => {
                self.error = Some(e.to_string());
                event_loop.exit();
                return;
            }
        };
        if let Err(e) = display
            .gpu
            .present(&eval(&self.ir, time), size.width, size.height, &target)
        {
            self.error = Some(e);
            event_loop.exit();
            return;
        }
        display.window.pre_present_notify();
        target.present();
        self.presented += 1;
        let first = *self.first_present.get_or_insert_with(Instant::now);
        if self
            .frame_limit
            .is_some_and(|limit| self.presented >= limit)
        {
            self.elapsed = Some(first.elapsed().as_secs_f64());
            event_loop.exit();
            return;
        }
        if time >= self.ir.duration && self.frame_limit.is_some() {
            self.offset = 0.;
            self.playing = Some(Instant::now());
            display.window.request_redraw();
            return;
        }
        if time >= self.ir.duration {
            self.playing = None;
            self.offset = self.ir.duration;
        } else if self.playing.is_some() {
            display.window.request_redraw();
        }
    }
}
impl ApplicationHandler for Player {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.display.is_none() {
            match self.open(event_loop) {
                Ok(d) => {
                    d.window.request_redraw();
                    self.display = Some(d);
                    self.playing = Some(Instant::now());
                }
                Err(e) => {
                    self.error = Some(e);
                    event_loop.exit();
                }
            }
        }
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(s) if s.width > 0 && s.height > 0 => {
                if let Some(d) = &mut self.display {
                    d.gpu
                        .context
                        .resize_surface(&mut d.surface, s.width, s.height);
                    d.window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => self.render(event_loop),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Named(NamedKey::Space) => {
                        if event.repeat {
                            return;
                        }
                        if self.playing.is_some() {
                            self.offset = self.time();
                            self.playing = None;
                        } else {
                            if self.offset >= self.ir.duration {
                                self.offset = 0.;
                            }
                            self.playing = Some(Instant::now());
                        }
                    }
                    Key::Named(NamedKey::ArrowLeft) => self.seek(self.time() - 1. / 30.),
                    Key::Named(NamedKey::ArrowRight) => self.seek(self.time() + 1. / 30.),
                    Key::Named(NamedKey::Home) => self.seek(0.),
                    Key::Named(NamedKey::End) => self.seek(self.ir.duration),
                    Key::Named(NamedKey::Escape) => event_loop.exit(),
                    _ => return,
                }
                if let Some(d) = &self.display {
                    d.window.request_redraw();
                }
            }
            _ => {}
        }
    }
}
pub fn play(ir: ResolvedScene, width: u32, height: u32) -> Result<(), String> {
    run(ir, width, height, None).map(|_| ())
}
pub fn measure_playback(
    ir: ResolvedScene,
    width: u32,
    height: u32,
    frames: u32,
) -> Result<f64, String> {
    if frames < 2 {
        return Err("playback measurement needs at least two frames".into());
    }
    run(ir, width, height, Some(frames))?.ok_or_else(|| "playback measurement interrupted".into())
}
fn run(
    ir: ResolvedScene,
    width: u32,
    height: u32,
    frame_limit: Option<u32>,
) -> Result<Option<f64>, String> {
    let mut player = Player {
        ir,
        display: None,
        requested: PhysicalSize::new(width, height),
        offset: 0.,
        playing: None,
        error: None,
        frame_limit,
        presented: 0,
        first_present: None,
        elapsed: None,
    };
    EventLoop::new()
        .map_err(|e| e.to_string())?
        .run_app(&mut player)
        .map_err(|e| e.to_string())?;
    player.error.map_or_else(
        || {
            Ok(player
                .elapsed
                .map(|seconds| f64::from(player.presented - 1) / seconds))
        },
        Err,
    )
}
