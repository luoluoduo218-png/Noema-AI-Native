//! Compile non-overlapping sweeps once after temporal constraint solving.
use noema_ir::{
    CueTime, Diagnostic, ParameterSpan, ParameterTrack, Result, SemanticScene, SweepScale, Value,
};
use std::collections::BTreeMap;

pub type Tracks = BTreeMap<String, ParameterTrack>;
pub fn lower(scene: &SemanticScene, cues: &[CueTime]) -> Result<Tracks> {
    let mut tracks: Tracks = scene
        .world
        .iter()
        .filter_map(|(name, e)| {
            let Value::Parameter(initial) = e.value else {
                return None;
            };
            Some((
                name.clone(),
                ParameterTrack {
                    initial,
                    spans: vec![],
                },
            ))
        })
        .collect();
    let times: BTreeMap<_, _> = cues.iter().map(|cue| (cue.id.as_str(), cue)).collect();
    for beat in &scene.beats {
        for cue in &beat.cues {
            for action in cue
                .actions
                .iter()
                .filter(|action| matches!(action.kind.as_str(), "sweep" | "sweep_log"))
            {
                let error = || {
                    let mut e = Diagnostic::error(
                        "E_SWEEP",
                        "Pass2_Timeline",
                        "sweep requires a parameter and finite endpoint",
                    );
                    e.beat_id = Some(beat.id.clone());
                    e.metrics.insert("cue".into(), serde_json::json!(cue.id));
                    e
                };
                let id = action.targets.first().ok_or_else(error)?;
                let track = tracks.get_mut(id).ok_or_else(error)?;
                let end = action
                    .by
                    .as_deref()
                    .and_then(|s| s.parse::<f64>().ok())
                    .filter(|x| x.is_finite())
                    .ok_or_else(error)?;
                let window = times.get(cue.id.as_str()).ok_or_else(error)?;
                track.spans.push(ParameterSpan {
                    start: window.start,
                    end: window.end,
                    from: 0.,
                    to: end,
                    scale: if action.kind == "sweep_log" {
                        SweepScale::Log
                    } else {
                        SweepScale::Linear
                    },
                });
            }
        }
    }
    for (id, track) in &mut tracks {
        track
            .spans
            .sort_by(|a, b| a.start.total_cmp(&b.start).then(a.end.total_cmp(&b.end)));
        let mut from = track.initial;
        let mut previous_end = 0.;
        for span in &mut track.spans {
            if span.start + 1e-9 < previous_end {
                return Err(Diagnostic::error(
                    "E_SWEEP_CONFLICT",
                    "Pass2_Timeline",
                    format!("overlapping writes to parameter '{id}'; order sweeps with seq/after"),
                ));
            }
            span.from = from;
            if span.scale == SweepScale::Log && (span.from <= 0. || span.to <= 0.) {
                return Err(Diagnostic::error(
                    "E_SWEEP_DOMAIN",
                    "Pass2_Timeline",
                    format!("logarithmic sweep of '{id}' requires positive start and end values"),
                ));
            }
            previous_end = span.end;
            from = span.to;
        }
    }
    Ok(tracks)
}
