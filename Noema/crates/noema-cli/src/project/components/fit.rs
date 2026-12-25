//! Repairs run once per model. The painter still sees one vector asset per lane.
use super::*;
use noema_ir::PathOp;
use noema_math_layout::{color::contrast, layout_text};
use serde_json::{json, Value};

const MIN: f64 = 18.;
pub(super) fn background(stage: bool) -> Color {
    // Upper bounds of the stage gradient and the readout panel over white.
    if stage {
        [27, 54, 90, 255]
    } else {
        [26, 31, 46, 255]
    }
}
pub(super) fn ink(accent: Color, stage: bool, repair: &mut Value) -> Color {
    let bg = background(stage);
    if contrast(accent, bg) >= 4.5 {
        return accent;
    }
    let ink = noema_math_layout::color::readable_text(accent, bg);
    if contrast(ink, bg) >= 4.5 {
        repair["text_contrast"] = json!({"from":accent, "to":ink});
        ink
    } else {
        accent
    }
}

// Split only on whitespace or between CJK characters. Keep words, signs,
// numeric literals, combining sequences and paired punctuation intact.
fn lines(text: &str, count: usize) -> Option<Vec<&str>> {
    if text.contains('\n') {
        let v = text.split('\n').map(str::trim).collect::<Vec<_>>();
        return (v.len() == count && v.iter().all(|s| !s.is_empty())).then_some(v);
    }
    if count == 1 {
        return Some(vec![text]);
    }
    let cjk = |c: char| matches!(c as u32,0x3400..=0x9fff|0x3041..=0x3096|0x30a1..=0x30fa|0xac00..=0xd7a3);
    let mut prev = ' ';
    let mut units = 0usize;
    let mut cuts = vec![];
    for (i, c) in text.char_indices() {
        if i != 0
            && !c.is_whitespace()
            && !"，。；？！、：）】》〉」』…,.?!:;)]}".contains(c)
            && !"（【《〈「『([{".contains(prev)
            && (prev.is_whitespace() || (cjk(prev) || "，。；？！、：".contains(prev)) && cjk(c))
        {
            cuts.push((i, units));
        }
        prev = c;
        units += if c.is_ascii() { 1 } else { 2 };
    }
    let mut out = Vec::new();
    let mut start = 0;
    for n in 1..count {
        let &(end, _) = cuts
            .iter()
            .filter(|(i, _)| *i > start)
            .min_by_key(|(_, w)| (w * count).abs_diff(units * n))?;
        out.push(text[start..end].trim());
        start = end;
    }
    out.push(text[start..].trim());
    out.iter().all(|s| !s.is_empty()).then_some(out)
}

// Typst metrics can exclude descenders or overhangs. The control hull
// conservatively bounds the actual curves, including CJK and math signs.
fn bounds(a: &Asset) -> [f64; 4] {
    let (mut left, mut top, mut right, mut bottom) = (0_f64, 0_f64, a.width, a.height);
    let mut include = |[x, y]: Point| {
        left = left.min(x);
        top = top.min(y);
        right = right.max(x);
        bottom = bottom.max(y);
    };
    for path in a.parts.iter().flat_map(|p| &p.path) {
        match *path {
            PathOp::Move(p) | PathOp::Line(p) => include(p),
            PathOp::Quad(p, q) => {
                include(p);
                include(q);
            }
            PathOp::Cubic(p, q, r) => {
                include(p);
                include(q);
                include(r);
            }
            PathOp::Close => {}
        }
    }
    [left, top, right - left, bottom - top]
}

// Fit in displayed virtual units first. Bake the relative transform into
// outlines once, accounting for the painter's ordinary stage magnification.
fn compose(
    text: &str,
    pieces: &[&str],
    size: f64,
    key: &str,
    stage: bool,
    one: Option<Asset>,
) -> R<Option<(Asset, f64)>> {
    let (width, height) = match (stage, key) {
        (true, "title") => (450., 80.),
        (true, "caption") => (1436., 84.),
        (true, "label") => (345., 48.),
        (false, "label") => (300., 66.),
        _ => (1490., 84.),
    };
    let xs = if let Some(a) = one {
        vec![a]
    } else {
        pieces
            .iter()
            .map(|s| layout_text(s, size))
            .collect::<R<Vec<_>>>()?
    };
    if xs
        .iter()
        .any(|a| a.parts.is_empty() || a.height <= 0. || a.width <= 0.)
    {
        return Ok(None);
    }
    let boxes = xs.iter().map(bounds).collect::<Vec<_>>();
    let w = boxes.iter().map(|b| b[2]).fold(0., f64::max);
    let gap = 0.14 * size;
    let h = boxes.iter().map(|b| b[3]).sum::<f64>() + gap * (xs.len() - 1) as f64;
    let normal = text_scale(key, 1., stage);
    let shortest = xs.iter().map(|a| a.height).fold(f64::INFINITY, f64::min);
    let scale = normal
        .max((MIN + 0.25) / shortest)
        .min(1.25 * normal)
        .min((width - 2.) / w)
        .min((height - 2.) / h);
    let min = xs
        .iter()
        .map(|a| a.height * scale)
        .fold(f64::INFINITY, f64::min);
    if min < MIN {
        return Ok(None);
    }
    let k = scale / normal;
    let mut block = Asset {
        width: w * k,
        height: h * k,
        parts: vec![],
    };
    let mut top = 0.;
    for ((mut a, line), [x0, y0, span, rise]) in xs.into_iter().zip(pieces).zip(boxes) {
        let offset = line.as_ptr() as usize - text.as_ptr() as usize;
        let left = if stage || key == "label" {
            0.
        } else {
            (w - span) * 0.5
        };
        let place = |p: &mut Point| *p = [(p[0] - x0 + left) * k, (p[1] - y0 + top) * k];
        for part in &mut a.parts {
            if let Some([begin, end]) = &mut part.source {
                *begin += offset;
                *end += offset;
            }
            for op in &mut part.path {
                match op {
                    PathOp::Move(p) | PathOp::Line(p) => place(p),
                    PathOp::Quad(p, q) => {
                        place(p);
                        place(q);
                    }
                    PathOp::Cubic(p, q, r) => {
                        place(p);
                        place(q);
                        place(r);
                    }
                    PathOp::Close => {}
                }
            }
        }
        top += rise + gap;
        block.parts.extend(a.parts);
    }
    Ok(Some((block, min)))
}

pub(super) fn text(
    key: &str,
    text: &str,
    size: f64,
    stage: bool,
    auto: bool,
    repair: &mut Value,
    saved: Option<u64>,
) -> R<Asset> {
    if text.chars().count() > 512 || (!auto && text.contains('\n')) {
        return Err(format!("shorten {key}"));
    }
    let limit = if key == "label" { 300. } else { 2100. };
    let mut original = if !text.contains('\n') && saved.is_none() {
        Some(layout_text(text, size)?)
    } else {
        None
    };
    let accepted = original.as_ref().is_some_and(|a| {
        a.width <= limit
            && a.height
                <= if key == "label" {
                    if stage {
                        48.
                    } else {
                        66.
                    }
                } else {
                    84.
                }
    });
    if accepted
        && (!auto
            || original
                .as_ref()
                .is_some_and(|a| a.height * text_scale(key, a.width, stage) >= MIN))
    {
        return Ok(original.unwrap());
    }
    if !auto {
        return Err(format!("{key} too large for safe area"));
    }
    let max = if key == "label" { 2 } else { 3 };
    for count in 1..=max {
        if saved.is_some_and(|n| n as usize != count) {
            continue;
        }
        let Some(pieces) = lines(text, count) else {
            continue;
        };
        let one = if count == 1 {
            if accepted {
                original.clone()
            } else {
                original.take()
            }
        } else {
            None
        };
        if let Some((a, min)) = compose(text, &pieces, size, key, stage, one)? {
            repair["text_fit"][key] = json!({"lines":count,"min_height_vu":(min*10.).round()/10.});
            return Ok(a);
        }
    }
    if saved.is_some() {
        return Err(format!("could not replay checked {key} layout"));
    }
    // Preserve the ordinary small_text warning when the original was legal.
    original
        .filter(|_| accepted)
        .ok_or_else(|| format!("{key} too large for safe area even after line fitting"))
}

pub(super) fn equation<'a>(s: &'a str, auto: bool, repair: &mut Value) -> R<&'a str> {
    let mut body = s;
    if auto {
        if let Some(inner) = s.trim().strip_prefix('$').and_then(|v| v.strip_suffix('$')) {
            if !inner.trim().is_empty() {
                body = inner.trim();
                repair["equation_delimiters"] = json!(true);
            }
        }
    }
    if body.len() > 256 || body.contains(['#', '$', '\n', '\r']) {
        return Err("expected a short Typst equation body".into());
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typography_preserves_words_and_has_deterministic_replay() {
        assert!(lines("123456789.25", 2).is_none());
        let src = "观察参数变化时曲面上的截线与测量点如何一起移动并保持对应关系";
        let mut log = Value::Null;
        let block = text("title", src, 43., true, true, &mut log, None).unwrap();
        let fit = &log["text_fit"]["title"];
        let n = fit["lines"].as_u64().unwrap();
        assert!(n >= 2 && fit["min_height_vu"].as_f64().unwrap() >= 18.);
        assert_eq!(lines(src, n as usize).unwrap().concat(), src);
        assert!(block.width * 1.34 <= 450. && block.height * 1.34 <= 80.);
        assert_eq!(
            block,
            text("title", src, 43., true, true, &mut Value::Null, Some(n)).unwrap()
        );
    }
    #[test]
    fn ink_and_formula_guards() {
        let mut log = Value::Null;
        let v = ink([9, 14, 20, 255], true, &mut log);
        assert!(contrast(v, background(true)) >= 4.5);
        assert_eq!(ink(GOLD, false, &mut log), GOLD);
        assert_eq!(equation("$ x^2 $", true, &mut log).unwrap(), "x^2");
        for s in ["$$x$$", "$a$ + $b$", "$#x$"] {
            assert!(equation(s, true, &mut log).is_err());
        }
        assert!(equation("$x$", false, &mut log).is_err());
    }
}
