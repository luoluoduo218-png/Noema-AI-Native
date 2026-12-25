//! Read only bounded MP4 index data. No frame decode, subprocess or mdat scan.
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

type Range = (u64, u64);

fn atom(f: &mut File, (mut start, end): Range, name: &[u8; 4]) -> Option<Range> {
    // These are our encoder's flat (non-fragmented) output containers.
    for _ in 0..256 {
        if end.checked_sub(start)? < 8 {
            return None;
        }
        f.seek(SeekFrom::Start(start)).ok()?;
        let mut header = [0; 8];
        f.read_exact(&mut header).ok()?;
        let (len, prefix) = match u32::from_be_bytes(header[..4].try_into().ok()?) {
            0 => (end - start, 8),
            1 => {
                let mut extended = [0; 8];
                f.read_exact(&mut extended).ok()?;
                (u64::from_be_bytes(extended), 16)
            }
            x => (x as u64, 8),
        };
        if len < prefix || len > end - start {
            return None;
        }
        if &header[4..] == name {
            return Some((start + prefix, start + len));
        }
        start += len;
    }
    None
}
fn sync_info(file: &mut File, len: u64, frames: usize) -> Option<Value> {
    // The video is mapped first. Refuse to interpret another track as video.
    let moov = atom(file, (0, len), b"moov")?;
    let track = atom(file, moov, b"trak")?;
    let mdia = atom(file, track, b"mdia")?;
    let (handle, end) = atom(file, mdia, b"hdlr")?;
    if end - handle < 12 {
        return None;
    }
    file.seek(SeekFrom::Start(handle + 8)).ok()?;
    let mut kind = [0; 4];
    file.read_exact(&mut kind).ok()?;
    if &kind != b"vide" {
        return None;
    }
    let minf = atom(file, mdia, b"minf")?;
    let table = atom(file, minf, b"stbl")?;
    let (start, end) = atom(file, table, b"stss")?;
    if end - start < 8 {
        return None;
    }
    file.seek(SeekFrom::Start(start + 4)).ok()?;
    let mut buf = [0; 4];
    file.read_exact(&mut buf).ok()?;
    let count = u32::from_be_bytes(buf) as usize;
    if count == 0 || count > frames || end - start != 8 + 4 * count as u64 {
        return None;
    }
    let mut result = json!({"sync_samples":count});
    if !(2..=262_144).contains(&count) {
        return Some(result);
    }
    let mut data = vec![0; 4 * count];
    file.read_exact(&mut data).ok()?;
    let mut gaps = Vec::with_capacity(count - 1);
    let mut previous = 0;
    for sample in data.as_chunks::<4>().0 {
        let n = u32::from_be_bytes(*sample);
        if n <= previous || n as usize > frames {
            return None;
        }
        if previous > 0 {
            gaps.push(n - previous);
        }
        previous = n;
    }
    let middle = gaps.len() / 2;
    let (lower, m, _) = gaps.select_nth_unstable(middle);
    let median = if count % 2 == 1 {
        (f64::from(*lower.iter().max()?) + f64::from(*m)) * 0.5
    } else {
        f64::from(*m)
    };
    result["median_gap_frames"] = json!(median);
    Some(result)
}

/// Measured container bytes, file rate and (where available) video sync samples.
/// An absent index is reported by omission, never inferred from the encoder preset.
pub fn movie_stats(path: &Path, frames: usize, fps: u32) -> Result<Value, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let bytes = file.metadata().map_err(|e| e.to_string())?.len();
    if frames == 0 || fps == 0 {
        return Err("missing movie timing".into());
    }
    let mut v = sync_info(&mut file, bytes, frames).unwrap_or_else(|| json!({}));
    v["bytes"] = json!(bytes);
    v["average_kbps"] =
        json!((bytes as f64 * 0.008 * f64::from(fps) / frames as f64).round() as u64);
    Ok(v)
}
