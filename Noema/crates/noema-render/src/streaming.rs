use super::{bytes, holds::Holds, CpuRenderer, RendererBackend};
use crate::{render_stream, StreamConfig, StreamReport};
use noema_ir::ResolvedScene;
use std::{
    ffi::OsString,
    io::{Read, Seek, Write},
    path::Path,
    process::{Command, Stdio},
};

pub const CHUNK_SIZE: usize = 32;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoProfile {
    H264,
    H264Hardware,
    H264_444,
    ProRes,
}

pub fn export_video_stream<R: RendererBackend>(
    ir: &ResolvedScene,
    backend: &R,
    fps: u32,
    w: u32,
    h: u32,
    output: &mut impl Write,
) -> Result<(), String> {
    export_video_stream_with_config(ir, backend, fps, w, h, output, StreamConfig::default())
        .map(|_| ())
}
pub fn export_video_stream_with_config<R: RendererBackend>(
    ir: &ResolvedScene,
    backend: &R,
    fps: u32,
    w: u32,
    h: u32,
    output: &mut impl Write,
    config: StreamConfig,
) -> Result<StreamReport, String> {
    let clock = noema_ir::FrameClock::new(ir.duration, fps)?;
    render_stream(clock.frames, w, h, output, config, |i, out| {
        let frame = noema_ir::eval(ir, clock.time(i).unwrap());
        backend.render_frame(&frame, w, h, out)
    })
}

pub fn video(
    ir: &ResolvedScene,
    w: u32,
    h: u32,
    fps: u32,
    output: &Path,
    audio: Option<&Path>,
    profile: VideoProfile,
) -> Result<(), String> {
    video_with_config(
        ir,
        w,
        h,
        fps,
        output,
        audio,
        profile,
        StreamConfig::default(),
    )
    .map(|_| ())
}

#[allow(clippy::too_many_arguments)]
pub fn video_with_config(
    ir: &ResolvedScene,
    w: u32,
    h: u32,
    fps: u32,
    output: &Path,
    audio: Option<&Path>,
    profile: VideoProfile,
    config: StreamConfig,
) -> Result<StreamReport, String> {
    let clock = noema_ir::FrameClock::new(ir.duration, fps)?;
    let cpu = CpuRenderer::new(ir);
    let plan = VideoPlan {
        clock,
        scene: Some(ir),
        chapters: None,
    };
    encode_plan_with_config(plan, w, h, output, audio, profile, config, |i, out| {
        cpu.render_frame(&noema_ir::eval(ir, clock.time(i).unwrap()), w, h, out)
    })
}

/// Encode a deterministic stream of complete RGBA frames, including custom overlays.
pub fn encode_frames(
    clock: noema_ir::FrameClock,
    w: u32,
    h: u32,
    output: &Path,
    audio: Option<&Path>,
    profile: VideoProfile,
    draw: impl Fn(usize, &mut [u8]) -> Result<(), String> + Sync,
) -> Result<(), String> {
    encode_plan(
        VideoPlan {
            clock,
            scene: None,
            chapters: None,
        },
        w,
        h,
        output,
        audio,
        profile,
        draw,
    )
}

/// Supply a scene only for an unmodified CPU render. Overlay callbacks use
/// encode_frames so they always see every sample, even during a visual hold.
pub struct VideoPlan<'a> {
    pub clock: noema_ir::FrameClock,
    pub scene: Option<&'a ResolvedScene>,
    /// Optional FFmetadata file with chapter markers for the finished movie.
    pub chapters: Option<&'a Path>,
}

pub fn encode_plan(
    plan: VideoPlan<'_>,
    w: u32,
    h: u32,
    output: &Path,
    audio: Option<&Path>,
    profile: VideoProfile,
    draw: impl Fn(usize, &mut [u8]) -> Result<(), String> + Sync,
) -> Result<(), String> {
    encode_plan_with_config(
        plan,
        w,
        h,
        output,
        audio,
        profile,
        StreamConfig::default(),
        draw,
    )
    .map(|_| ())
}

#[allow(clippy::too_many_arguments)]
pub fn encode_plan_with_config(
    plan: VideoPlan<'_>,
    w: u32,
    h: u32,
    output: &Path,
    audio: Option<&Path>,
    profile: VideoProfile,
    config: StreamConfig,
    draw: impl Fn(usize, &mut [u8]) -> Result<(), String> + Sync,
) -> Result<StreamReport, String> {
    let start = std::time::Instant::now();
    let clock = plan.clock;
    let frames = clock.frames;
    let fps = clock.fps;
    config.limits(frames, bytes(w, h)?)?;
    if matches!(profile, VideoProfile::H264 | VideoProfile::H264Hardware)
        && (!w.is_multiple_of(2) || !h.is_multiple_of(2))
    {
        return Err("H.264 4:2:0 requires even width and height".into());
    }
    let program = std::env::var_os("FFMPEG").unwrap_or_else(|| OsString::from("ffmpeg"));
    let mut cmd = Command::new(program);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-y",
        "-f",
        "rawvideo",
        "-pixel_format",
        "rgba",
        "-video_size",
        &format!("{w}x{h}"),
        "-framerate",
        &fps.to_string(),
        "-i",
        "pipe:0",
    ]);
    if let Some(a) = audio {
        cmd.arg("-i").arg(a);
    }
    if let Some(metadata) = plan.chapters {
        cmd.args(["-f", "ffmetadata", "-i"])
            .arg(metadata)
            .args(["-map_chapters", if audio.is_some() { "2" } else { "1" }]);
    }
    if audio.is_some() {
        cmd.args([
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-af",
            "apad",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-t",
            &format!("{:.12}", frames as f64 / fps as f64),
        ]);
    } else {
        cmd.args(["-map", "0:v:0", "-an"]);
    }
    let (codec, pixel, format) = match profile {
        VideoProfile::H264 => ("libx264", "yuv420p", "mp4"),
        VideoProfile::H264Hardware => (
            if cfg!(target_os = "macos") {
                "h264_videotoolbox"
            } else {
                "h264_nvenc"
            },
            "yuv420p",
            "mp4",
        ),
        VideoProfile::H264_444 => ("libx264", "yuv444p", "mp4"),
        VideoProfile::ProRes => ("prores_ks", "yuv444p10", "mov"),
    };
    // Explicit first conversion from full-range sRGB into nonlinear Y'CbCr 4:4:4,
    // then sRGB EOTF -> BT.709 OETF and final chroma subsampling in colorspace.
    let holds = match (plan.scene, audio, profile) {
        (Some(ir), None, VideoProfile::H264) => Holds::detect(ir, clock),
        _ => Holds::default(),
    };
    let mut filters=format!("scale=out_color_matrix=bt709:out_range=tv,format=yuv444p,colorspace=ispace=bt709:iprimaries=bt709:itrc=srgb:irange=tv:all=bt709:range=tv:format={pixel}");
    filters.push_str(&holds.filter);
    cmd.args(["-vf", &filters, "-c:v", codec]);
    match profile {
        VideoProfile::H264 | VideoProfile::H264_444 => {
            cmd.args(["-crf", "16", "-preset", "fast"]);
        }
        VideoProfile::H264Hardware => {
            cmd.args(["-b:v", "12M"]);
        }
        VideoProfile::ProRes => {
            cmd.args(["-profile:v", "4"]);
        }
    }
    cmd.args([
        "-color_primaries",
        "bt709",
        "-color_trc",
        "bt709",
        "-colorspace",
        "bt709",
        "-color_range",
        "tv",
        "-movflags",
        "+faststart",
        "-f",
        format,
    ]);
    let dir = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    let mut log = tempfile::tempfile().map_err(|e| e.to_string())?;
    let mut child = cmd
        .arg(temp.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(log.try_clone().map_err(|e| e.to_string())?)
        .spawn()
        .map_err(|e| format!("could not launch FFmpeg: {e}"))?;
    let render = render_stream(
        if holds.frames.is_empty() {
            frames
        } else {
            holds.frames.len()
        },
        w,
        h,
        &mut child.stdin.take().ok_or("missing FFmpeg stdin")?,
        config,
        |i, out| draw(holds.frames.get(i).copied().unwrap_or(i), out),
    );
    let status = child.wait().map_err(|e| format!("FFmpeg: {e}"))?;
    if !status.success() {
        log.rewind().map_err(|e| e.to_string())?;
        let mut message = String::new();
        log.take(65536)
            .read_to_string(&mut message)
            .map_err(|e| e.to_string())?;
        return Err(format!("FFmpeg exited {status}: {}", message.trim()));
    }
    let mut report = render?;
    temp.persist(output).map_err(|e| e.to_string())?;
    report.export_s = Some(start.elapsed().as_secs_f64());
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_in_order_including_partial_batches() {
        for n in [0, 1, 4, 5, 6, 17, 41] {
            let mut out = Vec::new();
            render_stream(
                n,
                1,
                1,
                &mut out,
                StreamConfig {
                    max_workers: 3,
                    ..Default::default()
                },
                |i, frame| {
                    frame.fill(i as u8);
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(out, (0..n).flat_map(|i| [i as u8; 4]).collect::<Vec<_>>());
        }
    }

    #[test]
    fn pipeline_propagates_both_failure_modes() {
        let failure = render_stream(
            80,
            1,
            1,
            &mut Vec::new(),
            StreamConfig::default(),
            |i, _| {
                if i == 13 {
                    Err("draw failure".into())
                } else {
                    Ok(())
                }
            },
        );
        assert_eq!(failure.unwrap_err(), "draw failure");
        let mut sink = [0_u8; 12];
        let error = render_stream(
            80,
            1,
            1,
            &mut sink.as_mut_slice(),
            StreamConfig::default(),
            |_, _| Ok(()),
        )
        .unwrap_err();
        assert!(error.contains("encoder input"));
    }
}
