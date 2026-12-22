use noema_render::{render_stream, StreamConfig};
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn stream_bounds_in_flight_rgba_and_declared_worker_scratch() {
    let cfg = StreamConfig {
        max_workers: 8,
        budget_bytes: 2 * (48 + 16),
        scratch_per_worker: 16,
    };
    let mut data = Vec::new();
    let result = render_stream(29, 4, 3, &mut data, cfg, |i, buf| {
        if i == 0 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        buf.fill(i as u8);
        Ok(())
    })
    .unwrap();
    assert_eq!(result.frames, 29);
    assert!(result.workers <= 2 && result.rgba_bytes + result.workers * 16 <= 128);
    assert_eq!(data, (0..29u8).flat_map(|i| [i; 48]).collect::<Vec<_>>());
}
#[test]
fn impossible_budget_does_not_call_the_renderer() {
    let called = AtomicUsize::new(0);
    let cfg = StreamConfig {
        max_workers: 1,
        budget_bytes: 63,
        scratch_per_worker: 0,
    };
    let r = render_stream(10, 4, 4, &mut Vec::new(), cfg, |_, _| {
        called.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    assert!(r.is_err());
    assert_eq!(called.load(Ordering::SeqCst), 0);
}
#[test]
fn limited_stream_handles_worker_error_and_short_writer() {
    let cfg = StreamConfig {
        max_workers: 3,
        budget_bytes: 1024,
        scratch_per_worker: 0,
    };
    let err = render_stream(20, 2, 2, &mut Vec::new(), cfg, |i, _| {
        if i == 4 {
            Err("render failed".into())
        } else {
            Ok(())
        }
    });
    assert_eq!(err.unwrap_err(), "render failed");
    let mut buf = [0; 17];
    assert!(render_stream(30, 2, 2, &mut buf.as_mut_slice(), cfg, |_, _| Ok(())).is_err());
    let one = StreamConfig {
        budget_bytes: 16,
        ..cfg
    };
    let mut data = Vec::new();
    render_stream(10, 2, 2, &mut data, one, |i, b| {
        b.fill(i as u8);
        Ok(())
    })
    .unwrap();
    assert_eq!(data.len(), 160);
}

#[test]
fn too_large_for_a_declared_share_cannot_start_ffmpeg() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("test.mp4");
    std::fs::write(&path, b"prior").unwrap();
    let cfg = StreamConfig {
        max_workers: 4,
        budget_bytes: 2 * 1024,
        scratch_per_worker: 1,
    }
    .shared(2);
    let err = noema_render::encode_plan_with_config(
        noema_render::VideoPlan {
            clock: noema_ir::FrameClock::new(1., 1).unwrap(),
            scene: None,
            chapters: None,
        },
        16,
        16,
        &path,
        None,
        noema_render::VideoProfile::H264,
        cfg,
        |_, _| panic!("over budget"),
    )
    .unwrap_err();
    assert!(err.contains("1025 bytes"), "{err}");
    assert_eq!(std::fs::read(&path).unwrap(), b"prior");
}
