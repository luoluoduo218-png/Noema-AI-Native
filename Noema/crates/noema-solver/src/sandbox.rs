use noema_ir::{Diagnostic, Point, Rect, Result};
/// These primitives are pure. Their analytic coordinate bounds hold at every
/// real time, independently of the keyframe sampling resolution.
pub fn eval(program: &str, p: &[f64], envelope: Rect, t: f64) -> Result<(Vec<Point>, bool)> {
    let bad = |msg: &str| {
        Diagnostic::error(
            "E_SANDBOX_ENVELOPE",
            "Pass1_Math",
            format!("{program}: {msg}"),
        )
    };
    if p.iter().chain(envelope.iter()).any(|x| !x.is_finite())
        || envelope[2] <= 0.
        || envelope[3] <= 0.
    {
        return Err(bad("invalid parameters or envelope"));
    }
    let (cx, cy, rx, ry, fx, fy) = match (program, p) {
        ("orbit", [x, y, a, b]) => (*x, *y, *a, *b, 1., 1.),
        ("orbit", [x, y, a, b, f]) => (*x, *y, *a, *b, *f, *f),
        ("lissajous", [x, y, a, b, f, g]) => (*x, *y, *a, *b, *f, *g),
        ("pulse", [x, y, r]) => (*x, *y, *r, *r, 1., 1.),
        ("pulse", [x, y, r, f]) => (*x, *y, *r, *r, *f, *f),
        _ => return Err(bad("unknown program or parameter signature")),
    };
    if rx < 0.
        || ry < 0.
        || cx - rx < envelope[0] - 1e-10
        || cy - ry < envelope[1] - 1e-10
        || cx + rx > envelope[0] + envelope[2] + 1e-10
        || cy + ry > envelope[1] + envelope[3] + 1e-10
    {
        return Err(bad(
            "declared rectangle excludes part of the analytic trajectory",
        ));
    }
    let tau = std::f64::consts::TAU;
    if program == "pulse" {
        let amplitude = 0.66 + 0.34 * libm::cos(t * tau * fx);
        Ok((
            (0..64)
                .map(|i| {
                    let a = tau * i as f64 / 64.;
                    [
                        cx + rx * amplitude * libm::cos(a),
                        cy + ry * amplitude * libm::sin(a),
                    ]
                })
                .collect(),
            true,
        ))
    } else {
        Ok((
            vec![[
                cx + rx * libm::cos(t * tau * fx),
                cy + ry * libm::sin(t * tau * fy),
            ]],
            false,
        ))
    }
}
