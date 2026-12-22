//! Lossless removal of identical hold frames before rasterization. FFmpeg
//! restores their integer presentation times after color conversion.
use noema_ir::{FrameClock, ResolvedScene};

#[derive(Default)]
pub(super) struct Holds {
    pub frames: Vec<usize>,
    pub filter: String,
}

impl Holds {
    pub fn detect(ir: &ResolvedScene, clock: FrameClock) -> Self {
        let n = clock.frames;
        if !(12..=216_000).contains(&n) {
            return Self::default();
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
                if pair[0].draw != pair[1].draw {
                    exclude(pair[0].time, pair[1].time);
                }
            }
        }
        let mut active = 0;
        let mut start = 0;
        let mut gaps = Vec::new();
        for (i, change) in edges.into_iter().enumerate() {
            active += change;
            if active == 0 && i < n {
                continue;
            }
            if i >= start + 6 && gaps.len() < 64 {
                let mut first = start;
                let mut last = noema_ir::eval(ir, clock.time(first).unwrap());
                for j in start + 1..i {
                    let current = noema_ir::eval(ir, clock.time(j).unwrap());
                    // The CPU painter reads only these three fields of FrameScene.
                    if current.draws != last.draws
                        || current.background != last.background
                        || current.viewport != last.viewport
                    {
                        if j >= first + 6 {
                            gaps.push((first + 1, j));
                        }
                        if gaps.len() >= 64 {
                            break;
                        }
                        last = current;
                        first = j;
                    }
                }
                if gaps.len() < 64 && i >= first + 6 {
                    gaps.push((first + 1, i));
                }
            }
            start = i + 1;
        }
        Self::from_gaps(clock, &gaps)
    }

    // The final real frame anchors EOF even when the lesson ends in a pause.
    fn from_gaps(clock: FrameClock, gaps: &[(usize, usize)]) -> Self {
        use std::fmt::Write;
        if gaps.is_empty() {
            return Self::default();
        }
        let mut frames = Vec::new();
        let mut filter = String::from(",setpts='N");
        let mut next = 0;
        for &(start, end) in gaps {
            let end = end.min(clock.frames - 1);
            frames.extend(next..start);
            write!(&mut filter, "+{}*gte(N,{})", end - start, frames.len()).unwrap();
            next = end;
        }
        frames.extend(next..clock.frames);
        write!(&mut filter, "',fps=fps={}:round=near", clock.fps).unwrap();
        Self { frames, filter }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_shift_indices_and_keep_both_ends() {
        let clock = FrameClock::new(1., 24).unwrap();
        let plan = Holds::from_gaps(clock, &[(1, 8), (11, 24)]);
        assert_eq!(plan.frames, [0, 8, 9, 10, 23]);
        assert_eq!(
            plan.filter,
            ",setpts='N+7*gte(N,1)+12*gte(N,4)',fps=fps=24:round=near"
        );
    }
}
