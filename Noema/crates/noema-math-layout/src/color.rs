//! OKLab lightness/chroma dimming and accessible sRGB contrast measures.
use noema_ir::Color;
fn srgb(c: u8) -> f64 {
    let x = c as f64 / 255.;
    if x <= 0.04045 {
        x / 12.92
    } else {
        libm::pow((x + 0.055) / 1.055, 2.4)
    }
}
fn encoded(linear: f64) -> u8 {
    let v = linear.clamp(0., 1.);
    let x = if v <= 0.0031308 {
        12.92 * v
    } else {
        1.055 * libm::pow(v, 1. / 2.4) - 0.055
    };
    (x * 255.).round() as u8
}
fn rgb(c: Color) -> [f64; 3] {
    [srgb(c[0]), srgb(c[1]), srgb(c[2])]
}
fn luminance(c: Color) -> f64 {
    let [r, g, b] = rgb(c);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
pub fn contrast(fg: Color, bg: Color) -> f64 {
    let a = luminance(fg);
    let b = luminance(bg);
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
/// Signed Lc, APCA-W3 0.0.98G-4g. Input colors must already be composited.
pub fn apca(fg: Color, bg: Color) -> f64 {
    let y = |c: Color| {
        let y: [f64; 3] = std::array::from_fn(|i| libm::pow(c[i] as f64 / 255., 2.4));
        let v = y[0] * 0.2126729 + y[1] * 0.7151522 + y[2] * 0.0721750;
        if v < 0.022 {
            v + libm::pow(0.022 - v, 1.414)
        } else {
            v
        }
    };
    let (text, back) = (y(fg), y(bg));
    if (text - back).abs() < 0.0005 {
        return 0.;
    }
    if back > text {
        let s = 1.14 * (libm::pow(back, 0.56) - libm::pow(text, 0.57));
        if s < 0.1 {
            0.
        } else {
            100. * (s - 0.027)
        }
    } else {
        let s = 1.14 * (libm::pow(back, 0.65) - libm::pow(text, 0.62));
        if s > -0.1 {
            0.
        } else {
            100. * (s + 0.027)
        }
    }
}
fn lab(c: Color) -> [f64; 3] {
    let [r, g, b] = rgb(c);
    let l = libm::cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    let m = libm::cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    let s = libm::cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}
fn unlab(l: f64, a: f64, b: f64) -> [f64; 3] {
    let cube = |x: f64| x * x * x;
    let x = cube(l + 0.3963377774 * a + 0.2158037573 * b);
    let y = cube(l - 0.1055613458 * a - 0.0638541728 * b);
    let z = cube(l - 0.0894841775 * a - 1.2914855480 * b);
    [
        4.0767416621 * x - 3.3077115913 * y + 0.2309699292 * z,
        -1.2684380046 * x + 2.6097574011 * y - 0.3413193965 * z,
        -0.0041960863 * x - 0.7034186147 * y + 1.707614701 * z,
    ]
}
fn sample(l: f64, a: f64, b: f64, alpha: u8) -> Color {
    let mut lo = 0.;
    let mut hi = 1.;
    let mut v = unlab(l, a, b);
    if !v.iter().all(|x| (0.0..=1.).contains(x)) {
        for _ in 0..12 {
            let mid = (lo + hi) * 0.5;
            v = unlab(l, a * mid, b * mid);
            if v.iter().all(|x| (0.0..=1.).contains(x)) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        v = unlab(l, a * lo, b * lo);
    }
    [encoded(v[0]), encoded(v[1]), encoded(v[2]), alpha]
}

fn composite(color: Color, background: Color, opacity: f64) -> Color {
    let alpha = (f64::from(color[3]) * opacity.clamp(0., 1.)).round() / 255.;
    let mut ink = [255; 4];
    for i in 0..3 {
        ink[i] =
            (alpha * f64::from(color[i]) + (1. - alpha) * f64::from(background[i])).round() as u8;
    }
    ink
}

fn with_lightness_floor(
    target: f64,
    prefer_light: bool,
    sample: impl Fn(f64) -> Color,
    score: impl Fn(Color) -> f64,
) -> Color {
    let preferred = sample(target);
    if score(preferred) >= 1. {
        return preferred;
    }
    let mut good = if prefer_light { 1. } else { 0. };
    let preferred_end = sample(good);
    let preferred_score = score(preferred_end);
    if preferred_score < 1. {
        let other = 1. - good;
        let other_end = sample(other);
        let other_score = score(other_end);
        if other_score < 1. {
            return if preferred_score >= other_score {
                preferred_end
            } else {
                other_end
            };
        }
        good = other;
    }
    let mut bad = target;
    for _ in 0..12 {
        let mid = (good + bad) * 0.5;
        if score(sample(mid)) >= 1. {
            good = mid;
        } else {
            bad = mid;
        }
    }
    sample(good)
}

/// Raise lightness only for low-contrast opaque text on dark panels.
/// Keep the source hue and as much chroma as fits in sRGB.
pub fn readable_text(c: Color, background: Color) -> Color {
    if contrast(c, background) >= 4.5 {
        return c;
    }
    let [l, a, b] = lab(c);
    with_lightness_floor(
        l,
        true,
        |v| sample(v, a, b, c[3]),
        |v| (contrast(v, background) / 4.5).min(apca(v, background).abs() / 60.),
    )
}

pub fn dim(c: Color, background: Color, is_text: bool) -> Color {
    let [l, a, b] = lab(c);
    let [back, ..] = lab(background);
    let target = back + (l - back) * 0.40;
    if !is_text {
        return sample(target, a * 0.45, b * 0.45, c[3]);
    }
    let make = |l| sample(l, a * 0.7, b * 0.7, c[3]);
    let score = |mut v: Color| {
        // Reserve one display-code step for interpolation between rounded keys.
        let lighter = lab(v)[0] > back;
        for channel in &mut v[..3] {
            *channel = if lighter {
                channel.saturating_sub(1)
            } else {
                channel.saturating_add(1)
            };
        }
        let ink = composite(v, background, 1.);
        (contrast(ink, background) / 4.5).min(apca(ink, background).abs() / 60.)
    };
    with_lightness_floor(target, l >= back, make, score)
}

/// Dim essential marks against their panel, preserving hue and contrast with
/// the same opacity compositing used for display.
pub fn dim_data(c: Color, background: Color, opacity: f64, amount: f64) -> Color {
    let [l, a, b] = lab(c);
    let [back, ..] = lab(background);
    let target = back + (l - back) * (1. - 0.60 * amount);
    let chroma = 1. - 0.52 * amount;
    let make = |l| sample(l, a * chroma, b * chroma, c[3]);
    // Leave room for quantization during display and key interpolation.
    let score = |v| (lab(composite(v, background, opacity))[0] - back).abs() / 0.142;
    with_lightness_floor(target, l >= back, make, score)
}
