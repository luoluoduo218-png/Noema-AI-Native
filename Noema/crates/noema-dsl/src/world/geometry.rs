//! Deterministic elementary geometry in mathematical world coordinates.
use crate::token::{argument, only_id, split, Input, Token, Unit};
use noema_ir::{GeometryRecipe, Point, Result, SemanticScene, Value};
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

type Options<'a> = BTreeMap<&'a str, &'a [Token]>;

fn options<'a>(arguments: &[&'a [Token]]) -> Result<Options<'a>> {
    let mut named = Options::new();
    for item in arguments {
        let (name, value) = argument(item)?;
        if named.insert(name, value).is_some() {
            return Err(Input::new(item).err(format!("duplicate geometry option '{name}'")));
        }
    }
    Ok(named)
}

fn required<'a>(options: &mut Options<'a>, name: &str, at: &Input<'_>) -> Result<&'a [Token]> {
    options
        .remove(name)
        .ok_or_else(|| at.err(format!("missing geometry option '{name}'")))
}

fn optional_alias<'a>(
    options: &mut Options<'a>,
    first: &str,
    second: &str,
    at: &Input<'_>,
) -> Result<Option<&'a [Token]>> {
    match (options.remove(first), options.remove(second)) {
        (Some(_), Some(_)) => Err(at.err(format!("use either '{first}' or '{second}'"))),
        (a, b) => Ok(a.or(b)),
    }
}

fn finish(options: &Options<'_>, at: &Input<'_>) -> Result<()> {
    if let Some(name) = options.keys().next() {
        Err(at.err(format!("unknown geometry option '{name}'")))
    } else {
        Ok(())
    }
}

fn point(source: &str, tokens: &[Token], scene: &SemanticScene) -> Result<Point> {
    let values = super::vector(source, tokens, scene)?;
    values
        .try_into()
        .map_err(|_| Input::new(tokens).err("expected a two-coordinate point"))
}

fn stroke(points: Vec<Point>, closed: bool, fill: bool) -> GeometryRecipe {
    GeometryRecipe::Stroke {
        points,
        closed,
        fill,
    }
}

fn checked_stroke(
    points: Vec<Point>,
    closed: bool,
    fill: bool,
    at: &Input<'_>,
) -> Result<GeometryRecipe> {
    if points.iter().flatten().any(|x| !x.is_finite()) {
        return Err(at.err("geometry exceeds the finite coordinate range"));
    }
    if points.len() > 1 && points.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(at.err("coincident points make this geometry degenerate"));
    }
    Ok(stroke(points, closed, fill))
}

fn direction(first: Point, second: Point, at: &Input<'_>) -> Result<(Point, f64)> {
    let delta = [second[0] - first[0], second[1] - first[1]];
    let length = libm::hypot(delta[0], delta[1]);
    if !length.is_finite() || length == 0. {
        return Err(at.err("a ray or line requires finite, distinct endpoints"));
    }
    Ok(([delta[0] / length, delta[1] / length], length))
}

fn positive(value: f64, label: &str, at: &Input<'_>) -> Result<f64> {
    if value.is_finite() && value > 0. {
        Ok(value)
    } else {
        Err(at.err(format!("{label} must be finite and positive")))
    }
}

fn degrees(input: &[Token]) -> Result<f64> {
    let mut p = Input::new(input);
    let value = p.quantity(Unit::Degrees, false)?;
    p.finish()?;
    Ok(value)
}

fn arc(
    center: Point,
    radius: f64,
    start: f64,
    sweep: f64,
    closed: bool,
    at: &Input<'_>,
) -> Result<GeometryRecipe> {
    let radius = positive(radius, "radius", at)?;
    if !sweep.is_finite() || sweep == 0. || sweep.abs() > TAU {
        return Err(at.err("an arc needs a nonzero sweep of at most 360deg"));
    }
    // Uniform arclength samples give stable sub-pixel outlines at common zooms.
    let segments = libm::ceil(sweep.abs() * 96. / TAU).max(2.) as usize;
    let count = segments + usize::from(!closed);
    let points = (0..count)
        .map(|i| {
            let angle = start + sweep * (i as f64 / segments as f64);
            [
                center[0] + radius * libm::cos(angle),
                center[1] + radius * libm::sin(angle),
            ]
        })
        .collect();
    checked_stroke(points, closed, false, at)
}

fn radial(
    source: &str,
    name: &str,
    args: &[&[Token]],
    scene: &SemanticScene,
    at: &Input<'_>,
) -> Result<GeometryRecipe> {
    let coordinates = |ts| point(source, ts, scene);
    let numeric = |ts| super::scalar(source, ts, scene);
    let closed = name == "circle";
    let (center, radius, start_degrees, sweep_degrees) = if args
        .first()
        .is_some_and(|arg| arg.get(1).is_some_and(|t| t.text == ":"))
    {
        let mut named = options(args)?;
        let center = named
            .remove("center")
            .map(coordinates)
            .transpose()?
            .unwrap_or([0., 0.]);
        let radius = numeric(required(&mut named, "radius", at)?)?;
        let (start, sweep) = if closed {
            (0., 360.)
        } else {
            let start = optional_alias(&mut named, "from", "start", at)?
                .map(degrees)
                .transpose()?
                .unwrap_or(0.);
            let end = optional_alias(&mut named, "to", "end", at)?;
            let sweep = match (end, named.remove("sweep")) {
                (Some(end), None) => degrees(end)? - start,
                (None, Some(sweep)) => degrees(sweep)?,
                _ => return Err(at.err("arc expects exactly one of to: or sweep:")),
            };
            (start, sweep)
        };
        finish(&named, at)?;
        (center, radius, start, sweep)
    } else {
        match (closed, args) {
            (true, [radius]) => ([0., 0.], numeric(radius)?, 0., 360.),
            (true, [center, radius]) => (coordinates(center)?, numeric(radius)?, 0., 360.),
            (false, [center, radius, from, to]) => {
                let start = degrees(from)?;
                (
                    coordinates(center)?,
                    numeric(radius)?,
                    start,
                    degrees(to)? - start,
                )
            }
            _ => return Err(at.err(format!("invalid positional arguments for {name}"))),
        }
    };
    if !sweep_degrees.is_finite() || sweep_degrees.abs() > 360. {
        return Err(at.err("an arc sweep must be at most 360deg"));
    }
    arc(
        center,
        radius,
        (start_degrees % 360.).to_radians(),
        if closed {
            TAU
        } else {
            sweep_degrees.to_radians()
        },
        closed,
        at,
    )
}

fn angle_mark(
    source: &str,
    name: &str,
    args: &[&[Token]],
    scene: &SemanticScene,
    at: &Input<'_>,
) -> Result<GeometryRecipe> {
    let [a, origin, b, tail @ ..] = args else {
        return Err(at.err(format!("{name} needs a, vertex, b")));
    };
    let origin = point(source, origin, scene)?;
    let (u, a_length) = direction(origin, point(source, a, scene)?, at)?;
    let (v, b_length) = direction(origin, point(source, b, scene)?, at)?;
    let right = name == "right_angle";
    let option = if right { "size" } else { "radius" };
    let size = match tail {
        [] => a_length.min(b_length) * 0.25,
        [single] if single.get(1).is_some_and(|t| t.text == ":") => {
            let (label, content) = argument(single)?;
            if label != option {
                return Err(at.err(format!("{name} expects '{option}:'")));
            }
            super::scalar(source, content, scene)?
        }
        [single] => super::scalar(source, single, scene)?,
        _ => return Err(at.err(format!("{name} accepts at most one '{option}:' option"))),
    };
    let size = positive(size, option, at)?;
    let dot = u[0] * v[0] + u[1] * v[1];
    let cross = u[0] * v[1] - u[1] * v[0];
    if right {
        // Vectors are normalized before this check, so the criterion is dimensionless.
        if dot.abs() > 1e-10 {
            return Err(at.err("right_angle requires perpendicular rays"));
        }
        let offset = |w: Point| [origin[0] + size * w[0], origin[1] + size * w[1]];
        checked_stroke(
            vec![offset(u), offset([u[0] + v[0], u[1] + v[1]]), offset(v)],
            false,
            false,
            at,
        )
    } else {
        let sweep = if cross == 0. && dot < 0. {
            PI
        } else {
            libm::atan2(cross, dot)
        };
        arc(origin, size, libm::atan2(u[1], u[0]), sweep, false, at)
    }
}

fn polygon(
    source: &str,
    args: &[&[Token]],
    fill: bool,
    scene: &SemanticScene,
    at: &Input<'_>,
) -> Result<GeometryRecipe> {
    let vertices: Vec<&[Token]> = match args {
        [[list]] if list.text == "[" => split(list.children("[")?).collect(),
        [[keyword, colon, list]] if keyword.text == "points" && colon.text == ":" => {
            split(list.children("[")?).collect()
        }
        _ => args.to_vec(),
    };
    if !(3..=513).contains(&vertices.len()) {
        return Err(at.err("polygon requires 3 to 512 vertices"));
    }
    let mut points = vertices
        .into_iter()
        .map(|vertex| point(source, vertex, scene))
        .collect::<Result<Vec<_>>>()?;
    if points.first() == points.last() {
        points.pop();
    }
    if !(3..=512).contains(&points.len()) || !simple_polygon(&points) {
        return Err(at.err("polygon needs distinct vertices and a simple nonzero-area boundary"));
    }
    checked_stroke(points, true, fill, at)
}

fn simple_polygon(points: &[Point]) -> bool {
    // Predicates work on a normalized copy to keep orientation products finite.
    let scale = points.iter().flatten().fold(0_f64, |m, &x| m.max(x.abs()));
    if scale == 0. || !scale.is_finite() {
        return false;
    }
    let normalized: Vec<Point> = points
        .iter()
        .map(|p| [p[0] / scale, p[1] / scale])
        .collect();
    let n = normalized.len();
    let orientation = |a: Point, b: Point, c: Point| {
        let ab = [b[0] - a[0], b[1] - a[1]];
        let ac = [c[0] - a[0], c[1] - a[1]];
        ab[0] * ac[1] - ab[1] * ac[0]
    };
    let on_segment = |p: Point, a: Point, b: Point| {
        (0..2).all(|i| p[i] >= a[i].min(b[i]) && p[i] <= a[i].max(b[i]))
    };
    let intersects = |a, b, c, d| {
        let (ab_c, ab_d, cd_a, cd_b) = (
            orientation(a, b, c),
            orientation(a, b, d),
            orientation(c, d, a),
            orientation(c, d, b),
        );
        (ab_c > 0. && ab_d < 0. || ab_c < 0. && ab_d > 0.)
            && (cd_a > 0. && cd_b < 0. || cd_a < 0. && cd_b > 0.)
            || ab_c == 0. && on_segment(c, a, b)
            || ab_d == 0. && on_segment(d, a, b)
            || cd_a == 0. && on_segment(a, c, d)
            || cd_b == 0. && on_segment(b, c, d)
    };
    for i in 0..n {
        let (a, b) = (normalized[i], normalized[(i + 1) % n]);
        if a == b {
            return false;
        }
        let c = normalized[(i + 2) % n];
        // Adjacent edges may share one vertex, but cannot backtrack along each other.
        if orientation(a, b, c) == 0. && (on_segment(c, a, b) || on_segment(a, b, c)) {
            return false;
        }
        for j in i + 2..n {
            if i == 0 && j + 1 == n {
                continue;
            }
            if intersects(a, b, normalized[j], normalized[(j + 1) % n]) {
                return false;
            }
        }
    }
    let first = normalized[0];
    (1..n - 1)
        .map(|i| orientation(first, normalized[i], normalized[i + 1]))
        .sum::<f64>()
        != 0.
}

fn partition(
    source: &str,
    args: &[&[Token]],
    scene: &SemanticScene,
    at: &Input<'_>,
) -> Result<GeometryRecipe> {
    let (positional, tail) = match args.split_first() {
        Some((head, tail)) if !head.get(1).is_some_and(|t| t.text == ":") => (Some(*head), tail),
        _ => (None, args),
    };
    let mut named = options(tail)?;
    let weights = match positional {
        Some(weights) => weights,
        None => required(&mut named, "weights", at)?,
    };
    let weights = super::vector(source, weights, scene)?;
    if !(1..=512).contains(&weights.len()) || weights.iter().any(|x| !x.is_finite() || *x <= 0.) {
        return Err(at.err("partition_rect requires 1 to 512 positive finite weights"));
    }
    let length = |named: &mut Options<'_>, name, default| {
        let value = named
            .remove(name)
            .map(|ts| super::scalar(source, ts, scene))
            .transpose()?
            .unwrap_or(default);
        positive(value, name, at)
    };
    let width = length(&mut named, "width", 4.)?;
    let height = length(&mut named, "height", 2.)?;
    let origin = named
        .remove("origin")
        .map(|ts| point(source, ts, scene))
        .transpose()?
        .unwrap_or([-width * 0.5, -height * 0.5]);
    let axis = match named.remove("axis").map(only_id).transpose()?.as_deref() {
        None | Some("x" | "horizontal") => 0,
        Some("y" | "vertical") => 1,
        _ => return Err(at.err("partition axis must be x or y")),
    };
    finish(&named, at)?;
    let end = [origin[0] + width, origin[1] + height];
    if (0..2).any(|i| !end[i].is_finite() || end[i] <= origin[i]) {
        return Err(at.err("partition rectangle falls outside the finite coordinate range"));
    }
    let max_weight = weights.iter().copied().fold(0_f64, f64::max);
    let total: f64 = weights.iter().map(|w| w / max_weight).sum();
    let extents = [width, height];
    let (mut fraction, mut start) = (0., origin[axis]);
    let mut paths = Vec::with_capacity(weights.len());
    for (index, weight) in weights.iter().enumerate() {
        fraction += weight / max_weight / total;
        let stop = if index + 1 == weights.len() {
            end[axis]
        } else {
            origin[axis] + extents[axis] * fraction
        };
        if stop <= start {
            return Err(at.err("partition weights are too imbalanced to represent each part"));
        }
        let (lo, hi) = if axis == 0 {
            ([start, origin[1]], [stop, end[1]])
        } else {
            ([origin[0], start], [end[0], stop])
        };
        paths.push(vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]]);
        start = stop;
    }
    Ok(GeometryRecipe::PolygonSet { paths, fill: true })
}

pub fn value(
    source: &str,
    ty: &str,
    tokens: &[Token],
    scene: &SemanticScene,
) -> Result<Option<Value>> {
    let at = Input::new(tokens);
    let constructor = at.peek();
    let geometry = match constructor {
        "[" if ty == "point" => stroke(vec![point(source, tokens, scene)?], false, false),
        "point" if ty == "point" => {
            let arguments = super::call_args(tokens)?;
            let numeric = |ts| super::scalar(source, ts, scene);
            let coordinates = match arguments.as_slice() {
                [position] => point(source, position, scene)?,
                [x, y] if x.get(1).is_some_and(|t| t.text == ":") => {
                    let mut named = options(&[x, y])?;
                    let position = [
                        numeric(required(&mut named, "x", &at)?)?,
                        numeric(required(&mut named, "y", &at)?)?,
                    ];
                    finish(&named, &at)?;
                    position
                }
                [x, y] => [numeric(x)?, numeric(y)?],
                _ => return Err(at.err("point expects two coordinates")),
            };
            stroke(vec![coordinates], false, false)
        }
        "segment" | "line" if matches!(ty, "curve" | "segment" | "line") => {
            let args = super::call_args(tokens)?;
            let [a, b] = args.as_slice() else {
                return Err(at.err(format!("{constructor} expects two endpoints")));
            };
            let from = point(source, a, scene)?;
            let to = point(source, b, scene)?;
            direction(from, to, &at)?;
            if constructor == "segment" {
                stroke(vec![from, to], false, false)
            } else {
                GeometryRecipe::InfiniteLine { from, to }
            }
        }
        "circle" | "arc" if matches!(ty, "curve" | "circle" | "arc") => {
            radial(source, constructor, &super::call_args(tokens)?, scene, &at)?
        }
        "angle_arc" | "right_angle" if matches!(ty, "curve" | "angle_arc" | "right_angle") => {
            angle_mark(source, constructor, &super::call_args(tokens)?, scene, &at)?
        }
        "polygon" if matches!(ty, "curve" | "region" | "polygon") => polygon(
            source,
            &super::call_args(tokens)?,
            ty == "region",
            scene,
            &at,
        )?,
        "region" if ty == "region" => {
            let args = super::call_args(tokens)?;
            if let [boundary] = args.as_slice() {
                if let Ok(id) = only_id(boundary) {
                    let Some(Value::Geometry(GeometryRecipe::Stroke {
                        points,
                        closed: true,
                        ..
                    })) = scene.world.get(&id).map(|entry| &entry.value)
                    else {
                        return Err(at.err("region requires a closed boundary or a list of points"));
                    };
                    stroke(points.clone(), true, true)
                } else {
                    polygon(source, &args, true, scene, &at)?
                }
            } else {
                polygon(source, &args, true, scene, &at)?
            }
        }
        "partition_rect" if ty == "region" => {
            partition(source, &super::call_args(tokens)?, scene, &at)?
        }
        _ => return Ok(None),
    };
    Ok(Some(Value::Geometry(geometry)))
}
