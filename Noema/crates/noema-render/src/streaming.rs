use super::{bytes, holds::Holds, CpuRenderer, RendererBackend};
use noema_ir::ResolvedScene;
use rayon::prelude::*;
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
    let clock = noema_ir::FrameClock::new(ir.duration, fps)?;
    stream_frames(clock.frames, w, h, output, CHUNK_SIZE, |i, out| {
        let frame = noema_ir::eval(ir, clock.time(i).unwrap());
        backend.render_frame(&frame, w, h, out)
    })
}

fn stream_frames(
    n: usize,
    w: u32,
    h: u32,
    output: &mut impl Write,
    chunk_size: usize,
    draw: impl Fn(usize, &mut [u8]) -> Result<(), String> + Sync,
) -> Result<(), String> {
    let frame_bytes = bytes(w, h)?;
    if chunk_size == 0 {
        return Err("frame buffer count must be positive".into());
    }
    let mut slots = Vec::new();
    for _ in 0..chunk_size.min(n) {
        let mut buf = Vec::new();
        buf.try_reserve_exact(frame_bytes)
            .map_err(|e| format!("frame allocation failed: {e}"))?;
        buf.resize(frame_bytes, 0);
        slots.push(buf);
    }
    let render = |start, chunk: &mut [Vec<u8>]| {
        chunk
            .par_iter_mut()
            .enumerate()
            .try_for_each(|(offset, out)| draw(start + offset, out))
    };
    let mut write = |chunk: &[Vec<u8>]| {
        chunk.iter().try_for_each(|frame| {
            output
                .write_all(frame)
                .map_err(|e| format!("encoder input: {e}"))
        })
    };
    // Preserve the caller's Rayon pool when invoked from a worker. A worker
    // must never wait on a producer that needs that same pool to make progress.
    if n <= chunk_size || chunk_size < 2 || rayon::current_thread_index().is_some() {
        for start in (0..n).step_by(chunk_size) {
            let chunk = &mut slots[..(n - start).min(chunk_size)];
            render(start, chunk)?;
            write(chunk)?;
        }
        return Ok(());
    }

    // Split the existing frame budget between two reusable batches. Only the
    // caller touches the writer. Dropping its endpoints unblocks either send
    // or recv on an encoder failure, including when only one worker is available.
    std::thread::scope(|scope| {
        let (recycle, free) = std::sync::mpsc::sync_channel(2);
        let (ready, filled) = std::sync::mpsc::sync_channel(1);
        let second = slots.split_off(slots.len().div_ceil(2));
        recycle.send(slots).unwrap();
        recycle.send(second).unwrap();
        let producer = scope.spawn(move || -> Result<(), String> {
            let mut start = 0;
            while start < n {
                let Ok(mut batch) = free.recv() else { break };
                let count = (n - start).min(batch.len());
                render(start, &mut batch[..count])?;
                if ready.send((batch, count)).is_err() {
                    break;
                }
                start += count;
            }
            Ok(())
        });
        let consume = move || -> Result<(), String> {
            for (batch, count) in filled {
                write(&batch[..count])?;
                // A completed producer no longer needs the buffers.
                let _ = recycle.send(batch);
            }
            Ok(())
        };
        let written = consume();
        let rendered = producer.join().map_err(|_| "frame worker panicked")?;
        written.and(rendered)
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
    let clock = noema_ir::FrameClock::new(ir.duration, fps)?;
    let cpu = CpuRenderer::new(ir);
    let plan = VideoPlan {
        clock,
        scene: Some(ir),
        chapters: None,
    };
    encode_plan(plan, w, h, output, audio, profile, |i, out| {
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
    let clock = plan.clock;
    let frames = clock.frames;
    let fps = clock.fps;
    bytes(w, h)?;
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
    let render = stream_frames(
        if holds.frames.is_empty() {
            frames
        } else {
            holds.frames.len()
        },
        w,
        h,
        &mut child.stdin.take().ok_or("missing FFmpeg stdin")?,
        CHUNK_SIZE.min(rayon::current_num_threads().saturating_mul(2)),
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
    render?;
    temp.persist(output).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_in_order_including_partial_batches() {
        for n in [0, 1, 4, 5, 6, 17, 41] {
            let mut out = Vec::new();
            stream_frames(n, 1, 1, &mut out, 5, |i, frame| {
                frame.fill(i as u8);
                Ok(())
            })
            .unwrap();
            assert_eq!(out, (0..n).flat_map(|i| [i as u8; 4]).collect::<Vec<_>>());
        }
    }

    #[test]
    fn pipeline_propagates_both_failure_modes() {
        let failure = stream_frames(80, 1, 1, &mut Vec::new(), 4, |i, _| {
            if i == 13 {
                Err("draw failure".into())
            } else {
                Ok(())
            }
        });
        assert_eq!(failure.unwrap_err(), "draw failure");
        let mut sink = [0_u8; 12];
        let error =
            stream_frames(80, 1, 1, &mut sink.as_mut_slice(), 4, |_, _| Ok(())).unwrap_err();
        assert!(error.contains("encoder input"));
    }
}
