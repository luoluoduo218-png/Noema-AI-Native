use super::{bytes, hold_ranges, CpuRenderer, RendererBackend};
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
    /// Same CRF, preset and scene-cut detection. Only the maximum GOP changes.
    H264LongGop,
    H264Hardware,
    H264_444,
    ProRes,
}

impl VideoProfile {
    fn codec(self) -> (&'static str, &'static str, &'static str) {
        match self {
            VideoProfile::H264 | VideoProfile::H264LongGop => ("libx264", "yuv420p", "mp4"),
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
        }
    }
    pub fn long_gop(fps: u32) -> u32 {
        fps.saturating_mul(12).clamp(250, 600)
    }
    fn max_gop(fps: u32) -> u32 {
        fps.saturating_mul(8)
    }
    /// Metadata for the exact selected profile. The target bitrate is not the measured rate.
    pub fn settings(self, fps: u32) -> serde_json::Value {
        use serde_json::json;
        let (codec, pixel, _) = self.codec();
        let mut v = json!({"codec":codec,"pixel_format":pixel,"color":"bt709"});
        match self {
            Self::H264 | Self::H264LongGop | Self::H264_444 => {
                v["preset"] = json!("fast");
                v["crf"] = json!(16);
                if self == Self::H264LongGop {
                    v["max_gop"] = json!(Self::long_gop(fps));
                }
            }
            Self::H264Hardware => {
                v["target_kbps"] = json!(12000);
                v["max_gop"] = json!(Self::max_gop(fps));
            }
            Self::ProRes => {
                v["profile"] = json!(4);
            }
        }
        v
    }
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
    config.limits(clock.frames, bytes(w, h)?)?;
    let holds = match (plan.scene, audio, profile) {
        (Some(ir), None, VideoProfile::H264 | VideoProfile::H264LongGop) => hold_ranges(ir, clock),
        _ => vec![],
    };
    let timing = schedule(&[ChapterInput { clock, holds }], profile)?;
    let samples = &timing.selections[0];
    let mut report = encode_pipe(plan, w, h, output, audio, profile, &timing.filter, |pipe| {
        render_stream(
            clock.frames - samples.skipped(),
            w,
            h,
            pipe,
            config,
            |i, out| draw(samples.local(i), out),
        )
    })?;
    report.export_s = Some(start.elapsed().as_secs_f64());
    Ok(report)
}

/// One local frame schedule in a continuous file. Leave holds empty for
/// custom drawing. Only pass ranges from hold_ranges for unmodified scenes.
pub struct ChapterInput {
    pub clock: noema_ir::FrameClock,
    pub holds: Vec<(usize, usize)>,
}

// For each verified hold, remember its compressed start and cumulative
// offset. This supports out-of-order callbacks without a frame-sized table.
#[derive(Clone, Default)]
struct Samples(Vec<(usize, usize)>);
impl Samples {
    fn skipped(&self) -> usize {
        self.0.last().map_or(0, |e| e.1)
    }
    fn local(&self, i: usize) -> usize {
        let n = self.0.partition_point(|&(start, _)| start <= i);
        if n == 0 {
            i
        } else {
            i + self.0[n - 1].1
        }
    }
    fn skip(&mut self, a: usize, b: usize) {
        let start = a - self.skipped();
        self.0.push((start, b - start));
    }
}

struct Schedule {
    clock: noema_ir::FrameClock,
    selections: Vec<Samples>,
    filter: String,
}
fn schedule(chapters: &[ChapterInput], profile: VideoProfile) -> Result<Schedule, String> {
    let fps = chapters.first().ok_or("no chapters")?.clock.fps;
    let mut total = 0usize;
    let mut skipped = 0usize;
    let mut filter = String::new();
    let mut selections = vec![Samples::default(); chapters.len()];
    let mut best = std::collections::BinaryHeap::new();
    for (i, c) in chapters.iter().enumerate() {
        let n = c.clock.frames;
        if c.clock.fps != fps || n == 0 {
            return Err("expected one frame rate across chapters".into());
        }
        let end = total.checked_add(n).ok_or("movie too long")?;
        let mut previous = 0;
        for &(a, b) in &c.holds {
            if a <= previous || b <= a || b > n {
                return Err("invalid redundant sample range".into());
            }
            previous = b;
            let b = b.min(n - 1);
            if b > a && matches!(profile, VideoProfile::H264 | VideoProfile::H264LongGop) {
                best.push((std::cmp::Reverse(b - a), total + a, i, a, b));
                if best.len() > super::holds::MAX_GAPS {
                    best.pop();
                }
            }
        }
        total = end;
    }
    let mut spans = best.into_vec();
    spans.sort_unstable_by_key(|s| s.1);
    for (_, offset, i, a, b) in spans {
        if filter.is_empty() {
            filter.push_str(",setpts='N");
        }
        selections[i].skip(a, b);
        filter.push_str(&format!("+{}*gte(N,{})", b - a, offset - skipped));
        skipped += b - a;
    }
    if !filter.is_empty() {
        filter.push_str(&format!("',fps=fps={fps}:round=near"));
    }
    let clock = noema_ir::FrameClock::new(total as f64 / fps as f64, fps)?;
    if clock.frames != total {
        return Err("movie length not representable".into());
    }
    Ok(Schedule {
        clock,
        selections,
        filter,
    })
}

/// Time, memory budget and scratch requirements may differ by chapter.
/// A chapter is loaded just before its parallel frame stream and dropped
/// before the next one. Only one FFmpeg process and one movie are created.
#[allow(clippy::too_many_arguments)]
pub fn encode_chapters<T: Sync>(
    chapters: &[ChapterInput],
    w: u32,
    h: u32,
    output: &Path,
    markers: Option<&Path>,
    profile: VideoProfile,
    mut observer: Option<&mut dyn FnMut(usize, crate::FrameTiming) -> Result<(), String>>,
    mut load: impl FnMut(usize) -> Result<(T, StreamConfig), String>,
    draw: impl Fn(&T, usize, &mut [u8]) -> Result<(), String> + Sync,
) -> Result<Vec<StreamReport>, String> {
    let Schedule {
        clock,
        selections,
        filter,
    } = schedule(chapters, profile)?;
    let plan = VideoPlan {
        clock,
        scene: None,
        chapters: markers,
    };
    let start = std::time::Instant::now();
    let mut startup = 0.;
    let mut submitted = None;
    let mut reports = encode_pipe(plan, w, h, output, None, profile, &filter, |pipe| {
        startup = start.elapsed().as_secs_f64();
        let mut reports = Vec::with_capacity(chapters.len());
        let mut recycle = Vec::new();
        for (i, c) in chapters.iter().enumerate() {
            let opening = std::time::Instant::now();
            let (program, config) = load(i)?;
            let sampled = &selections[i];
            let n = c.clock.frames - sampled.skipped();
            let load_s = opening.elapsed().as_secs_f64();
            let local = |j: usize| sampled.local(j);
            let draw_frame = |j, buf: &mut [u8]| draw(&program, local(j), buf);
            let mut observe = observer.as_mut().map(|notify| {
                move |mut event: crate::FrameTiming| {
                    event.frame = local(event.frame);
                    notify(i, event)
                }
            });
            let mut report = super::pipeline::stream(
                n,
                w,
                h,
                pipe,
                config,
                draw_frame,
                observe.as_mut().map(|f| f as &mut dyn FnMut(_) -> _),
                &mut recycle,
            )?;
            report.load_s = load_s;
            reports.push(report);
        }
        submitted = Some(std::time::Instant::now());
        Ok(reports)
    })?;
    // The single encoder spans the entire film. Attribute process setup
    // only to the first chapter and final drain/persist only to the last.
    reports.first_mut().unwrap().startup_s = startup;
    reports.last_mut().unwrap().drain_s = submitted.unwrap().elapsed().as_secs_f64();
    Ok(reports)
}

#[allow(clippy::too_many_arguments)]
fn encode_pipe<T>(
    plan: VideoPlan<'_>,
    w: u32,
    h: u32,
    output: &Path,
    audio: Option<&Path>,
    profile: VideoProfile,
    timing: &str,
    write: impl FnOnce(&mut std::process::ChildStdin) -> Result<T, String>,
) -> Result<T, String> {
    bytes(w, h)?;
    let clock = plan.clock;
    let frames = clock.frames;
    let fps = clock.fps;
    if matches!(
        profile,
        VideoProfile::H264 | VideoProfile::H264LongGop | VideoProfile::H264Hardware
    ) && (!w.is_multiple_of(2) || !h.is_multiple_of(2))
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
    let (codec, pixel, format) = profile.codec();
    // Explicit first conversion from full-range sRGB into nonlinear Y'CbCr 4:4:4,
    // then sRGB EOTF -> BT.709 OETF and final chroma subsampling in colorspace.
    let mut filters=format!("scale=out_color_matrix=bt709:out_range=tv,format=yuv444p,colorspace=ispace=bt709:iprimaries=bt709:itrc=srgb:irange=tv:all=bt709:range=tv:format={pixel}");
    filters.push_str(timing);
    cmd.args(["-vf", &filters, "-c:v", codec]);
    match profile {
        VideoProfile::H264 | VideoProfile::H264LongGop | VideoProfile::H264_444 => {
            cmd.args(["-crf", "16", "-preset", "fast"]);
            if profile == VideoProfile::H264LongGop {
                cmd.args(["-g", &VideoProfile::long_gop(fps).to_string()]);
            }
        }
        VideoProfile::H264Hardware => {
            // Avoid frequent independent pictures on hardware encoders.
            // Keep the existing rate target and allow earlier scene cuts.
            cmd.args(["-b:v", "12M", "-g", &VideoProfile::max_gop(fps).to_string()]);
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
    let render = write(&mut child.stdin.take().ok_or("missing FFmpeg stdin")?);
    if render.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| format!("FFmpeg: {e}"))?;
    if !status.success() {
        log.rewind().map_err(|e| e.to_string())?;
        let mut message = String::new();
        log.take(65536)
            .read_to_string(&mut message)
            .map_err(|e| e.to_string())?;
        if !message.trim().is_empty() || render.is_ok() {
            return Err(format!("FFmpeg exited {status}: {}", message.trim()));
        }
    }
    let report = render?;
    temp.persist(output).map_err(|e| e.to_string())?;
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

#[cfg(test)]
mod schedule_tests {
    use super::*;
    #[test]
    fn gaps_shift_indices_and_keep_both_ends() {
        let clock = noema_ir::FrameClock::new(1., 24).unwrap();
        let plan = schedule(
            &[ChapterInput {
                clock,
                holds: vec![(1, 8), (11, 24)],
            }],
            VideoProfile::H264,
        )
        .unwrap();
        let samples = &plan.selections[0];
        assert_eq!(clock.frames - samples.skipped(), 5);
        assert_eq!([4, 0, 2, 3, 1].map(|i| samples.local(i)), [23, 0, 9, 10, 8]);
        assert_eq!(
            plan.filter,
            ",setpts='N+7*gte(N,1)+12*gte(N,4)',fps=fps=24:round=near"
        );
    }

    #[test]
    fn late_long_hold_beats_short_early_gaps_and_keeps_chapter_anchors() {
        let clock = noema_ir::FrameClock::new(20., 30).unwrap();
        let inputs = [
            ChapterInput {
                clock,
                holds: (0..64).map(|i| (8 * i + 1, 8 * i + 6)).collect(),
            },
            ChapterInput {
                clock,
                holds: vec![(1, 600)],
            },
        ];
        let plan = schedule(&inputs, VideoProfile::H264LongGop).unwrap();
        assert_eq!(plan.selections[0].0.len(), 63);
        assert_eq!(plan.selections[0].local(186), 496);
        assert_eq!(plan.selections[0].local(187), 502);
        assert_eq!(plan.selections[1].local(1), 599);
        assert!(plan.filter.contains("+598*gte(N,286)"));
        assert_eq!(plan.clock.frames, 1200);
        assert!(schedule(&inputs, VideoProfile::H264Hardware)
            .unwrap()
            .filter
            .is_empty());
        let bad = ChapterInput {
            clock,
            holds: vec![(3, 8), (7, 11)],
        };
        assert!(schedule(&[bad], VideoProfile::H264).is_err());
    }
}
