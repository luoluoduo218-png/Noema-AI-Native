//! Lossless removal of identical hold frames before rasterization. FFmpeg
//! restores their integer presentation times after color conversion.
use noema_ir::{FrameClock, ResolvedScene};

// Cap the timing expression, selecting the biggest savings across all shots.
pub(super) const MAX_GAPS: usize = 64;
/// Verified ranges of redundant samples, in local frame coordinates.
/// Only valid for an unmodified CPU rendering of this scene and clock.
pub fn hold_ranges(ir: &ResolvedScene, clock: FrameClock) -> Vec<(usize, usize)> {
    let n = clock.frames;
    if !(12..=216_000).contains(&n) {
        return Vec::new();
    }
    // Cheaply exclude moving intervals. A flat track alone is insufficient:
    // cameras, captions and procedural geometry can move independently.
    let mut edges = vec![0_i64; n + 1];
    let mut exclude = |start, end| {
        let a = clock.first_at_or_after(start);
        let b = clock.first_at_or_after(end);
        if a < b {
            edges[a] += 1;
            edges[b] -= 1;
        }
    };
    for var in ir.parameters.values() {
        for span in &var.spans {
            exclude(span.start, span.end);
        }
    }
    for track in &ir.tracks {
        for pair in track.keys.windows(2) {
            let (a, b) = (&pair[0].draw, &pair[1].draw);
            // Invisible tracks (e.g. off-stage paths) do not rule out a
            // hold. Still verify every skipped sample against the painter.
            if !(a.opacity == 0. && b.opacity == 0. || a.color[3] == 0 && b.color[3] == 0) && a != b
            {
                exclude(pair[0].time, pair[1].time);
            }
        }
    }
    let mut active = 0;
    let mut start = 0;
    let mut candidates = Vec::new();
    for (i, change) in edges.into_iter().enumerate() {
        active += change;
        if active == 0 && i < n {
            continue;
        }
        if i >= start + 6 {
            candidates.push((start, i));
        }
        start = i + 1;
    }
    // A span can save at most its length minus the first frame.
    let priority = |(a, b): (usize, usize)| (std::cmp::Reverse(b.min(n - 1) - a), a);
    if candidates.len() > MAX_GAPS {
        candidates.sort_unstable_by_key(|&(a, b)| priority((a + 1, b)));
    }
    let mut gaps = Vec::new();
    for (start, i) in candidates {
        if gaps.len() == MAX_GAPS && priority((start + 1, i)) >= priority(gaps[MAX_GAPS - 1]) {
            continue;
        }
        let mut first = start;
        let mut last = noema_ir::eval(ir, clock.time(first).unwrap());
        for j in start + 1..=i {
            if j < i {
                let current = noema_ir::eval(ir, clock.time(j).unwrap());
                if current.draws == last.draws
                    && current.background == last.background
                    && current.viewport == last.viewport
                {
                    continue;
                }
                last = current;
            }
            if j >= first + 6 {
                let gap = (first + 1, j);
                let pos = gaps.partition_point(|&v| priority(v) < priority(gap));
                if pos < MAX_GAPS {
                    gaps.insert(pos, gap);
                    gaps.truncate(MAX_GAPS);
                }
            }
            first = j;
            if gaps.len() == MAX_GAPS
                && i > j + 1
                && priority((j + 1, i)) >= priority(gaps[MAX_GAPS - 1])
            {
                break;
            }
        }
    }
    gaps.sort_unstable();
    gaps
}
