use super::*;
use noema_ir::Rect;
use tiny_skia::{Pixmap, PixmapRef, Transform};

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Selection {
    Auto,
    Transitions,
    Extrema,
    Risks,
    Contacts,
}
#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Board {
    pub scene_id: String,
    /// Auto shows a representative frame per beat. Risks checks layout and zooms into findings.
    selection: Option<Selection>,
    /// Explicit scene times instead of automatic selection (up to 64).
    times: Option<Vec<f64>>,
    /// Two geometric entity IDs for sampled visible contact, not proof of intersection.
    pair: Option<[String; 2]>,
    /// Columns from 1 to 4. Defaults to 3.
    columns: Option<u32>,
    /// Zero-based start in the list of events. At most 12 thumbnails per page.
    offset: Option<usize>,
}
struct Tile {
    time: f64,
    kind: String,
    crop: Option<Rect>,
}
fn tile(t: f64, kind: &str) -> Tile {
    Tile {
        time: t,
        kind: kind.into(),
        crop: None,
    }
}

// Count shared pixels of visible geometry on a bounded review grid. A spike
// can reveal a tangency or coincidence even if the pair also crosses elsewhere.
fn contacts(ir: &ResolvedScene, pair: [String; 2]) -> EngineResult<Vec<Tile>> {
    if pair[0] == pair[1]
        || pair.iter().any(|id| {
            ir.frame_semantics
                .as_ref()
                .is_none_or(|s| !s.entities.contains_key(id))
        })
    {
        return Err(invalid("Select two distinct declared entities."));
    }
    let clip = [0., 0., ir.viewport[0], ir.viewport[1]];
    let scale = 320. / ir.viewport[0].max(ir.viewport[1]);
    let mut events = vec![];
    for b in &ir.beats {
        let mut best = (0, b.start);
        for i in 0..=12 {
            let t = b.start + (b.end - b.start) * i as f64 / 12.;
            let f = noema_ir::eval(ir, t);
            let mut masks = [vec![], vec![]];
            for d in f.draws.iter().filter(|d| {
                d.opacity > 0.5
                    && matches!(
                        d.semantic.as_str(),
                        "vector" | "curve" | "point" | "arrowhead"
                    )
            }) {
                let Some(k) = pair.iter().position(|id| id == &d.id.math_id) else {
                    continue;
                };
                let (_, _, data) = noema_render::draw_mask(ir, d, clip, scale).map_err(fail)?;
                if masks[k].is_empty() {
                    masks[k] = data;
                } else {
                    for (dst, v) in masks[k].iter_mut().zip(data) {
                        *dst = (*dst).max(v);
                    }
                }
            }
            let score = masks[0]
                .iter()
                .zip(&masks[1])
                .filter(|(x, y)| **x > 0 && **y > 0)
                .count();
            if score > best.0 {
                best = (score, t);
            }
        }
        if best.0 > 0 {
            events.push(tile(best.1, "sampled_contact"));
        }
    }
    Ok(events)
}
pub(super) fn render(
    ir: &ResolvedScene,
    opts: Board,
    layouts: &mut crate::review::LayoutCache,
) -> EngineResult<Reply> {
    let columns = opts.columns.unwrap_or(3);
    if !(1..=4).contains(&columns) {
        return Err(invalid("columns must be 1..4"));
    }
    let mut events = vec![];
    if let Some(times) = opts.times {
        if opts.selection.is_some() || times.is_empty() || times.len() > 64 {
            return Err(invalid("Supply 1..64 times without selection."));
        }
        for t in times {
            crate::time_ok(t, ir)?;
            events.push(tile(t, "explicit"));
        }
    } else {
        match opts.selection.unwrap_or(Selection::Auto) {
            Selection::Auto => {
                for b in &ir.beats {
                    events.push(tile(b.start.midpoint(b.end), "beat"));
                }
            }
            Selection::Transitions => {
                for b in ir.beats.iter().skip(1) {
                    let blend = ((b.end - b.start) * 0.18).min(0.38);
                    for (t, label) in [
                        ((b.start - 1. / 30.).max(0.), "before"),
                        (b.start + blend * 0.5, "during"),
                        (b.start + blend, "after"),
                    ] {
                        events.push(tile(t, label));
                    }
                }
            }
            Selection::Extrema => {
                for (id, tr) in &ir.parameters {
                    let points = || {
                        std::iter::once((0., tr.initial))
                            .chain(tr.spans.iter().map(|s| (s.end, s.to)))
                    };
                    if let Some((t, _)) = points().min_by(|a, b| a.1.total_cmp(&b.1)) {
                        events.push(tile(t, &format!("min {id}")));
                    }
                    if let Some((t, _)) = points().max_by(|a, b| a.1.total_cmp(&b.1)) {
                        events.push(tile(t, &format!("max {id}")));
                    }
                }
                events.sort_by(|a, b| a.time.total_cmp(&b.time));
            }
            Selection::Risks => {
                for f in layouts.check(ir, None, false)?.0.hard_errors {
                    events.push(tile(f.time, &f.code));
                    events.push(Tile {
                        time: f.time,
                        kind: format!("{} detail", f.code),
                        crop: Some(f.region),
                    });
                }
            }
            Selection::Contacts => {
                events = contacts(
                    ir,
                    opts.pair.ok_or_else(|| invalid("contacts requires pair"))?,
                )?
            }
        }
    }
    let offset = opts.offset.unwrap_or(0);
    if offset > events.len() {
        return Err(invalid("offset outside storyboard"));
    }
    let end = events.len().min(offset + 12);
    let page = &events[offset..end];
    let meta: Vec<_> = page
        .iter()
        .map(|e| {
            json!({"time":e.time,"event":e.kind,"region":e.crop,
        "beat":ir.beats.iter().rev().find(|b|b.start<=e.time).map(|b|&b.id)})
        })
        .collect();
    let cols = columns.min(page.len() as u32);
    let mut reply = Reply::structured(
        json!({"tiles":meta,"total":events.len(),"columns":cols,"next_offset":(end<events.len()).then_some(end)}),
    );
    if page.is_empty() {
        return Ok(reply);
    }
    let w = 400u32;
    let h = (w as f64 * ir.viewport[1] / ir.viewport[0])
        .round()
        .clamp(1., 600.) as u32;
    let mut sheet = Pixmap::new(cols * w, (page.len() as u32).div_ceil(cols) * (h + 20))
        .ok_or_else(|| fail("sheet size"))?;
    sheet.fill(tiny_skia::Color::from_rgba8(25, 37, 55, 255));
    for (i, e) in page.iter().enumerate() {
        let x = i as u32 % cols * w;
        let y = i as u32 / cols * (h + 20);
        let scale = if e.crop.is_some() { 2 } else { 1 };
        let pixels = noema_render::rgba(ir, e.time, w * scale, h * scale).map_err(fail)?;
        let image = PixmapRef::from_bytes(&pixels, w * scale, h * scale)
            .ok_or_else(|| fail("invalid thumbnail"))?;
        let [dx, dy] = e.crop.map_or([0, 0], |[a, b, c, d]| {
            [
                (w as f64 * (2. * (a + c / 2.) / ir.viewport[0] - 0.5)).clamp(0., w as f64) as i32,
                (h as f64 * (2. * (b + d / 2.) / ir.viewport[1] - 0.5)).clamp(0., h as f64) as i32,
            ]
        });
        let cropped = image
            .clone_rect(tiny_skia::IntRect::from_xywh(dx, dy, w, h).unwrap())
            .ok_or_else(|| fail("thumbnail crop"))?;
        sheet.draw_pixmap(
            x as i32,
            y as i32,
            cropped.as_ref(),
            &Default::default(),
            Transform::identity(),
            None,
        );
        timestamp(&mut sheet, x + 8, y + h + 4, e.time);
    }
    let png = sheet.encode_png().map_err(|e| fail(e.to_string()))?;
    reply
        .content
        .push(ContentBlock::image(STANDARD.encode(png), "image/png"));
    Ok(reply)
}
fn timestamp(sheet: &mut Pixmap, x: u32, y: u32, t: f64) {
    // Tiny fixed-size digits keep review labels independent of lesson assets.
    let font = [
        0o75557, 0o26227, 0o71747, 0o71717, 0o55711, 0o74717, 0o74757, 0o71111, 0o75757, 0o75717,
    ];
    let ms = (1000. * t).round() as u64;
    for (i, c) in format!("{:02}:{:02}.{:03}", ms / 60000, ms / 1000 % 60, ms % 1000)
        .chars()
        .enumerate()
    {
        let bits = c
            .to_digit(10)
            .map_or(if c == ':' { 0o02020 } else { 0o00002 }, |n| {
                font[n as usize]
            });
        for n in 0..15 {
            if bits & (1 << (14 - n)) != 0 {
                let rect = tiny_skia::Rect::from_xywh(
                    (x + 10 * i as u32 + 2 * (n % 3)) as f32,
                    (y + 2 * (n / 3)) as f32,
                    2.,
                    2.,
                )
                .unwrap();
                let mut paint = tiny_skia::Paint::default();
                paint.set_color_rgba8(194, 220, 245, 255);
                sheet.fill_rect(rect, &paint, Transform::identity(), None);
            }
        }
    }
}
