fn path(d: &str, n: usize) -> Result<Vec<C>, String> {
    use svgtypes::{SimplePathSegment::*, SimplifyingPathParser as Parser};
    let mut points = vec![];
    let mut at = C::cis(0.);
    let mut closed = false;
    for item in Parser::from(d) {
        if closed || points.len() > 262144 {
            return Err("one bounded SVG subpath required".into());
        }
        let (b, c, to) = match item.map_err(|e| e.to_string())? {
            MoveTo { x, y } if points.is_empty() => {
                at = C { re: x, im: -y };
                points.push(at);
                continue;
            }
            MoveTo { .. } => return Err("multiple SVG contours".into()),
            LineTo { x, y } => {
                at = C { re: x, im: -y };
                points.push(at);
                continue;
            }
            ClosePath => {
                closed = true;
                continue;
            }
            CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => (
                C { re: x1, im: -y1 },
                C { re: x2, im: -y2 },
                C { re: x, im: -y },
            ),
            Quadratic { x1, y1, x, y } => {
                let p = C { re: x1, im: -y1 };
                let q = C { re: x, im: -y };
                (
                    (at + p.scale(2.)).scale(1. / 3.),
                    (q + p.scale(2.)).scale(1. / 3.),
                    q,
                )
            }
        };
        for k in 1..=256 {
            let t = k as f64 / 256.;
            let u = 1. - t;
            points.push(
                at.scale(u * u * u)
                    + b.scale(3. * u * u * t)
                    + c.scale(3. * u * t * t)
                    + to.scale(t * t * t),
            )
        }
        at = to
    }
    if !closed || points.len() < 3 {
        return Err("expected a closed SVG d attribute ending in Z".into());
    }
    points.push(points[0]);
    let mut z = arclength(&points, n)?;
    let center = z
        .iter()
        .copied()
        .reduce(|a, b| a + b)
        .unwrap()
        .scale(1. / n as f64);
    let scale = z
        .iter()
        .map(|a| (*a + center.scale(-1.)).magnitude())
        .fold(0., f64::max);
    if !scale.is_finite() || scale <= 1e-12 {
        return Err("degenerate curve".into());
    }
    for v in &mut z {
        *v = (*v + center.scale(-1.)).scale(1. / scale)
    }
    Ok(z)
}
