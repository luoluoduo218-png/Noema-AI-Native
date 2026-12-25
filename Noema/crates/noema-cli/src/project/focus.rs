//! Choose one useful interior sample while keeping both sides of each cut.
use super::*;
#[derive(Serialize)]
pub(super) struct Pick {
    pub frame: usize,
    reason: &'static str,
    priority: u8,
}
fn select(c: &Chapter, program: &Program, clock: FrameClock, m: &Json) -> Vec<Pick> {
    // Only a small ranked set can enter a strip. Coalesce equal display frames.
    let mut ranked = Vec::<Pick>::new();
    let rank = |p: &Pick| {
        (
            std::cmp::Reverse(p.priority),
            p.frame.abs_diff(clock.frames / 2),
        )
    };
    let mut offer = |time: f64, reason: &'static str, priority: u8| {
        let Some(frame) = clock.sample_at(time) else {
            return;
        };
        if frame == 0 || frame + 1 == clock.frames {
            return;
        }
        let candidate = Pick {
            frame,
            reason,
            priority,
        };
        if let Some(i) = ranked.iter().position(|p| p.frame == frame) {
            if ranked[i].priority >= priority {
                return;
            }
            ranked.remove(i);
        }
        let at = ranked.partition_point(|p| rank(p) <= rank(&candidate));
        if at < 12 {
            ranked.insert(at, candidate);
            ranked.truncate(12);
        }
    };
    for &time in &c.focus {
        offer(time, "author", 100);
    }
    if let Program::Lesson(ir, ..) = program {
        let layout = &m["layout_metrics"];
        if let Some(t) = layout["closest_edge_at"].as_f64() {
            offer(
                t,
                "text_edge",
                if layout["min_text_clearance"]
                    .as_f64()
                    .is_some_and(|d| d < 18.)
                {
                    96
                } else {
                    35
                },
            );
        }
        if let Some(t) = layout["peak_at"].as_f64() {
            offer(
                t,
                "peak_visible",
                if layout["peak_visible_entities"].as_u64().unwrap_or(0) >= 7 {
                    88
                } else {
                    45
                },
            );
        }
        for beat in ir.beats.iter().skip(1) {
            offer(
                beat.start + ((beat.end - beat.start) * 0.09).min(0.19),
                "transition",
                70,
            );
        }
        // Look at the visible side of an entrance or exit. A track key
        // signals an event, not a claim about final pixel visibility.
        for track in &ir.tracks {
            for keys in track.keys.windows(2) {
                let (a, b) = (&keys[0], &keys[1]);
                let visible = |k: &noema_ir::Key| k.draw.opacity > 0. && k.draw.color[3] > 0;
                match (visible(a), visible(b)) {
                    (false, true) => offer(b.time, "appearance", 69),
                    (true, false) => offer(a.time, "disappearance", 69),
                    _ => {}
                }
            }
        }
        for tr in ir.parameters.values() {
            for span in &tr.spans {
                if span.from == span.to {
                    continue;
                }
                offer(span.start, "motion_start", 61);
                offer(span.end, "motion_end", 62);
                if span.from == 0. || span.to == 0. || span.from.signum() != span.to.signum() {
                    // Locate the first displayed sample across zero using the
                    // real easing curve. The value need not be exactly zero.
                    let mut lo = clock.first_at_or_after(span.start);
                    let mut hi = clock.first_at_or_after(span.end);
                    let rising = span.to > span.from;
                    while lo < hi {
                        let mid = lo + (hi - lo) / 2;
                        let v = tr.at(clock.time(mid).unwrap());
                        if if rising { v < 0. } else { v > 0. } {
                            lo = mid + 1;
                        } else {
                            hi = mid;
                        }
                    }
                    if let Some(t) = clock.time(lo) {
                        offer(t, "zero_crossing", 75);
                    }
                }
            }
            for pair in tr.spans.windows(2) {
                let a = &pair[0];
                let b = &pair[1];
                if (a.to - a.from) * (b.to - b.from) < 0. {
                    offer(a.end, "turning_point", 78);
                }
            }
        }
        if let Some(k) = ir
            .camera_track
            .iter()
            .max_by(|a, b| {
                let speed = |c: &noema_ir::CameraKey| c.velocity.iter().map(|v| v * v).sum::<f64>();
                speed(a).total_cmp(&speed(b))
            })
            .filter(|k| k.velocity.iter().any(|v| v.abs() > 1e-6))
        {
            offer(k.time, "camera_motion", 66);
        }
    }
    if let Some(q) = m["camera"]["occlusion"]["q"]
        .as_f64()
        .or_else(|| m["camera"]["review_q"].as_f64())
    {
        let risk = ["probe_risk_samples", "section_risk_samples"]
            .iter()
            .any(|&k| m["camera"][k].as_u64().unwrap_or(0) > 0);
        offer(
            (q * c.seconds).min(clock.time(clock.frames - 1).unwrap()),
            if risk { "occlusion" } else { "camera_fit" },
            if risk { 94 } else { 58 },
        );
    }
    if let Some(Component::Parametric(scene)) = &c.component {
        if let Some(q) = scene.travel.filter(|&q| q < 1.) {
            offer(c.seconds * q, "motion_end", 62);
        }
    }
    for check in &c.checks {
        offer(check.at, "probe", 55);
    }
    ranked
}

/// One frame plan drives measurement cross-checks, the preview strip and the
/// decoded-frame comparison. Slots 0..3 are primary and 3..6 supplemental.
pub(super) struct Samples {
    pub pick: Option<Pick>,
    pub main: Vec<usize>,
    pub extra: Vec<usize>,
}
impl Samples {
    /// Cover short local transitions without displacing required evidence.
    /// Use a frame strictly inside the interval, never a held endpoint.
    pub fn cover_intervals(&mut self, intervals: &[[f64; 2]], clock: FrameClock) {
        for &[start, end] in intervals {
            if self.extra.len() >= 3 {
                break;
            }
            let mut first = clock.first_at_or_after(start);
            if clock.time(first) == Some(start) {
                first += 1;
            }
            let stop = clock.first_at_or_after(end).min(clock.frames);
            if first >= stop || self.frames().any(|k| (first..stop).contains(&k)) {
                continue;
            }
            self.extra.push(first + (stop - first) / 2);
        }
    }
    pub fn frames(&self) -> impl Iterator<Item = usize> + '_ {
        self.main.iter().chain(&self.extra).copied()
    }
}
pub(super) fn plan(
    p: &Project,
    c: &Chapter,
    program: &Program,
    clock: FrameClock,
    meta: &mut Json,
) -> Samples {
    let mut events = select(c, program, clock, meta).into_iter();
    let pick = events.next();
    let mid = pick.as_ref().map_or(clock.frames / 2, |x| x.frame);
    let mut main = vec![0, mid, clock.frames - 1];
    main.dedup();
    let mut extra = if p.auto_repair && c.focus.len() > 1 {
        c.focus
            .iter()
            .filter_map(|&t| clock.sample_at(t))
            .filter(|k| !main.contains(k))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .take(3)
            .collect()
    } else {
        vec![]
    };
    supplement(p, c, clock, &main, meta, &mut extra);
    // Authored focus, mesh risks and label coverage take precedence.
    // Fill remaining slots only for a distinct event or numerical probe.
    if p.auto_repair {
        for event in events {
            if extra.len() >= 3 {
                break;
            }
            if event.priority < 55 || event.reason == "camera_fit" {
                continue;
            }
            let gap = if event.reason == "probe" {
                1
            } else {
                (clock.fps as usize / 5).max(1)
            };
            if main
                .iter()
                .chain(&extra)
                .all(|k| k.abs_diff(event.frame) >= gap)
            {
                extra.push(event.frame);
            }
        }
    }
    Samples { pick, main, extra }
}

fn supplement(
    p: &Project,
    c: &Chapter,
    clock: FrameClock,
    required: &[usize],
    meta: &mut Json,
    extra: &mut Vec<usize>,
) {
    let risk = &meta["camera"]["occlusion"];
    if let (Some(q), Some(x), Some(y)) = (
        risk["q"].as_f64(),
        risk["point"][0].as_f64(),
        risk["point"][1].as_f64(),
    ) {
        let frame = clock.sample_at(q * c.seconds).unwrap_or(clock.frames - 1);
        let w = 360.min(p.width);
        let h = 220.min(p.height());
        let left = ((x * p.width as f64 / 1600.) as u32)
            .saturating_sub(w / 2)
            .min(p.width - w);
        let top = ((y * p.height() as f64 / 900.) as u32)
            .saturating_sub(h / 2)
            .min(p.height() - h);
        if !required.contains(&frame) && !extra.contains(&frame) && extra.len() < 3 {
            extra.push(frame);
        }
        meta["zoom"] = json!({"chapter":c.id,"at":[clock.time(frame)],"frame":frame,"crop":[left,top,w,h],"target":risk["target"],"shown":required.contains(&frame)||extra.contains(&frame)});
    }
    if let Some(k) = meta["label_frame"].as_u64().filter(|&k| k > 0) {
        if !required
            .iter()
            .chain(extra.iter())
            .any(|&v| Native::label_visible(clock.time(v).unwrap() / c.seconds))
        {
            if extra.len() < 3 {
                extra.push(k as usize)
            } else {
                meta["label_at"] = json!(clock.time(k as usize));
            }
        }
    }
}

#[cfg(test)]
mod interval_tests {
    use super::*;
    #[test]
    fn short_progress_uses_free_slots_on_the_export_clock() {
        let clock = FrameClock::new(2., 10).unwrap();
        let mut samples = Samples {
            pick: None,
            main: vec![0, 10, 19],
            extra: vec![2],
        };
        samples.cover_intervals(
            &[
                [0., 2.],
                [0.1, 0.3],
                [0.22, 0.29],
                [0.4, 0.6],
                [0.4, 0.6],
                [1.1, 1.3],
                [1.4, 1.7],
            ],
            clock,
        );
        assert_eq!(samples.main, vec![0, 10, 19]);
        assert_eq!(samples.extra, vec![2, 5, 12]);
    }
}
