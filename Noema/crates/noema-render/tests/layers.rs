use noema_ir::{Draw, FrameScene, Shape, VisualInstanceId};
use noema_render::{CpuRenderer, Image, Layer, PointBatch, Sampling};
fn scene() -> FrameScene {
    FrameScene {
        background: [0, 0, 0, 0],
        viewport: [8., 4.],
        camera: [0.; 3],
        draws: vec![Draw {
            camera_origin: None,
            screen_offset: [0.; 2],
            id: VisualInstanceId {
                math_id: String::new(),
                instance_path: String::new(),
            },
            shape: Shape::Rect {
                rect: [2., 1., 2., 2.],
                radius: 0.,
            },
            color: [0, 255, 0, 255],
            layer: 0,
            opacity: 1.,
            semantic: String::new(),
        }],
    }
}
fn pixel(buf: &[u8], x: usize, y: usize) -> [u8; 4] {
    buf[(y * 8 + x) * 4..][..4].try_into().unwrap()
}
#[test]
fn scalar_image_keeps_clipping_layer_order_and_alpha() {
    let mut out = vec![0; 8 * 4 * 4];
    let img = Image::from_scalar([2, 1], &[0.0, 1.0], |v| {
        if v == 0. {
            [255, 0, 0, 128]
        } else {
            [0, 0, 255, 255]
        }
    })
    .unwrap();
    let cpu = CpuRenderer::from_assets(&Default::default());
    cpu.render_layers(
        &scene(),
        &[Layer::image(0, [-2., 0., 8., 4.], &img, Sampling::Nearest)],
        8,
        4,
        &mut out,
    )
    .unwrap();
    assert_eq!(pixel(&out, 0, 1), [255, 0, 0, 128]);
    assert_eq!(pixel(&out, 2, 1), [0, 255, 0, 255]);
    assert_eq!(pixel(&out, 4, 1), [0, 0, 255, 255]);
    assert_eq!(pixel(&out, 6, 0), [0; 4]);
    assert!(Image::from_scalar([usize::MAX, 2], &[], |_| [0; 4]).is_err());
    assert!(Image::from_scalar([1, 1], &[f64::NAN], |_| [0; 4]).is_err());
}
#[test]
fn aligned_blits_clip_source_rows_and_blend_translucent_texels() {
    let cpu = CpuRenderer::from_assets(&Default::default());
    let mut s = scene();
    s.draws.clear();
    s.background = [0, 0, 255, 255];
    for alpha in [128, 255] {
        let mut pixels = vec![[0, 255, 0, 255]; 6];
        pixels[4] = [255, 0, 0, alpha];
        let img = Image::rgba([3, 2], pixels).unwrap();
        for filter in [Sampling::Nearest, Sampling::Bilinear] {
            let layer = Layer::image(0, [-1., -1., 3., 2.], &img, filter);
            let mut out = vec![0; 128];
            cpu.render_layers(&s, &[layer], 8, 4, &mut out).unwrap();
            assert_eq!(pixel(&out, 0, 0), [alpha, 0, 255 - alpha, 255]);
            assert_eq!(pixel(&out, 1, 0), [0, 255, 0, 255]);
            assert_eq!(pixel(&out, 2, 0), s.background);
            assert_eq!(pixel(&out, 0, 1), s.background);
        }
    }
}

#[test]
fn opaque_bilinear_keeps_fractional_offsets_and_rounding() {
    let cpu = CpuRenderer::from_assets(&Default::default());
    let mut out = vec![0; 128];
    let img = Image::rgba([1, 2], vec![[255, 0, 3, 255], [0, 121, 122, 255]]).unwrap();
    let layer = Layer::image(1, [0., -0.5, 1., 2.], &img, Sampling::Bilinear);
    cpu.render_layers(&scene(), &[layer], 8, 4, &mut out)
        .unwrap();
    assert_eq!(pixel(&out, 0, 0), [128, 61, 63, 255]);
}

#[test]
fn bilinear_filters_premultiplied_pixels_without_dark_fringes() {
    let cpu = CpuRenderer::from_assets(&Default::default());
    let mut buf = vec![0; 128];
    let img = Image::rgba([2, 1], vec![[255, 0, 0, 0], [0, 0, 255, 255]]).unwrap();
    cpu.render_layers(
        &scene(),
        &[Layer::image(1, [0., 0., 3., 1.], &img, Sampling::Bilinear)],
        8,
        4,
        &mut buf,
    )
    .unwrap();
    assert_eq!(pixel(&buf, 1, 0), [0, 0, 255, 128]);
}
#[test]
fn point_batch_preserves_order_and_coverage() {
    let cpu = CpuRenderer::from_assets(&Default::default());
    let mut buf = vec![0; 128];
    let points = PointBatch::new(
        1.5,
        vec![
            ([2.5, 1.5], [0, 0, 255, 255]),
            ([2.5, 1.5], [255, 0, 0, 128]),
            ([-2., 2.], [0, 255, 0, 255]),
        ],
    )
    .unwrap();
    cpu.render_layers(&scene(), &[Layer::points(1, &points)], 8, 4, &mut buf)
        .unwrap();
    assert_eq!(pixel(&buf, 2, 1), [128, 0, 127, 255]);
    assert_eq!(pixel(&buf, 7, 0), [0; 4]);
    assert!((1..255).contains(&pixel(&buf, 1, 0)[3]));
    assert!(PointBatch::new(-1., vec![]).is_err());
    assert!(cpu
        .render_layers(&scene(), &[Layer::points(2, &points)], 8, 4, &mut buf)
        .is_err());
}
#[test]
fn device_image_uses_native_pixels_independent_of_view_scale() {
    let cpu = CpuRenderer::from_assets(&Default::default());
    let mut buf = vec![0; 16 * 8 * 4];
    let image = Image::rgba([2, 1], vec![[255; 4], [65, 105, 140, 255]]).unwrap();
    cpu.render_layers(
        &scene(),
        &[Layer::pixels(1, [-1, 7], &image)],
        16,
        8,
        &mut buf,
    )
    .unwrap();
    assert_eq!(buf[7 * 64..7 * 64 + 4], [65, 105, 140, 255]);
    assert_eq!(buf[7 * 64 + 4..7 * 64 + 8], [0; 4]);
}

#[test]
fn subpixel_dots_do_not_vanish_on_pixel_corners() {
    let cpu = CpuRenderer::from_assets(&Default::default());
    for p in [[5.5, 1.5], [5., 1.], [5.5, 1.], [5.2, 1.3]] {
        let mut out = vec![0; 128];
        let cloud = PointBatch::new(0.15, vec![(p, [255; 4])]).unwrap();
        cpu.render_layers(&scene(), &[Layer::points(1, &cloud)], 8, 4, &mut out)
            .unwrap();
        let alpha: u32 = out
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|x| x[0] > 0)
            .map(|p| p[3] as u32)
            .sum();
        assert!((16..=20).contains(&alpha), "alpha={alpha}");
    }
}
