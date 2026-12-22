use crate::{assets::Assets, Frame};
use noema_ir::{BeatTime, CaptionSpan, CueTime, Diagnostic, Point, Result, SemanticScene};
use std::collections::BTreeMap;

pub fn compile(
    scene: &SemanticScene,
    beats: &[BeatTime],
    cues: &[CueTime],
    viewport: Point,
    assets: &mut Assets,
) -> Result<Vec<CaptionSpan>> {
    let timings: BTreeMap<_, _> = cues.iter().map(|c| (c.id.as_str(), c)).collect();
    let mut spans = Vec::new();
    for (beat, window) in scene.beats.iter().zip(beats) {
        let mut overrides = Vec::new();
        for cue in &beat.cues {
            if let Some(text) = cue
                .actions
                .iter()
                .find(|a| a.kind == "claim_caption")
                .and_then(|a| a.by.as_deref())
            {
                overrides.push((timings[cue.id.as_str()], text));
            }
        }
        overrides.sort_by(|a, b| a.0.start.total_cmp(&b.0.start));
        if let Some(first) = beat.cues.first() {
            let budget = crate::timing::reading_floor(&beat.caption, 0.);
            if beat.cues.len() > 1
                && budget > first.max
                && !first.actions.iter().any(|a| a.kind == "claim_caption")
            {
                let until = overrides
                    .iter()
                    .find(|(_, text)| *text != beat.caption)
                    .map_or(window.end, |(cue, _)| cue.start);
                if until - window.start + 1e-9 < budget {
                    let mut e = Diagnostic::error(
                        "E_TIME_INFEASIBLE",
                        "Pass2_Timeline",
                        "The opening caption needs a longer uninterrupted display interval.",
                    );
                    e.beat_id = Some(beat.id.clone());
                    crate::timing::reading_gap(&mut e, budget, until - window.start);
                    e.metrics.insert("kind".into(), "opening_caption".into());
                    e.suggestions
                        .push("Shorten the caption or extend its uninterrupted cue range.".into());
                    return Err(e);
                }
            }
        }
        let mut start = window.start;
        let mut previous = "";
        let mut add = |start, end, text: &str| -> Result<()> {
            if start < end && !text.is_empty() {
                let mut frame = Frame::new();
                assets.caption(scene, text, viewport, &mut frame)?;
                spans.push(CaptionSpan {
                    start,
                    end,
                    text: text.into(),
                    lines: frame.into_values().collect(),
                });
            }
            Ok(())
        };
        for (cue, text) in overrides {
            if cue.start < start {
                let mut error = Diagnostic::error(
                    "E_CAPTION_OVERLAP",
                    "Pass2_Timeline",
                    format!("Concurrent captions in cues '{previous}' and '{}'", cue.id),
                );
                error.beat_id = Some(beat.id.clone());
                return Err(error);
            }
            add(start, cue.start, &beat.caption)?;
            add(cue.start, cue.end, text)?;
            start = cue.end;
            previous = &cue.id;
        }
        add(start, window.end, &beat.caption)?;
    }
    Ok(spans)
}
