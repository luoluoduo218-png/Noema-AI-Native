use noema_ir::{Draw, Key, ResolvedScene, Shape, Track, VisualInstanceId};
use noema_render::{draw_mask, export_video_stream, rgba, CpuRenderer};
fn scene() -> ResolvedScene {
    serde_json::from_value(serde_json::json!({"ir_schema_version":1,"frame_semantics":{"entities":{},"ticks":{}},"dsl_version":"0.2","name":"probe","seed":1,"content_hash":"","font_manifest_sha256":"","viewport":[32,32],"background":[18,25,41,255],"duration":1,"beats":[],"cues":[],"phrase_barriers":[],"camera_track":[],"assets":{},"tracks":[],"diagnostics":[]})).unwrap()
}
fn draw(name: &str, layer: i32, shape: Shape, color: [u8; 4]) -> Draw {
    Draw {
        camera_origin: None,
        screen_offset: [0., 0.],
        id: VisualInstanceId {
            math_id: name.into(),
            instance_path: name.into(),
        },
        layer,
        shape,
        color,
        opacity: 1.,
        semantic: "geometry".into(),
    }
}
fn track(d: Draw) -> Track {
    Track {
        keys: vec![
            Key {
                time: 0.,
                draw: d.clone(),
            },
            Key { time: 1., draw: d },
        ],
    }
}
fn pixel(data: &[u8], x: usize, y: usize) -> [u8; 4] {
    data[(y * 32 + x) * 4..(y * 32 + x) * 4 + 4]
        .try_into()
        .unwrap()
}
fn triangle(z: f64) -> Shape {
    Shape::Mesh {
        vertices: vec![[4., 4., z], [28., 4., z], [4., 28., z]],
        faces: vec![[0, 1, 2]],
    }
}

#[test]
fn depth_spans_mesh_layers_with_vectors_in_paint_order() {
    let mut ir = scene();
    ir.tracks
        .push(track(draw("front", 0, triangle(0.), [255, 0, 0, 255])));
    ir.tracks.push(track(draw(
        "hud",
        1,
        Shape::Rect {
            rect: [5., 5., 4., 4.],
            radius: 0.,
        },
        [0, 255, 0, 255],
    )));
    ir.tracks
        .push(track(draw("back", 2, triangle(1.), [0, 0, 255, 255])));
    let frame = rgba(&ir, 0., 32, 32).unwrap();
    assert_eq!(pixel(&frame, 11, 11), [255, 0, 0, 255]);
    assert_eq!(pixel(&frame, 6, 6), [0, 255, 0, 255]);
}

#[test]
fn rotated_grid_resolves_half_coverage_over_translucent_background() {
    let mut ir = scene();
    ir.background = [0, 0, 255, 128];
    ir.tracks
        .push(track(draw("mesh", 0, triangle(0.), [255, 0, 0, 255])));
    let frame = rgba(&ir, 0., 32, 32).unwrap();
    // Two of four sample positions lie inside x+y <= 32 in this pixel.
    assert_eq!(pixel(&frame, 15, 16), [170, 0, 85, 192]);
}

#[test]
fn triangle_keeps_a_sample_exactly_on_its_inclusive_edge() {
    let mut ir = scene();
    ir.background = [0, 0, 255, 255];
    let shape = Shape::Mesh {
        vertices: vec![[12.875, 4., 0.], [28., 4., 0.], [12.875, 28., 0.]],
        faces: vec![[0, 1, 2]],
    };
    ir.tracks
        .push(track(draw("edge", 0, shape, [255, 0, 0, 255])));
    let frame = rgba(&ir, 0., 32, 32).unwrap();
    assert_eq!(pixel(&frame, 12, 9), [64, 0, 191, 255]);
}

#[test]
fn transparent_stroke_blends_once_after_a_hidden_segment_across_tiles() {
    let mut ir = scene();
    ir.tracks
        .push(track(draw("surface", 0, triangle(0.), [0, 0, 255, 255])));
    let stroke = Shape::SurfaceCurve {
        points: vec![
            [5., 8.5, 1.],
            [24., 8.5, 1.],
            [24., 8.5, -1.],
            [5., 8.5, -1.],
            [24., 8.5, -1.],
        ],
        width: 2.,
        depth_bias: 0.,
    };
    ir.tracks
        .push(track(draw("stroke", 1, stroke, [255, 0, 0, 128])));
    let frame = rgba(&ir, 0., 32, 32).unwrap();
    for x in [9, 15, 16, 18] {
        assert_eq!(pixel(&frame, x, 8), [128, 0, 127, 255]);
    }
}

#[test]
fn translucent_triangles_blend_back_to_front_and_test_opaque_depth() {
    let mut ir = scene();
    for (id, z, color) in [
        ("b-near", 0., [255, 0, 0, 128]),
        ("a-middle", 1., [0, 255, 0, 128]),
        ("c-hidden", 3., [255, 255, 255, 128]),
        ("d-opaque", 2., [0, 0, 255, 255]),
    ] {
        ir.tracks.push(track(draw(id, 0, triangle(z), color)));
    }
    let frame = rgba(&ir, 0., 32, 32).unwrap();
    assert_eq!(pixel(&frame, 10, 10), [128, 64, 63, 255]);
}

#[test]
fn intersecting_triangles_resolve_depth_at_each_sample() {
    let mut ir = scene();
    let sloping = Shape::Mesh {
        vertices: vec![[4., 4., -1.], [28., 4., 1.], [4., 28., -1.]],
        faces: vec![[0, 1, 2]],
    };
    ir.tracks
        .push(track(draw("level", 0, triangle(0.), [0, 0, 255, 255])));
    ir.tracks
        .push(track(draw("sloping", 0, sloping, [255, 0, 0, 255])));
    let frame = rgba(&ir, 0., 32, 32).unwrap();
    assert_eq!(pixel(&frame, 10, 8), [255, 0, 0, 255]);
    assert_eq!(pixel(&frame, 20, 8), [0, 0, 255, 255]);
}

#[test]
fn a_surface_curve_uses_its_own_depth_bias() {
    let mut ir = scene();
    ir.tracks
        .push(track(draw("surface", 0, triangle(0.), [255, 0, 0, 255])));
    for (name, y, z) in [("surface-curve", 8., 0.01), ("hidden-curve", 12., 1.)] {
        let curve = Shape::SurfaceCurve {
            points: vec![[5., y, z], [24., y, z]],
            width: 3.,
            depth_bias: 0.02,
        };
        ir.tracks
            .push(track(draw(name, 1, curve, [0, 255, 0, 255])));
    }
    let frame = rgba(&ir, 0., 32, 32).unwrap();
    assert_eq!(pixel(&frame, 10, 8), [0, 255, 0, 255]);
    assert_eq!(pixel(&frame, 10, 12), [255, 0, 0, 255]);
}

#[test]
fn surface_lighting_interpolates_normals_and_vertex_albedo_inside_one_triangle() {
    let mut ir = scene();
    let mesh = Shape::LitMesh {
        vertices: vec![[4., 4., 0.], [28., 4., 0.], [4., 28., 0.]],
        faces: vec![[0, 1, 2]],
        normals: vec![[0., 0., -1.], [0., 0., 1.], [0., 0., -1.]],
        vertex_colors: vec![[230, 100, 100], [230, 100, 100], [100, 230, 100]],
    };
    ir.tracks
        .push(track(draw("lit", 0, mesh, [255, 255, 255, 255])));
    let frame = rgba(&ir, 0., 32, 32).unwrap();
    let left = pixel(&frame, 7, 7);
    let dark = pixel(&frame, 21, 7);
    let green = pixel(&frame, 7, 21);
    assert!(left[0] > dark[0] + 45);
    assert!(left[0] > left[1] && green[1] > green[0]);
}
#[test]
fn alpha_and_cropped_masks_match_screen_coverage() {
    let mut ir = scene();
    let d = draw(
        "d",
        0,
        Shape::Circle {
            center: [16., 16.],
            radius: 7.,
        },
        [255; 4],
    );
    ir.tracks.push(track(d.clone()));
    ir.background = [0; 4];
    let rgba = rgba(&ir, 0., 32, 32).unwrap();
    let (w, h, mask) = draw_mask(&ir, &d, [6., 7., 20., 19.], 1.).unwrap();
    assert_eq!((w, h), (20, 19));
    for y in 0..19 {
        for x in 0..20 {
            assert_eq!(mask[y * 20 + x], pixel(&rgba, x + 6, y + 7)[3]);
        }
    }
}
#[test]
fn parallel_chunks_follow_sequential_frame_order() {
    let mut ir = scene();
    let mut d = draw(
        "circle",
        0,
        Shape::Circle {
            center: [3., 16.],
            radius: 3.,
        },
        [255; 4],
    );
    let mut t = track(d.clone());
    d.shape = Shape::Circle {
        center: [29., 16.],
        radius: 3.,
    };
    t.keys[1].draw = d;
    ir.tracks.push(t);
    let mut raw = Vec::new();
    export_video_stream(&ir, &CpuRenderer::new(&ir), 35, 32, 32, &mut raw).unwrap();
    let (frames, trailing) = raw.as_chunks::<{ 32 * 32 * 4 }>();
    assert!(trailing.is_empty());
    assert_eq!(frames.len(), 35);
    for (i, b) in frames.iter().enumerate() {
        assert_eq!(b.as_slice(), rgba(&ir, i as f64 / 35., 32, 32).unwrap());
    }
}
#[cfg(feature = "gpu")]
#[test]
fn gpu_depth_test_and_vector_overlay() {
    let mut ir = scene();
    let mesh = |z| Shape::Mesh {
        vertices: vec![[2., 2., z], [30., 2., z], [2., 30., z]],
        faces: vec![[0, 1, 2]],
    };
    ir.tracks
        .push(track(draw("first", 0, mesh(0.), [235, 33, 22, 255])));
    ir.tracks
        .push(track(draw("second", 0, mesh(1.), [13, 161, 41, 255])));
    ir.tracks.push(track(draw(
        "hud",
        1,
        Shape::Rect {
            rect: [4., 4., 5., 5.],
            radius: 0.,
        },
        [70, 160, 250, 255],
    )));
    let gpu = noema_render::GpuRenderer::new(&ir).unwrap();
    let frame = gpu.rgba(&noema_ir::eval(&ir, 0.), 32, 32).unwrap();
    let cpu = rgba(&ir, 0., 32, 32).unwrap();
    assert_eq!(pixel(&cpu, 12, 12), pixel(&frame, 12, 12));
    assert_eq!(pixel(&frame, 6, 6), [70, 160, 250, 255]);
    assert_eq!(pixel(&frame, 12, 12), [235, 33, 22, 255]);
    assert_eq!(pixel(&frame, 31, 31), ir.background);
}

#[test]
fn hold_elision_preserves_every_decoded_sample_and_caption_boundary() {
    use noema_render::{encode_frames, encode_plan, RendererBackend, VideoPlan, VideoProfile};
    use std::{
        process::Command,
        sync::atomic::{AtomicUsize, Ordering},
    };
    let ffmpeg = std::env::var_os("FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    if Command::new(&ffmpeg).arg("-version").output().is_err() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let mut ir = scene();
    let marker = draw(
        "fixed",
        0,
        Shape::Circle {
            center: [12., 12.],
            radius: 6.,
        },
        [88, 120, 222, 255],
    );
    let mut moving = marker.clone();
    moving.shape = Shape::Circle {
        center: [23., 21.],
        radius: 5.,
    };
    ir.tracks.push(Track {
        keys: vec![
            Key {
                time: 0.,
                draw: marker.clone(),
            },
            Key {
                time: 0.31,
                draw: marker,
            },
            Key {
                time: 0.62,
                draw: moving.clone(),
            },
            Key {
                time: 1.,
                draw: moving,
            },
        ],
    });
    ir.captions.push(noema_ir::CaptionSpan {
        start: 0.72,
        end: 0.87,
        text: "flash".into(),
        lines: vec![draw(
            "flash",
            4,
            Shape::Rect {
                rect: [2., 2., 27., 6.],
                radius: 0.,
            },
            [255, 255, 255, 255],
        )],
    });
    let cpu = CpuRenderer::new(&ir);
    let clock = noema_ir::FrameClock::new(1., 60).unwrap();
    let run = |fast: bool| {
        let output = tmp.path().join(if fast { "holds.mp4" } else { "full.mp4" });
        let draws = AtomicUsize::new(0);
        let frame = |i, buf: &mut [u8]| {
            draws.fetch_add(1, Ordering::Relaxed);
            cpu.render_frame(&noema_ir::eval(&ir, clock.time(i).unwrap()), 32, 32, buf)
        };
        if fast {
            encode_plan(
                VideoPlan {
                    clock,
                    scene: Some(&ir),
                    chapters: None,
                },
                32,
                32,
                &output,
                None,
                VideoProfile::H264,
                frame,
            )
            .unwrap();
            assert!(draws.load(Ordering::Relaxed) < 42);
        } else {
            encode_frames(clock, 32, 32, &output, None, VideoProfile::H264, frame).unwrap();
            assert_eq!(draws.load(Ordering::Relaxed), 60);
        }
        let decode = Command::new(&ffmpeg)
            .args(["-v", "error", "-i"])
            .arg(output)
            .args([
                "-fps_mode",
                "passthrough",
                "-pix_fmt",
                "rgba",
                "-f",
                "rawvideo",
                "-",
            ])
            .output()
            .unwrap();
        assert!(decode.status.success());
        assert_eq!(decode.stdout.len(), 60 * 32 * 32 * 4);
        decode.stdout
    };
    assert!(run(false) == run(true), "decoded samples differed");
}

#[test]
fn rectangular_surface_grid_matches_depth_tested_explicit_topology() {
    let mut a = scene();
    let vertices = vec![
        [0., 0., 1.],
        [16., 0., 2.],
        [32., 0., 0.],
        [0., 32., 0.],
        [16., 32., 1.],
        [32., 32., 0.],
    ];
    let vertex_colors = vec![
        [80, 20, 150],
        [110, 200, 190],
        [70, 20, 120],
        [250, 80, 0],
        [0, 80, 255],
        [50, 120, 10],
    ];
    let normals = vec![[0., 0., -1.]; 6];
    let mesh = Shape::LitMesh {
        vertices: vertices.clone(),
        normals: normals.clone(),
        vertex_colors: vertex_colors.clone(),
        faces: vec![[0, 1, 3], [1, 4, 3], [1, 2, 4], [2, 5, 4]],
    };
    let grid = Shape::Grid {
        size: [3, 2],
        vertices,
        normals,
        vertex_colors,
    };
    a.tracks
        .push(track(draw("first", 0, triangle(0.75), [255, 0, 0, 255])));
    let mut b = a.clone();
    a.tracks.push(track(draw("field", 1, mesh, [255; 4])));
    b.tracks.push(track(draw("field", 1, grid, [255; 4])));
    for t in [0., 0.5, 1.] {
        assert_eq!(rgba(&a, t, 32, 32).unwrap(), rgba(&b, t, 32, 32).unwrap());
    }
    let Shape::Grid { size, .. } = &mut b.tracks[1].keys[0].draw.shape else {
        unreachable!()
    };
    *size = [3, 3];
    assert!(rgba(&b, 0., 32, 32).is_err());
}

#[test]
fn grid_builder_derives_finite_camera_normals_and_validates_attributes() {
    let v: Vec<_> = (0..6)
        .map(|k| [(k % 3) as f64, (k / 3) as f64, 0.])
        .collect();
    assert!(Shape::lit_grid([2, 2], v.clone(), vec![]).is_err());
    assert!(Shape::lit_grid([3, 2], v.clone(), vec![[255; 3]; 4]).is_err());
    let Shape::Grid { normals, .. } = Shape::lit_grid([3, 2], v, Vec::new()).unwrap() else {
        unreachable!()
    };
    assert_eq!(normals, vec![[0., 0., -1.]; 6]);
    let Shape::Grid { normals, .. } = Shape::lit_grid([2, 2], vec![[42.; 3]; 4], vec![]).unwrap()
    else {
        unreachable!()
    };
    assert!(normals.iter().flatten().all(|x| x.is_finite()));
}

#[test]
fn extracted_isoline_obeys_occlusion_and_retains_antialiasing() {
    let mut ir = scene();
    let surface = triangle(1.);
    let path = surface
        .surface_contours(&[0., 0., 24.], &[4.5])
        .unwrap()
        .remove(0);
    ir.tracks
        .push(track(draw("surface", 0, surface, [0, 0, 255, 255])));
    ir.tracks.push(track(draw(
        "isolines",
        1,
        path.into_curve(2., 0.001),
        [255, 255, 255, 255],
    )));
    let front = Shape::Mesh {
        vertices: vec![[11., 5., 0.], [17., 5., 0.], [14., 16., 0.]],
        faces: vec![[0, 1, 2]],
    };
    ir.tracks
        .push(track(draw("occluder", 2, front, [255, 0, 0, 255])));
    let frame = rgba(&ir, 0., 32, 32).unwrap();
    assert_eq!(pixel(&frame, 8, 8), [255; 4]);
    assert_eq!(pixel(&frame, 13, 8), [255, 0, 0, 255]);
    assert_eq!(pixel(&frame, 18, 8), [255; 4]);
    let edge = pixel(&frame, 8, 7);
    assert!(edge[0] > 0 && edge[0] < 255 && edge[2] == 255);
}
