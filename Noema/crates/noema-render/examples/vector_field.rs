//! Rotational flow and a quadratic scalar field. The planar field is shared by
//! every frame. Only the particles and the camera-space surface change.
use noema_ir::{Color, Draw, FrameClock, FrameScene, Shape, VisualInstanceId};
use noema_render::{
    encode_plan_with_config, CpuRenderer, Image, Layer, PointBatch, Sampling, StreamConfig,
    VideoPlan, VideoProfile,
};
use std::f64::consts::TAU;

fn color(z: f64) -> Color {
    let positive = [240., 181., 83.];
    let negative = [61., 181., 218.];
    let end = if z > 0. { positive } else { negative };
    let mut c = [20, 34, 59, 255];
    for k in 0..3 {
        c[k] = (f64::from(c[k]) + (end[k] - f64::from(c[k])) * z.abs().sqrt()).round() as u8;
    }
    c
}

fn main() -> Result<(), String> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("supply an output MP4 path")?;
    let clock = FrameClock::new(6., 30)?;
    let cpu = CpuRenderer::from_assets(&Default::default());
    let [nx, ny] = [160usize, 128];
    let nodes: Vec<_> = (0..nx * ny)
        .map(|k| {
            let x = 2. * (k % nx) as f64 / (nx - 1) as f64 - 1.;
            let y = 2. * (k / nx) as f64 / (ny - 1) as f64 - 1.;
            [x, y, x * x - y * y]
        })
        .collect();
    let colors: Vec<_> = nodes.iter().map(|v| color(v[2])).collect();
    let field = Image::rgba([nx, ny], colors.clone())?;
    let report = encode_plan_with_config(
        VideoPlan {
            clock,
            scene: None,
            chapters: None,
        },
        1280,
        720,
        std::path::Path::new(&path),
        None,
        VideoProfile::H264,
        StreamConfig {
            scratch_per_worker: 8 << 20,
            ..Default::default()
        },
        |index, buf| {
            let turn = TAU * clock.time(index).unwrap() / 6.;
            let (sn, cs) = (turn + 0.55).sin_cos();
            let vertices = nodes
                .iter()
                .map(|&[x, y, z]| {
                    let front = x * sn + y * cs;
                    [
                        925. + 222. * (x * cs - y * sn),
                        360. + 107. * front - 138. * z,
                        -front - 0.48 * z,
                    ]
                })
                .collect();
            let albedo = colors.iter().map(|&[r, g, b, _]| [r, g, b]).collect();
            let surface = Shape::lit_grid([nx, ny], vertices, albedo)?;
            let scene = FrameScene {
                viewport: [1280., 720.],
                background: [10, 17, 32, 255],
                camera: [0.; 3],
                draws: vec![Draw {
                    id: VisualInstanceId {
                        math_id: "saddle".into(),
                        instance_path: "surface".into(),
                    },
                    layer: 0,
                    opacity: 1.,
                    color: [255; 4],
                    camera_origin: None,
                    screen_offset: [0.; 2],
                    semantic: "surface".into(),
                    shape: surface,
                }],
            };
            let dots = (0..2600)
                .map(|i| {
                    let r = 243. * ((i as f64 + 0.5) / 2600.).sqrt();
                    let (s, c) = (i as f64 * 2.399963229728653 + turn).sin_cos();
                    ([302. + r * c, 360. + r * s], [236, 245, 255, 205])
                })
                .collect();
            let cloud = PointBatch::new(1.45, dots)?;
            cpu.render_layers(
                &scene,
                &[
                    Layer::image(0, [54., 112., 496., 496.], &field, Sampling::Bilinear),
                    Layer::points(0, &cloud),
                ],
                1280,
                720,
                buf,
            )
        },
    )?;
    println!("{}", report.json());
    Ok(())
}
