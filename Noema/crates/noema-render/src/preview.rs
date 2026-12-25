//! Small, in-memory visual queries over the very same callback used for export.
use noema_ir::FrameClock;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

pub struct Preview {
    pub frames: Vec<usize>,
    pub tile: [u32; 2],
    pub png: Vec<u8>,
}

/// Resolve a bounded request without invoking the painter.
pub fn preview_layout(
    clock: FrameClock,
    width: u32,
    height: u32,
    at: &[f64],
    crop: Option<[u32; 4]>,
) -> Result<(Vec<usize>, [u32; 2]), String> {
    if at.len() > 3 || super::bytes(width, height)? > 128 << 20 {
        return Err("preview expects up to 3 times and at most 128 MiB of source pixels".into());
    }
    let mut frames = Vec::with_capacity(3);
    if at.is_empty() {
        frames.extend([0, clock.frames / 2, clock.frames - 1]);
        frames.dedup();
    } else {
        for &t in at {
            let k = clock
                .sample_at(t)
                .ok_or("preview time outside [0,duration)")?;
            if !frames.contains(&k) {
                frames.push(k);
            }
        }
    }
    let (w, h) = if let Some([x, y, w, h]) = crop {
        if w == 0
            || h == 0
            || x.checked_add(w).is_none_or(|v| v > width)
            || y.checked_add(h).is_none_or(|v| v > height)
            || w > 1440 / frames.len() as u32
            || h > 900
        {
            return Err("crop must fit source and total strip must fit 1440x900".into());
        }
        (w, h)
    } else {
        let limit = if frames.len() == 1 { 960. } else { 400. };
        let scale = (limit / width as f64).min(720. / height as f64).min(1.);
        (
            ((width as f64 * scale).round() as u32).max(1),
            ((height as f64 * scale).round() as u32).max(1),
        )
    };
    Ok((frames, [w, h]))
}

/// Sample up to three chapter-local times. An empty slice means first, middle
/// and last. A crop is [left, top, width, height] in delivery pixels, 1:1.
/// No encoder, files or full frame sequence are involved.
pub fn preview_frames(
    clock: FrameClock,
    width: u32,
    height: u32,
    at: &[f64],
    crop: Option<[u32; 4]>,
    mut draw: impl FnMut(usize, &mut [u8]) -> Result<(), String>,
) -> Result<Preview, String> {
    let (frames, [w, h]) = preview_layout(clock, width, height, at, crop)?;
    let mut sheet = Pixmap::new(w * frames.len() as u32, h).ok_or("invalid preview dimensions")?;
    let mut source = Pixmap::new(width, height).ok_or("invalid frame dimensions")?;
    for (i, &frame) in frames.iter().enumerate() {
        draw(frame, source.data_mut())?;
        preview_blit(&mut sheet, &source, [i as u32 * w, 0, w, h], crop)?;
    }
    Ok(Preview {
        frames,
        tile: [w, h],
        png: sheet.encode_png().map_err(|e| e.to_string())?,
    })
}

/// Composite a full-resolution sample. Device crops are never rescaled.
pub fn preview_blit(
    sheet: &mut Pixmap,
    source: &Pixmap,
    [left, top, w, h]: [u32; 4],
    crop: Option<[u32; 4]>,
) -> Result<(), String> {
    let (width, height) = (source.width(), source.height());
    let stride = sheet.width() as usize;
    if w == 0
        || h == 0
        || left.checked_add(w).is_none_or(|r| r > sheet.width())
        || top.checked_add(h).is_none_or(|b| b > sheet.height())
    {
        return Err("invalid tile".into());
    }
    if let Some([x, y, cw, ch]) = crop {
        if (cw, ch) != (w, h)
            || x.checked_add(w).is_none_or(|r| r > width)
            || y.checked_add(h).is_none_or(|b| b > height)
        {
            return Err("invalid device crop".into());
        }
        for row in 0..h {
            let start = ((row + y) as usize * width as usize + x as usize) * 4;
            let target = ((row + top) as usize * stride + left as usize) * 4;
            sheet.data_mut()[target..target + w as usize * 4]
                .copy_from_slice(&source.data()[start..start + w as usize * 4]);
        }
    } else {
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };
        let transform = Transform::from_row(
            w as f32 / width as f32,
            0.,
            0.,
            h as f32 / height as f32,
            left as f32,
            top as f32,
        );
        sheet.draw_pixmap(0, 0, source.as_ref(), &paint, transform, None);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn samples_the_export_grid_and_crops_without_rescaling() {
        let clock = FrameClock::new(1., 30).unwrap();
        let p = preview_frames(
            clock,
            20,
            12,
            &[0.3, 0.301, 0.99],
            Some([5, 2, 3, 1]),
            |k, pixels| {
                for (j, p) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    p.copy_from_slice(&[j as u8, k as u8, 0, 255]);
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(p.frames, [9, 29]);
        let s = Pixmap::decode_png(&p.png).unwrap();
        assert_eq!((s.width(), s.height()), (6, 1));
        assert_eq!(&s.data()[12..16], &[45, 29, 0, 255]);
        for at in [&[1.][..], &[-0.1], &[f64::NAN], &[0.; 4]] {
            assert!(preview_frames(clock, 16, 9, at, None, |_, _| unreachable!()).is_err());
        }
        assert!(preview_frames(
            clock,
            16,
            9,
            &[],
            Some([u32::MAX, 0, 1, 1]),
            |_, _| unreachable!()
        )
        .is_err());
    }
}
