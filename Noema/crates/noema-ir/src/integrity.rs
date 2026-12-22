//! Canonical payload hashes exclude the self-referential content_hash field.
use super::*;
use serde_value::Value as Tree;
fn invalid(msg: impl Into<String>) -> Diagnostic {
    Diagnostic::error("E_INVALID_IR", "ResolvedIR", msg)
}
fn normalize(value: &mut Tree) -> Result<()> {
    match value {
        Tree::F64(v) => {
            if !v.is_finite() {
                return Err(invalid("non-finite coordinate or duration"));
            }
            if *v == 0. {
                *v = 0.;
            }
        }
        Tree::F32(v) => {
            if !v.is_finite() {
                return Err(invalid("non-finite coordinate or duration"));
            }
            if *v == 0. {
                *v = 0.;
            }
        }
        Tree::Map(m) => {
            for v in m.values_mut() {
                normalize(v)?
            }
        }
        Tree::Seq(a) => {
            for v in a {
                normalize(v)?
            }
        }
        Tree::Newtype(v) | Tree::Option(Some(v)) => normalize(v)?,
        _ => (),
    }
    Ok(())
}
pub fn validate(ir: &ResolvedScene) -> Result<()> {
    if ir.ir_schema_version != 1
        || ir.viewport[0] <= 0.
        || ir.viewport[1] != 1000.
        || ir.duration <= 0.
    {
        return Err(invalid("invalid schema, viewport or duration"));
    }
    if ir.beats.is_empty() {
        return Err(invalid("empty beat timeline"));
    }
    for (i, span) in ir.captions.iter().enumerate() {
        if !(span.start >= 0. && span.end > span.start && span.end <= ir.duration)
            || (i > 0 && ir.captions[i-1].end > span.start)
            || span.lines.iter().any(|line| !matches!(&line.shape, Shape::Asset { key, .. } if ir.assets.contains_key(key))) {
            return Err(invalid("invalid caption interval or asset"));
        }
    }
    for (i, b) in ir.beats.iter().enumerate() {
        if b.start < 0.
            || b.end <= b.start
            || b.end > ir.duration + 1e-8
            || i > 0 && b.start < ir.beats[i - 1].end - 1e-8
        {
            return Err(invalid(format!("invalid beat bounds for {}", b.id)));
        }
    }
    for c in &ir.cues {
        if !ir
            .beats
            .iter()
            .any(|b| b.id == c.beat_id && c.start + 1e-8 >= b.start && c.end <= b.end + 1e-8)
            || c.end - c.start + 1e-8 < c.reading_floor
            || c.end < c.start
        {
            return Err(invalid(format!("invalid cue bounds for {}", c.id)));
        }
    }
    if ir.camera_track.windows(2).any(|w| w[0].time >= w[1].time) {
        return Err(invalid("camera keys out of order"));
    }
    for (name, track) in &ir.parameters {
        let (mut last_end, mut last_value) = (0., track.initial);
        if name.is_empty() || !last_value.is_finite() {
            return Err(invalid("invalid parameter declaration"));
        }
        for span in &track.spans {
            if ![span.start, span.end, span.from, span.to]
                .iter()
                .all(|v| v.is_finite())
                || span.start + 1e-9 < last_end
                || span.end <= span.start
                || span.end > ir.duration + 1e-9
                || span.from != last_value
                || (span.scale == SweepScale::Log && (span.from <= 0. || span.to <= 0.))
            {
                return Err(invalid(format!("invalid sweep track for '{name}'")));
            }
            last_end = span.end;
            last_value = span.to;
        }
    }
    if !ir.motion.pointers.values().all(|p| p.valid(&ir.parameters)) {
        return Err(invalid("invalid pointer index or array dimensions"));
    }
    if !ir.motion.valid(ir.duration) {
        return Err(invalid("invalid continuous geometry interval or viewport"));
    }
    let mut readout_alphabets = std::collections::BTreeSet::new();
    for track in &ir.tracks {
        if track.keys.is_empty()
            || track
                .keys
                .windows(2)
                .any(|w| w[0].time > w[1].time || w[0].draw.id != w[1].draw.id)
        {
            return Err(invalid("invalid track identity or time ordering"));
        }
        for k in &track.keys {
            if k.time < -1e-8
                || k.time > ir.duration + 1e-8
                || !(0.0..=1.).contains(&k.draw.opacity)
            {
                return Err(invalid("invalid draw time or opacity"));
            }
            let bad = match &k.draw.shape {
                Shape::Mesh { vertices, faces } => {
                    faces.iter().flatten().any(|&i| i >= vertices.len())
                }
                Shape::Grid {
                    size,
                    vertices,
                    normals,
                    vertex_colors,
                } => !crate::valid_grid(*size, vertices.len(), normals.len(), vertex_colors.len()),
                Shape::LitMesh {
                    vertices,
                    faces,
                    normals,
                    vertex_colors,
                } => {
                    normals.len() != vertices.len()
                        || (!vertex_colors.is_empty() && vertex_colors.len() != vertices.len())
                        || faces.iter().flatten().any(|&i| i >= vertices.len())
                }
                Shape::SurfaceCurve {
                    width, depth_bias, ..
                } => *width < 0. || *depth_bias < 0.,
                Shape::Asset { key, scale, .. } => {
                    let bound = match k.draw.semantic.as_str() {
                        "parameter_readout" => Some(
                            ir.parameters.contains_key(&k.draw.id.math_id)
                                || ir
                                    .frame_semantics
                                    .as_ref()
                                    .is_some_and(|s| s.readouts.contains_key(&k.draw.id.math_id)),
                        ),
                        "index_readout" => {
                            Some(ir.motion.pointers.contains_key(&k.draw.id.math_id))
                        }
                        _ => None,
                    };
                    if let Some(bound) = bound {
                        if !bound
                            || (readout_alphabets.insert(key)
                                && READOUT_CHARACTERS.chars().any(|digit| {
                                    !ir.assets.contains_key(&format!("{key}/{digit}"))
                                }))
                        {
                            return Err(invalid(format!(
                                "incomplete numeric readout for {}",
                                k.draw.id.instance_path
                            )));
                        }
                    }
                    !ir.assets.contains_key(key) || *scale < 0.
                }
                Shape::Circle { radius, .. } => *radius < 0.,
                Shape::Rect { rect, radius } => rect[2] < 0. || rect[3] < 0. || *radius < 0.,
                Shape::Line { width, .. } | Shape::Polyline { width, .. } => *width < 0.,
            };
            if bad {
                return Err(invalid(format!(
                    "invalid geometry for {}",
                    k.draw.id.instance_path
                )));
            }
        }
    }
    Ok(())
}
pub fn seal(ir: &mut ResolvedScene) -> Result<()> {
    let mut tree = serde_value::to_value(&*ir).map_err(|e| invalid(e.to_string()))?;
    normalize(&mut tree)?;
    *ir = tree
        .deserialize_into()
        .map_err(|e| invalid(e.to_string()))?;
    validate(ir)?;
    ir.content_hash.clear();
    let bytes = bincode::serialize(&*ir).map_err(|e| invalid(e.to_string()))?;
    ir.content_hash = blake3::hash(&bytes).to_hex().to_string();
    Ok(())
}
pub fn verify(ir: &mut ResolvedScene) -> Result<()> {
    let expected = ir.content_hash.clone();
    seal(ir)?;
    if expected != ir.content_hash {
        return Err(invalid("content hash mismatch"));
    }
    Ok(())
}
