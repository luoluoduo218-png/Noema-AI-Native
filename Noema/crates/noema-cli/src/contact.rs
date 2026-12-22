use super::*;
use noema_checker::Report;
use tiny_skia::{Color, Paint, PathBuilder, Pixmap, Stroke, Transform};
pub fn save_flagged(ir: &ResolvedScene, r: &Report, p: &Path) -> Result<()> {
    if r.hard_errors.is_empty() && r.diagnostics.is_empty() {
        return Ok(());
    }
    let h = 320;
    let w = ((ir.viewport[0] / ir.viewport[1] * h as f64).round() as u32).clamp(1, 1920);
    let mut sheet = Pixmap::new(w * 2, h * 2).ok_or_else(|| fail("contact sheet size"))?;
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(249, 119, 88, 255));
    let draw_time = r
        .diagnostics
        .first()
        .and_then(|d| ir.beats.iter().find(|b| Some(&b.id) == d.beat_id.as_ref()))
        .map_or(0., |b| b.start);
    for row in 0..2 {
        let t = r
            .hard_errors
            .get(row)
            .or(r.hard_errors.first())
            .map_or(draw_time, |f| f.time);
        let data = noema_render::rgba(ir, t, w, h).map_err(fail)?;
        let img =
            tiny_skia::PixmapRef::from_bytes(&data, w, h).ok_or_else(|| fail("frame size"))?;
        for col in 0..2 {
            sheet.draw_pixmap(
                col * w as i32,
                row as i32 * h as i32,
                img,
                &Default::default(),
                Transform::identity(),
                None,
            );
        }
        for f in r.hard_errors.iter().filter(|f| (f.time - t).abs() < 1e-8) {
            let [x, y, rw, rh] = f.region;
            let sx = w as f64 / ir.viewport[0];
            let sy = h as f64 / ir.viewport[1];
            if let Some(rect) = tiny_skia::Rect::from_xywh(
                (w as f64 + x * sx) as f32,
                ((row as u32 * h) as f64 + y * sy) as f32,
                (rw * sx).max(2.) as f32,
                (rh * sy).max(2.) as f32,
            ) {
                sheet.stroke_path(
                    &PathBuilder::from_rect(rect),
                    &paint,
                    &Stroke {
                        width: 2.5,
                        ..Default::default()
                    },
                    Transform::identity(),
                    None,
                );
            }
        }
    }
    save(p, &sheet.encode_png().map_err(|e| fail(e.to_string()))?)
}

/// Overview and local detail for each representative event, capped to keep review small.
pub fn evidence(
    ir: &ResolvedScene,
    events: &[(f64, Option<Rect>)],
    out: &Path,
) -> Result<Vec<(f64, Option<Rect>)>> {
    let mut rows: Vec<(f64, Option<Rect>)> = Vec::new();
    for &(t, rect) in events {
        if rows
            .iter()
            .any(|&(prev, region)| (prev - t).abs() < 1e-8 && region == rect)
        {
            continue;
        }
        rows.push((t, rect));
        if rows.len() == 6 {
            break;
        }
    }
    if rows.is_empty() {
        return Err(fail("no evidence frames"));
    }
    let w = 480u32;
    let h = (w as f64 * ir.viewport[1] / ir.viewport[0])
        .round()
        .clamp(1., 800.) as u32;
    let mut sheet = Pixmap::new(w * 2, h * rows.len() as u32)
        .ok_or_else(|| fail("evidence sheet dimensions"))?;
    for (row, &(t, region)) in rows.iter().enumerate() {
        let data = noema_render::rgba(ir, t, 2 * w, 2 * h).map_err(fail)?;
        let pix = tiny_skia::PixmapRef::from_bytes(&data, 2 * w, 2 * h)
            .ok_or_else(|| fail("evidence raster"))?;
        let xscale = (2 * w) as f64 / ir.viewport[0];
        let yscale = (2 * h) as f64 / ir.viewport[1];
        let r = region.unwrap_or([0., 0., ir.viewport[0], ir.viewport[1]]);
        let x = ((r[0] + r[2] / 2.) * xscale - w as f64 / 2.)
            .round()
            .clamp(0., w as f64) as u32;
        let y = ((r[1] + r[3] / 2.) * yscale - h as f64 / 2.)
            .round()
            .clamp(0., h as f64) as u32;
        // Copy both views into their own cells so no transform spills into a neighboring row.
        for j in 0..h {
            let dest = (row * h as usize + j as usize) * (2 * w) as usize * 4;
            for i in 0..w {
                let pos = ((2 * j * 2 * w + 2 * i) * 4) as usize;
                let dst = dest + i as usize * 4;
                sheet.data_mut()[dst..dst + 4].copy_from_slice(&pix.data()[pos..pos + 4]);
            }
            let src = (((y + j) * 2 * w + x) * 4) as usize;
            let dst = dest + 4 * w as usize;
            sheet.data_mut()[dst..dst + 4 * w as usize]
                .copy_from_slice(&pix.data()[src..src + 4 * w as usize]);
        }
    }
    save(out, &sheet.encode_png().map_err(|e| fail(e.to_string()))?)?;
    Ok(rows)
}
