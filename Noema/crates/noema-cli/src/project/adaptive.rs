//! Content hints from the existing contact sheet. Never use a thumbnail to
//! discard a frame, change resolution, relax CRF, or replace a math check.
use super::*;
use media::{H, W};
use noema_render::VideoProfile;

pub(super) fn sample(rgba: &[u8], count: usize) -> Json {
    if count < 3 {
        return Json::Null;
    }
    let width = W as usize;
    let pixel = |x: usize, y: usize, j: usize| {
        let i = 4 * ((3 * y + j) * width + x);
        &rgba[i..i + 3]
    };
    let diff =
        |a: &[u8], b: &[u8], limit: u8| a.iter().zip(b).any(|(&x, &y)| x.abs_diff(y) > limit);
    let (mut change, mut detail, mut n) = (0usize, 0usize, 0usize);
    for y in (1..H as usize).step_by(6) {
        for x in (1..width).step_by(6) {
            let mid = pixel(x, y, 1);
            change += usize::from(diff(pixel(x, y, 0), mid, 12) || diff(mid, pixel(x, y, 2), 12));
            detail +=
                usize::from(diff(mid, pixel(x - 1, y, 1), 32) || diff(mid, pixel(x, y - 1, 1), 32));
            n += 1;
        }
    }
    json!({"change_pm":change*1000/n,"edges_pm":detail*1000/n})
}

pub(super) fn select(
    p: &Project,
    rows: &[Json],
    inputs: &[noema_render::ChapterInput],
) -> (VideoProfile, Json) {
    let baseline = p.encoder.profile();
    if p.encoder != Encoder::Adaptive {
        return (baseline, baseline.settings(p.fps));
    }
    let (mut total, mut quiet, mut holds, mut dense) = (0u64, 0u64, 0u64, 0u64);
    for (row, input) in rows.iter().zip(inputs) {
        let n = input.clock.frames as u64;
        total += n;
        let held = input
            .holds
            .iter()
            .map(|&(a, b)| b.min(n as usize - 1).saturating_sub(a) as u64)
            .sum::<u64>()
            .min(n);
        holds += held;
        let motion = row["content"]["change_pm"].as_u64().unwrap_or(1000);
        let edges = row["content"]["edges_pm"].as_u64().unwrap_or(1000);
        if motion <= 15 {
            quiet += n
        }
        if edges > 140 || motion > 150 {
            dense += n
        }
    }
    // Conservative default. Retain normal scene cuts on both paths.
    let limit = VideoProfile::long_gop(p.fps);
    let reason = if limit <= 250 || total <= 250 {
        "short_or_low_fps"
    } else if dense > 0 {
        "motion_or_detail"
    } else if holds * 100 >= total * 35 {
        "verified_holds"
    } else if quiet * 100 >= total * 90 {
        "quiet_previews"
    } else {
        "mixed_content"
    };
    let profile = if matches!(reason, "verified_holds" | "quiet_previews") {
        VideoProfile::H264LongGop
    } else {
        baseline
    };
    let mut settings = profile.settings(p.fps);
    settings["adaptive"] = json!({"strategy":if profile==baseline{"standard"}else{"long_gop"},"reason":reason,"verified_hold_frames":holds,"quiet_chapter_frames":quiet});
    (profile, settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adaptive_keeps_quality_and_falls_back_on_motion_detail_or_missing_samples() {
        let p = Project::resolve(json!({"kind":"rotation","seconds":12}), None).unwrap();
        let inputs = [noema_render::ChapterInput {
            clock: FrameClock::new(12., 30).unwrap(),
            holds: vec![],
        }];
        let pick = |row| select(&p, &[row], &inputs);
        let (profile, settings) = pick(json!({"content":{"edges_pm":30,"change_pm":12}}));
        assert_eq!(profile, VideoProfile::H264LongGop);
        assert_eq!(settings["max_gop"], 360);
        for field in ["color", "pixel_format", "crf", "preset", "codec"] {
            assert_eq!(settings[field], VideoProfile::H264.settings(30)[field]);
        }
        for row in [
            Json::Null,
            json!({"content":{"change_pm":230,"edges_pm":8}}),
            json!({"content":{"change_pm":1,"edges_pm":180}}),
        ] {
            assert_eq!(pick(row).0, VideoProfile::H264);
        }
        let mut fixed = p;
        fixed.encoder = Encoder::H264;
        assert_eq!(
            select(
                &fixed,
                &[json!({"content":{"edges_pm":5,"change_pm":1}})],
                &inputs
            )
            .0,
            VideoProfile::H264
        );
    }
}
