use crate::token::*;
use noema_ir::{Entity, Result, SemanticScene, Value};
use noema_math::{
    angle_degrees, construct_integer_3x3, eigen2, eigenvalues, nice_matrix, real_eigenvectors, Expr,
};
use std::collections::BTreeMap;
mod declarations;
mod discrete;
mod geometry;
mod primitives;
mod probability;
mod relativity;

fn numbers(scene: &SemanticScene) -> BTreeMap<String, f64> {
    let mut values = BTreeMap::from([("pi".into(), std::f64::consts::PI)]);
    values.extend(scene.world.iter().filter_map(|(k, e)| match e.value {
        Value::Scalar(x) => Some((k.clone(), x)),
        _ => None,
    }));
    values
}

fn numeric_bindings(scene: &SemanticScene) -> BTreeMap<String, f64> {
    let mut values = numbers(scene);
    values.extend(
        scene
            .world
            .iter()
            .filter_map(|(id, entry)| match entry.value {
                Value::Parameter(value) => Some((id.clone(), value)),
                _ => None,
            }),
    );
    values
}

pub fn scalar(s: &str, ts: &[Token], scene: &SemanticScene) -> Result<f64> {
    let p = Input::new(ts);
    if matches!(
        p.peek(),
        "sum" | "div" | "curl" | "integrate" | "integral" | "limit"
    ) && ts.len() == 2
    {
        if let Some(Value::Scalar(value)) = primitives::value(s, "scalar", ts, scene)? {
            return Ok(value);
        }
    }
    if p.peek() == "density_at" && ts.len() == 2 {
        let Some(Value::Scalar(value)) = probability::value(s, ts, scene)? else {
            unreachable!()
        };
        return Ok(value);
    }
    match Expr::parse(&declarations::expression_text(ts, scene)?)
        .and_then(|e| e.eval(&numeric_bindings(scene)))
    {
        Ok(value) => Ok(value),
        Err(problem) => {
            let extended = ts.iter().any(|t| {
                ["at", "evaluate", "laplacian", "component", "trace"].contains(&t.text.as_str())
            });
            if !extended {
                return Err(p.err(problem));
            }
            match relativity::arithmetic(s, ts, scene)? {
                Value::Scalar(value) => Ok(value),
                _ => Err(p.err("expected a numeric scalar")),
            }
        }
    }
}
pub fn vector(s: &str, ts: &[Token], scene: &SemanticScene) -> Result<Vec<f64>> {
    let mut p = Input::new(ts);
    if p.peek() == "tangent_line" {
        let args = call_args(ts)?;
        arity(&args, 2, &p)?;
        let (k, v) = argument(args[1])?;
        if k != "at" {
            return Err(p.err("tangent_line expects at: scalar"));
        }
        let mut vars = numbers(scene);
        vars.insert("x".into(), scalar(s, v, scene)?);
        let slope = expr(s, args[0], scene)?
            .derivative("x")
            .eval(&vars)
            .map_err(|m| p.err(m))?;
        return Ok(vec![1.0, slope]);
    }
    let v = if p.peek() == "[" {
        split(p.group("[")?)
            .map(|ts| scalar(s, ts, scene))
            .collect::<Result<_>>()?
    } else {
        let id = only_id(ts)?;
        match &scene.world.get(&id).map(|x| &x.value) {
            Some(Value::Vector(v)) => return Ok(v.to_vec()),
            Some(Value::Geometry(noema_ir::GeometryRecipe::Stroke { points, .. }))
                if points.len() == 1 =>
            {
                return Ok(points[0].to_vec())
            }
            _ => return Err(p.err(format!("'{id}' is not a vector"))),
        }
    };
    p.finish()?;
    Ok(v)
}
fn matrix(s: &str, ts: &[Token], scene: &SemanticScene) -> Result<Vec<Vec<f64>>> {
    let mut p = Input::new(ts);
    if p.peek() == "[" {
        let rows: Vec<_> = split(p.group("[")?)
            .map(|r| vector(s, r, scene))
            .collect::<Result<_>>()?;
        p.finish()?;
        if rows.is_empty() || rows[0].is_empty() || rows.iter().any(|r| r.len() != rows[0].len()) {
            return Err(p.err("expected a rectangular nonempty matrix"));
        }
        Ok(rows)
    } else {
        let id = only_id(ts)?;
        match scene.world.get(&id).map(|e| &e.value) {
            Some(Value::Matrix(a)) => Ok(a.clone()),
            _ => Err(p.err(format!("'{id}' is not a matrix"))),
        }
    }
}
fn expr(_s: &str, ts: &[Token], scene: &SemanticScene) -> Result<Expr> {
    if ts.len() == 1 {
        match scene.world.get(&ts[0].text).map(|e| &e.value) {
            Some(Value::Expression(src)) => {
                return Expr::parse(src).map_err(|m| Input::new(ts).err(m))
            }
            _ => {}
        }
    }
    Expr::parse(&declarations::expression_text(ts, scene)?).map_err(|m| Input::new(ts).err(m))
}
fn call_args(ts: &[Token]) -> Result<Vec<&[Token]>> {
    if ts.len() != 2 {
        return Err(Input::new(ts).err("expected a function call"));
    }
    Ok(split(ts[1].children("(")?).collect())
}
fn arity(args: &[&[Token]], n: usize, p: &Input) -> Result<()> {
    if args.len() == n {
        Ok(())
    } else {
        Err(p.err(format!("expected {n} arguments, found {}", args.len())))
    }
}
fn integer(x: f64) -> Option<i32> {
    if x >= i32::MIN as f64 && x <= i32::MAX as f64 && x.fract() == 0.0 {
        Some(x as i32)
    } else {
        None
    }
}
fn world_value(s: &str, ty: &str, ts: &[Token], scene: &SemanticScene) -> Result<Vec<Value>> {
    if ty == "dist" {
        return probability::declaration(s, ts, scene).map(|value| vec![value]);
    }
    if let Some(value) = probability::value(s, ts, scene)? {
        return Ok(vec![value]);
    }
    if let Some(value) = discrete::value(s, ty, ts, scene)? {
        return Ok(vec![value]);
    }
    if let Some(value) = geometry::value(s, ty, ts, scene)? {
        return Ok(vec![value]);
    }
    if let Some(value) = primitives::value(s, ty, ts, scene)? {
        return Ok(vec![value]);
    }
    let p = Input::new(ts);
    let fun = p.peek();
    let error = |m: String| {
        if let Some(t) = ts.first() {
            t.err("E_MATH", m)
        } else {
            p.err(m)
        }
    };
    let one = match fun {
        "contours" => relativity::contour_view(ts, scene)?,
        "parallel_geodesics" => relativity::bundle(s, ts, scene)?,
        "infinitesimal_cell" => relativity::region(s, ts, scene)?,
        "levi_civita_connection" => relativity::connection(ts, scene)?,
        "component" | "trace" if ts.len() == 2 => relativity::contraction(s, ts, scene)?,
        "at" | "evaluate" | "grad" | "gradient" | "laplacian" if ts.len() == 2 => {
            relativity::calculus(s, ts, scene)?
        }
        "sandbox" => {
            let mut options = BTreeMap::new();
            for a in call_args(ts)? {
                let (k, v) = argument(a)?;
                if options.insert(k, v).is_some() {
                    return Err(p.err("duplicate sandbox argument"));
                }
            }
            let mut take = |k: &str| {
                options
                    .remove(k)
                    .ok_or_else(|| p.err(format!("missing sandbox argument '{k}'")))
            };
            let program = only_id(take("program")?)?;
            if !matches!(program.as_str(), "orbit" | "pulse" | "lissajous") {
                return Err(p.err("unknown pure geometry program"));
            }
            let params = vector(s, take("params")?, scene)?;
            let envelope: [f64; 4] = vector(s, take("envelope")?, scene)?
                .try_into()
                .map_err(|_| p.err("sandbox envelope requires x,y,width,height"))?;
            let tier = only_id(take("tier")?)?;
            if !matches!(tier.as_str(), "Tier1CpuPure" | "Tier3GpuOnly")
                || envelope[2] <= 0.0
                || envelope[3] <= 0.0
            {
                return Err(p.err("invalid sandbox determinism tier or envelope"));
            }
            if !options.is_empty() {
                return Err(p.err("unknown sandbox argument"));
            }
            Value::Procedural {
                program,
                params,
                envelope,
                tier,
            }
        }
        "grid_2d" => {
            let args = call_args(ts)?;
            let ghost = match &args[..] {
                [] => false,
                [arg] => {
                    let (k, v) = argument(arg)?;
                    if k != "ghost_reference" {
                        return Err(p.err("unknown grid option"));
                    }
                    match only_id(v)?.as_str() {
                        "true" => true,
                        "false" => false,
                        _ => return Err(p.err("ghost_reference expects boolean")),
                    }
                }
                _ => return Err(p.err("grid accepts only ghost_reference")),
            };
            Value::Expression(format!("grid_2d(ghost_reference: {ghost})"))
        }
        "nice_matrix_2x2" => {
            let (mut tag, mut pick) = ("all".to_string(), 0);
            for arg in call_args(ts)? {
                let (k, v) = argument(arg)?;
                let mut p = Input::new(v);
                match k {
                    "tag" => tag = p.string()?,
                    "pick" => {
                        pick = p
                            .next()?
                            .text
                            .parse()
                            .map_err(|_| p.err("expected non-negative matrix index"))?;
                    }
                    _ => return Err(p.err("unknown catalogue argument")),
                }
                p.finish()?;
            }
            Value::Matrix(
                nice_matrix(&tag, pick)
                    .map_err(error)?
                    .iter()
                    .map(|r| r.to_vec())
                    .collect(),
            )
        }
        "nice_matrix_3x3" => {
            let mut values = None;
            let mut limit = None;
            for a in call_args(ts)? {
                let (k, v) = argument(a)?;
                match k {
                    "eigenvalues" if values.is_none() => {
                        let ints = vector(s, v, scene)?
                            .into_iter()
                            .map(|x| {
                                integer(x).ok_or_else(|| p.err("expected integer eigenvalues"))
                            })
                            .collect::<Result<Vec<_>>>()?;
                        values = Some(
                            ints.try_into()
                                .map_err(|_| p.err("expected three eigenvalues"))?,
                        );
                    }
                    "det_p_max" if limit.is_none() => {
                        limit = Some(
                            integer(scalar(s, v, scene)?)
                                .ok_or_else(|| p.err("integer determinant limit required"))?,
                        )
                    }
                    _ => return Err(p.err("duplicate or unknown catalogue argument")),
                }
            }
            let a = noema_math::nice_matrix_3x3(
                values.ok_or_else(|| p.err("missing eigenvalues"))?,
                limit.unwrap_or(6),
            )
            .map_err(error)?;
            Value::Matrix(
                a.iter()
                    .map(|r| r.iter().map(|x| *x as f64).collect())
                    .collect(),
            )
        }
        "integer_matrix_3x3" => {
            let args = call_args(ts)?;
            arity(&args, 2, &p)?;
            let basis = matrix(s, args[0], scene)?;
            let vals = vector(s, args[1], scene)?;
            if basis.len() != 3 || basis[0].len() != 3 || vals.len() != 3 {
                return Err(p.err("expected 3x3 basis and three eigenvalues"));
            }
            let mut b = [[0; 3]; 3];
            let mut l = [0; 3];
            for i in 0..3 {
                l[i] = integer(vals[i]).ok_or_else(|| p.err("integer eigenvalues required"))?;
                for j in 0..3 {
                    b[i][j] =
                        integer(basis[i][j]).ok_or_else(|| p.err("integer basis required"))?;
                }
            }
            Value::Matrix(
                construct_integer_3x3(b, l)
                    .map_err(error)?
                    .iter()
                    .map(|r| r.iter().map(|x| *x as f64).collect())
                    .collect(),
            )
        }
        "eigenvalues" | "eigenvectors" => {
            let args = call_args(ts)?;
            arity(&args, 1, &p)?;
            let a = matrix(s, args[0], scene)?;
            if a.len() == 2 && a[0].len() == 2 {
                let pair = eigen2([[a[0][0], a[0][1]], [a[1][0], a[1][1]]]).map_err(error)?;
                if fun == "eigenvectors" {
                    if pair.defective {
                        return Err(error("matrix has no complete eigenbasis".into()));
                    }
                    return Ok(pair
                        .vectors
                        .iter()
                        .map(|r| Value::Vector(r.to_vec()))
                        .collect());
                }
                return Ok(pair.values.iter().copied().map(Value::Scalar).collect());
            }
            if fun == "eigenvalues" {
                return eigenvalues(&a)
                    .map_err(error)?
                    .iter()
                    .map(|v| {
                        if v.im == 0.0 {
                            Ok(Value::Scalar(v.re))
                        } else {
                            Err(error(
                                "complex eigenvalue in real scalar declaration".into(),
                            ))
                        }
                    })
                    .collect();
            }
            let v = real_eigenvectors(&a).map_err(error)?;
            return Ok((0..v.len())
                .map(|i| Value::Vector(v.iter().map(|r| r[i]).collect()))
                .collect());
        }
        "integral" | "factor" => {
            let args = call_args(ts)?;
            arity(&args, if fun == "factor" { 1 } else { 2 }, &p)?;
            let e = expr(s, args[0], scene)?;
            let variable = if fun == "factor" {
                "x".into()
            } else {
                only_id(args[1])?
            };
            Value::Expression(crate::symbolic::transform(fun, &e, &variable).map_err(error)?)
        }
        "line_intersection" => {
            let args = call_args(ts)?;
            arity(&args, 4, &p)?;
            let mut points = [[0.; 2]; 4];
            for (point, arg) in points.iter_mut().zip(args) {
                *point = vector(s, arg, scene)?
                    .try_into()
                    .map_err(|_| p.err("line coordinates must be two dimensional"))?;
            }
            Value::Vector(
                noema_math::line_intersection(points[0], points[1], points[2], points[3])
                    .map_err(error)?
                    .to_vec(),
            )
        }
        "derivative" | "slope" | "sample_curve" => {
            let args = call_args(ts)?;
            let expected = match fun {
                "slope" => 3,
                "sample_curve" => 5,
                _ => 2,
            };
            arity(&args, expected, &p)?;
            let expression = expr(s, args[0], scene)?;
            let variable = only_id(args[1])?;
            let mut vars = numbers(scene);
            match fun {
                "derivative" => Value::Expression(expression.derivative(&variable).to_string()),
                "slope" => {
                    vars.insert(variable.clone(), scalar(s, args[2], scene)?);
                    Value::Scalar(
                        expression
                            .derivative(&variable)
                            .eval(&vars)
                            .map_err(error)?,
                    )
                }
                _ => {
                    let a = scalar(s, args[2], scene)?;
                    let b = scalar(s, args[3], scene)?;
                    let n = integer(scalar(s, args[4], scene)?)
                        .filter(|v| (2..=65536).contains(v))
                        .ok_or_else(|| p.err("sample count must be an integer in [2, 65536]"))?;
                    let component = noema_math::CurveComponent::new(&expression, &variable, vars);
                    let mut paths =
                        noema_math::sample_curve(None, component, [a, b], n as usize, &[]).paths;
                    match paths.len() {
                        0 => {
                            return Err(p.err(
                                "sample_curve has no finite connected segment in this interval",
                            ))
                        }
                        1 => Value::Polyline(paths.pop().unwrap()),
                        _ => Value::CurveBundle(paths),
                    }
                }
            }
        }
        "triangle_mesh" => {
            let args = call_args(ts)?;
            arity(&args, 2, &p)?;
            let verts = matrix(s, args[0], scene)?;
            let inds = matrix(s, args[1], scene)?;
            let mut vertices = Vec::new();
            let mut faces = Vec::new();
            for r in verts {
                vertices.push(
                    r.try_into()
                        .map_err(|_| p.err("mesh requires 3D vertices"))?,
                );
            }
            for r in inds {
                let mut face = Vec::new();
                for v in r {
                    face.push(
                        integer(v)
                            .filter(|x| *x >= 0 && (*x as usize) < vertices.len())
                            .ok_or_else(|| p.err("mesh index out of bounds"))?
                            as usize,
                    );
                }
                faces.push(
                    face.try_into()
                        .map_err(|_| p.err("mesh requires triangle faces"))?,
                );
            }
            Value::Mesh { vertices, faces }
        }
        "surface_curve" => {
            let args = call_args(ts)?;
            arity(&args, 1, &p)?;
            let vertices = matrix(s, args[0], scene)?;
            if !(2..=8192).contains(&vertices.len()) {
                return Err(p.err("surface_curve requires 2 to 8192 vertices"));
            }
            Value::SurfaceCurve(
                vertices
                    .into_iter()
                    .map(|point| {
                        point
                            .try_into()
                            .map_err(|_| p.err("surface_curve requires 3D vertices"))
                    })
                    .collect::<Result<_>>()?,
            )
        }
        _ => match ty {
            "vec" | "point" => {
                if !matches!(p.peek(), "[" | "tangent_line") && ts.len() > 1 {
                    if let Ok(value) = relativity::arithmetic(s, ts, scene) {
                        return Ok(vec![value]);
                    }
                }
                let v = vector(s, ts, scene)?;
                if !(2..=4).contains(&v.len()) {
                    return Err(p.err("vector dimension must be 2, 3, or 4"));
                }
                Value::Vector(v)
            }
            "mat" => Value::Matrix(matrix(s, ts, scene)?),
            "scalar" => match scalar(s, ts, scene) {
                Ok(value) => Value::Scalar(value),
                Err(error) => match relativity::arithmetic(s, ts, scene) {
                    Ok(value @ Value::Symbolic { rank: [0, 0], .. })
                    | Ok(value @ Value::Scalar(_)) => value,
                    _ => return Err(error),
                },
            },
            "expr" => Value::Expression(expr(s, ts, scene)?.to_string()),
            "curve" | "polyline" => {
                let rows = matrix(s, ts, scene)?;
                if rows.len() < 2 {
                    return Err(p.err("polyline requires at least two points"));
                }
                Value::Polyline(
                    rows.into_iter()
                        .map(|r| r.try_into().map_err(|_| p.err("curve points must be 2D")))
                        .collect::<Result<_>>()?,
                )
            }
            _ => return Err(p.err("unknown world constructor")),
        },
    };
    Ok(vec![one])
}
const DECLS: &[&str] = &[
    "assert",
    "assume",
    "symbolic",
    "fn",
    "param",
    "readout",
    "axes",
    "array",
    "graph",
    "pointer",
    "number_line",
    "dist",
    "pointcloud",
    "samples",
    "on_degenerate",
    "procedural",
    "grid",
    "field",
    "tensor",
    "operator",
    "region",
    "mat",
    "vec",
    "point",
    "scalar",
    "expr",
    "curve",
    "polyline",
    "mesh",
];

fn starts_declaration(tokens: &[Token]) -> bool {
    let [kind, name, rest @ ..] = tokens else {
        return false;
    };
    let identifier = name
        .text
        .starts_with(|c: char| c == '_' || c.is_alphabetic());
    let following = rest.first().map(|token| token.text.as_str());
    match kind.text.as_str() {
        "assert" | "assume" => identifier && following == Some("("),
        "on_degenerate" => name.text == "(" && following == Some(":"),
        "symbolic" => matches!(name.text.as_str(), "tensor" | "scalar" | "vec"),
        "param" => identifier && following == Some(":"),
        "tensor" | "field" | "fn" if identifier && following == Some("(") => true,
        ty => DECLS.contains(&ty) && (identifier || name.text == "[") && following == Some("="),
    }
}

pub fn parse_world(s: &str, ts: &[Token], scene: &mut SemanticScene) -> Result<()> {
    let mut p = Input::new(ts);
    while !p.peek().is_empty() {
        if p.eat(";") {
            continue;
        }
        let t = p.next()?;
        let explicitly_symbolic = t.text == "symbolic";
        let ty = if explicitly_symbolic {
            p.next()?.text.as_str()
        } else {
            t.text.as_str()
        };
        if explicitly_symbolic && !matches!(ty, "tensor" | "scalar" | "vec") {
            return Err(t.err("E_WORLD", "symbolic needs tensor, scalar, or vec"));
        }
        if !DECLS.contains(&ty) {
            return Err(t.err("E_WORLD", format!("unknown world declaration '{ty}'")));
        }
        let start = p.pos;
        while p.pos < ts.len() && p.peek() != ";" {
            if starts_declaration(&ts[p.pos..]) {
                break;
            }
            p.pos += 1;
        }
        let mut decl = Input::new(&ts[start..p.pos]);
        if ty == "on_degenerate" {
            let id = only_id(decl.group("(")?)?;
            decl.expect(":")?;
            let policy = decl.id()?;
            decl.finish()?;
            if matches!(
                scene.world.get(&id).map(|e| &e.value),
                Some(Value::Tensor { .. })
            ) {
                let Some(Value::Tensor { components, .. }) = scene.world.get(&id).map(|e| &e.value)
                else {
                    unreachable!()
                };
                if policy != "compile_error" {
                    return Err(t.err("E_WORLD", "tensor degeneracy supports only compile_error"));
                }
                if let Some(a) = components {
                    if !noema_math::non_singular_matrix(a).map_err(|m| t.err("E_MATH", m))? {
                        return Err(t.err("E_DEGENERATE", format!("'{id}' is singular")));
                    }
                }
                continue;
            }
            let Some(Entity {
                value: Value::Matrix(a),
                ..
            }) = scene.world.get(&id)
            else {
                return Err(t.err("E_TYPE", "degeneracy policy requires matrix"));
            };
            let vals = eigenvalues(a).map_err(|m| t.err("E_MATH", m))?;
            let repeated = vals.iter().enumerate().any(|(i, v)| {
                vals[..i].iter().any(|other| {
                    (other.re - v.re).abs() <= f64::EPSILON * 32.0 * v.re.abs().max(1.0)
                        && (other.im - v.im).abs() <= f64::EPSILON * 32.0 * v.im.abs().max(1.0)
                })
            });
            match policy.as_str() {
                "compile_error" if repeated => {
                    return Err(t.err("E_DEGENERATE", format!("'{id}' has repeated eigenvalues")))
                }
                "highlight_jordan_block" if repeated => {
                    scene.world.get_mut(&id).unwrap().role = "warning".into()
                }
                "fallback_numeric" | "highlight_jordan_block" | "compile_error" => {}
                _ => return Err(t.err("E_WORLD", "unknown degeneracy policy")),
            }
            continue;
        }
        if ty == "assert" || ty == "assume" {
            assert_world(s, decl.ts, scene, ty == "assume")?;
            continue;
        }
        if ty == "param" {
            primitives::parameter(s, &mut decl, scene)?;
            continue;
        }
        let ids = if decl.peek() == "[" {
            split(decl.group("[")?)
                .map(only_id)
                .collect::<Result<Vec<_>>>()?
        } else {
            vec![decl.id()?]
        };
        if ids.iter().any(|id| !id.is_ascii()) {
            return Err(t.err("E_WORLD", "world entity identifiers must be ASCII"));
        }
        let coordinates_or_options =
            if decl.peek() == "(" && matches!(ty, "field" | "tensor" | "fn") {
                Some(decl.group("(")?)
            } else {
                None
            };
        let has_body = decl.eat("=");
        if !has_body && !explicitly_symbolic && (ty != "tensor" || coordinates_or_options.is_none())
        {
            return Err(decl.err("expected '=' in world declaration"));
        }
        if explicitly_symbolic && has_body && ty != "tensor" {
            return Err(decl.err("symbolic scalar and vector declarations carry no numeric body"));
        }
        let at = (decl.pos..decl.ts.len())
            .find(|i| {
                decl.ts[*i].text == "as"
                    || decl.ts[*i].text == "@"
                        && decl.ts.get(i + 1).is_some_and(|t| t.text == "role")
            })
            .unwrap_or(decl.ts.len());
        let body = &decl.ts[decl.pos..at];
        let values = match (ty, coordinates_or_options) {
            ("readout", None) => {
                let scalar = primitives::scalar_input(body, scene)?;
                let expr = Expr::parse(&scalar.expression).map_err(|m| decl.err(m))?;
                vec![Value::Readout(noema_ir::ScalarProgram {
                    expr,
                    constants: scalar.constants,
                })]
            }
            ("field" | "fn", Some(coordinates)) => {
                vec![relativity::field(s, coordinates, body, scene)?]
            }
            ("fn", None) if body.first().is_none_or(|t| t.text != "diff") => {
                return Err(decl.err("fn requires a coordinate list or diff(function)"));
            }
            ("scalar" | "vec", _) if explicitly_symbolic && ids.len() == 1 && body.is_empty() => {
                vec![Value::Symbolic {
                    expression: ids[0].clone(),
                    rank: if ty == "scalar" { [0, 0] } else { [0, 1] },
                }]
            }
            ("tensor", options) => {
                if !has_body && !body.is_empty() {
                    return Err(Input::new(body).err("expected '=' before tensor components"));
                }
                vec![relativity::tensor(s, options, body, scene)?]
            }
            _ => world_value(s, ty, body, scene)?,
        };
        decl.pos = at;
        let mut role = None;
        let mut notation = None;
        while !decl.peek().is_empty() {
            if decl.eat("as") && notation.is_none() {
                notation = Some(decl.string()?);
            } else if decl.eat("@") && role.is_none() {
                decl.expect("role")?;
                role = Some(only_id(decl.group("(")?)?);
            } else {
                return Err(decl.err("expected a single as label or @role"));
            }
        }
        let role = role.unwrap_or_else(|| "primary".into());
        if notation.is_some() && ids.len() != 1 {
            return Err(t.err("E_TYPE", "as labels apply to a single named entity"));
        }
        if values.len() != ids.len() {
            return Err(t.err(
                "E_DIMENSION",
                "destructuring arity disagrees with result dimension",
            ));
        }
        let requires_explicit_premises =
            explicitly_symbolic || declarations::uses_symbolic(body, scene);
        for (id, value) in ids.into_iter().zip(values) {
            if explicitly_symbolic
                && matches!(
                    &value,
                    Value::Tensor {
                        components: Some(_),
                        ..
                    }
                )
            {
                return Err(t.err(
                    "E_TYPE",
                    "an explicitly symbolic tensor cannot have numeric components",
                ));
            }
            if !matches!(
                (ty, &value),
                ("readout", Value::Readout(_))
                    | ("grid", Value::Expression(_))
                    | ("procedural", Value::Procedural { .. })
                    | (
                        "scalar",
                        Value::Scalar(_) | Value::Symbolic { rank: [0, 0], .. }
                    )
                    | ("field" | "fn", Value::Field { .. })
                    | ("tensor", Value::Tensor { .. })
                    | (
                        "dist",
                        Value::Distribution(_) | Value::DynamicDistribution(_)
                    )
                    | ("array" | "graph" | "pointer", Value::Discrete(_))
                    | (
                        "pointcloud" | "samples",
                        Value::Geometry(
                            noema_ir::GeometryRecipe::PointSet { .. }
                                | noema_ir::GeometryRecipe::Distribution {
                                    view: noema_ir::DistributionView::Samples { .. },
                                    ..
                                }
                        )
                    )
                    | ("operator", Value::Connection { .. })
                    | ("region", Value::Region { .. })
                    | ("mat", Value::Matrix(_))
                    | ("vec" | "point", Value::Vector(_))
                    | (
                        "vec",
                        Value::Symbolic {
                            rank: [0, 1] | [1, 0],
                            ..
                        }
                    )
                    | ("expr", Value::Expression(_))
                    | (
                        "curve" | "polyline",
                        Value::Polyline(_) | Value::SurfaceCurve(_)
                    )
                    | ("curve", Value::CurveBundle(_) | Value::ContourView { .. })
                    | (
                        "curve" | "axes" | "number_line" | "region" | "point",
                        Value::Geometry { .. }
                    )
                    | ("mesh", Value::Mesh { .. })
            ) {
                return Err(t.err(
                    "E_TYPE",
                    format!("constructor result does not match '{ty}'"),
                ));
            }
            if scene
                .world
                .insert(
                    id.clone(),
                    Entity {
                        value,
                        role: role.clone(),
                    },
                )
                .is_some()
            {
                return Err(t.err("E_DUPLICATE", format!("entity '{id}' already declared")));
            }
            declarations::symbolic_marker(scene, &id, requires_explicit_premises);
            if let Some(notation) = &notation {
                declarations::display(scene, &id, notation, &decl)?;
            }
        }
    }
    Ok(())
}
fn assert_world(s: &str, ts: &[Token], scene: &mut SemanticScene, premise: bool) -> Result<()> {
    let mut p = Input::new(ts);
    let pred = p.id()?;
    let args: Vec<_> = split(p.group("(")?).collect();
    let is_relativistic = matches!(
        pred.as_str(),
        "positive" | "non_singular" | "metric_compatible" | "divergence_free"
    );
    if premise && !is_relativistic {
        return Err(p.err(
            "assume accepts positive, non_singular, metric_compatible, or divergence_free premises",
        ));
    }
    let approx =
        |a: f64, b: f64| (a - b).abs() <= 64.0 * f64::EPSILON * a.abs().max(b.abs()).max(1.0);
    let ok = match pred.as_str() {
        "distinct_real_eigen" => {
            arity(&args, 1, &p)?;
            let a = matrix(s, args[0], scene)?;
            let v = eigenvalues(&a).map_err(|e| p.err(e))?;
            v.iter().all(|x| x.im == 0.0) && v.windows(2).all(|w| !approx(w[0].re, w[1].re))
        }
        "perpendicular" | "not_collinear" | "angle_between" => {
            arity(&args, 2, &p)?;
            let a = angle_degrees(&vector(s, args[0], scene)?, &vector(s, args[1], scene)?)
                .map_err(|e| p.err(e))?;
            if pred == "perpendicular" {
                approx(a, 90.0)
            } else if pred == "not_collinear" {
                !approx(a, 0.0) && !approx(a, 180.0)
            } else {
                p.expect("in")?;
                let range: Vec<_> = split(p.group("[")?).collect();
                arity(&range, 2, &p)?;
                let degree = |v: &[Token]| -> Result<f64> {
                    let mut unit = Input::new(v);
                    let sign = if unit.eat("-") {
                        -1.
                    } else {
                        unit.eat("+");
                        1.
                    };
                    let degrees = sign * unit.quantity(Unit::Degrees, false)?;
                    unit.finish()?;
                    Ok(degrees)
                };
                a >= degree(range[0])? && a <= degree(range[1])?
            }
        }
        "on_curve" => {
            arity(&args, 2, &p)?;
            let point = vector(s, args[0], scene)?;
            if point.len() != 2 {
                return Err(p.err("expected 2D point"));
            }
            let mut vars = numbers(scene);
            vars.insert("x".into(), point[0]);
            approx(
                point[1],
                expr(s, args[1], scene)?.eval(&vars).map_err(|m| p.err(m))?,
            )
        }
        "positive" | "non_singular" | "metric_compatible" | "divergence_free" => {
            relativity::assertion(s, &pred, &args, &p, scene, premise)?
        }
        "equal" => {
            arity(&args, 2, &p)?;
            approx(scalar(s, args[0], scene)?, scalar(s, args[1], scene)?)
        }
        _ => return Err(p.err(format!("unknown assertion '{pred}'"))),
    };
    p.finish()?;
    if ok {
        Ok(())
    } else {
        Err(ts[0].err(
            if premise {
                "E_MATH_ASSUMPTION"
            } else {
                "E_MATH_ASSERTION"
            },
            format!(
                "{} {} failed",
                if premise { "assume" } else { "assert" },
                source(s, ts)
            ),
        ))
    }
}
