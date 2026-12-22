//! Orthogonal plot declarations. Each primitive lowers to a closed, typed recipe.
//! Only scalar expressions and finite sizes enter the recipe graph.
use crate::token::*;
use noema_ir::{ArrowLength, Entity, GeometryRecipe, Result, ScalarInput, SemanticScene, Value};
use noema_math::{Expr, FieldKernel};
use std::collections::BTreeMap;

pub fn parameter(source_text: &str, decl: &mut Input, scene: &mut SemanticScene) -> Result<()> {
    let id = decl.id()?;
    if !id.is_ascii() || id == "pi" || scene.world.contains_key(&id) {
        return Err(decl.err("parameter requires an unused ASCII identifier other than pi"));
    }
    decl.expect(":")?;
    decl.expect("f64")?;
    decl.expect("=")?;
    let end = (decl.pos..decl.ts.len())
        .find(|&i| {
            decl.ts[i].text == "as"
                || decl.ts[i].text == "@" && decl.ts.get(i + 1).is_some_and(|t| t.text == "role")
        })
        .unwrap_or(decl.ts.len());
    let initial = super::scalar(source_text, &decl.ts[decl.pos..end], scene)?;
    decl.pos = end;
    let mut notation = None;
    let mut role = None;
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
    scene.world.insert(
        id.clone(),
        Entity {
            value: Value::Parameter(initial),
            role: role.unwrap_or_else(|| "operator".into()),
        },
    );
    if let Some(notation) = notation {
        super::declarations::display(scene, &id, &notation, decl)?;
    }
    Ok(())
}

pub fn scalar_input(tokens: &[Token], scene: &SemanticScene) -> Result<ScalarInput> {
    let p = Input::new(tokens);
    let source = super::declarations::expression_text(tokens, scene)?;
    let expression = Expr::parse(&source).map_err(|problem| p.err(problem))?;
    let mut values = super::numbers(scene);
    values.extend(scene.world.iter().filter_map(|(id, binding)| {
        let Value::Parameter(value) = binding.value else {
            return None;
        };
        Some((id.clone(), value))
    }));
    expression.eval(&values).map_err(|error| p.err(error))?;
    let mut constants = super::numbers(scene);
    constants.retain(|id, _| uses(&expression, id));
    Ok(ScalarInput {
        expression: expression.to_string(),
        constants,
    })
}

fn uses(e: &Expr, id: &str) -> bool {
    match e {
        Expr::Number(_) => false,
        Expr::Symbol(name) => name == id,
        Expr::Binary(_, a, b) => uses(a, id) || uses(b, id),
        Expr::Call(_, e) => uses(e, id),
    }
}

pub(super) fn options<'a>(args: &[&'a [Token]]) -> Result<BTreeMap<&'a str, &'a [Token]>> {
    let mut options = BTreeMap::new();
    for tokens in args {
        let (name, value) = argument(tokens)?;
        if options.insert(name, value).is_some() {
            return Err(Input::new(tokens).err(format!("duplicate option '{name}'")));
        }
    }
    Ok(options)
}

fn range(s: &str, tokens: &[Token], scene: &SemanticScene) -> Result<[f64; 2]> {
    let mut p = Input::new(tokens);
    let entries = super::vector(s, tokens, scene)?;
    let [a, b] = entries[..] else {
        return Err(p.err("expected a two-element interval"));
    };
    p.pos = p.ts.len();
    if a >= b {
        return Err(p.err("interval must be increasing"));
    }
    Ok([a, b])
}

fn function(tokens: &[Token], scene: &SemanticScene, dimension: usize) -> Result<String> {
    let id = only_id(tokens)?;
    if !matches!(scene.world.get(&id).map(|binding| &binding.value),
        Some(Value::Field {variables,..}) if variables.len()==dimension)
    {
        return Err(
            Input::new(tokens).err(format!("expected a {dimension}-coordinate fn or field"))
        );
    }
    Ok(id)
}

fn plot_breaks(
    option: Option<&[Token]>,
    domain: [f64; 2],
    scene: &SemanticScene,
) -> Result<Vec<f64>> {
    let Some(tokens) = option else {
        return Ok(vec![]);
    };
    let mut p = Input::new(tokens);
    let list = p.group("[")?;
    p.finish()?;
    let mut cuts = Vec::new();
    if list.is_empty() {
        return Ok(cuts);
    }
    let constants = super::numbers(scene);
    let mut previous = domain[0];
    for entry in list.split(|token| token.text == ",") {
        let source = super::declarations::expression_text(entry, scene)?;
        let cut = Expr::parse(&source)
            .and_then(|expr| expr.eval(&constants))
            .map_err(|reason| {
                p.err(format!(
                    "breaks require finite constant coordinates ({reason})"
                ))
            })?;
        if !(previous < cut && cut < domain[1]) {
            return Err(p.err("breaks must be strictly increasing and inside the plot interval"));
        }
        cuts.push(cut);
        previous = cut;
    }
    Ok(cuts)
}

pub fn value(s: &str, ty: &str, tokens: &[Token], scene: &SemanticScene) -> Result<Option<Value>> {
    let p = Input::new(tokens);
    let constructor = p.peek();
    if !matches!(
        constructor,
        "axes_2d"
            | "number_line"
            | "plot"
            | "secant_line"
            | "tangent"
            | "area_under"
            | "riemann_sum"
            | "vector_field"
            | "parametric"
            | "diff"
            | "sum"
            | "div"
            | "curl"
            | "integrate"
            | "integral"
            | "limit"
    ) {
        return Ok(None);
    }
    let args = super::call_args(tokens)?;
    if matches!(
        constructor,
        "diff" | "sum" | "div" | "curl" | "integrate" | "integral" | "limit"
    ) {
        return math(s, constructor, &args, scene).map(Some);
    }
    if matches!(constructor, "parametric" | "vector_field") {
        let [first, second, settings @ ..] = args.as_slice() else {
            return Err(p.err("expected two component fields"));
        };
        let dimension = if constructor == "parametric" { 1 } else { 2 };
        let components = [
            function(first, scene, dimension)?,
            function(second, scene, dimension)?,
        ];
        let mut named = options(settings)?;
        let recipe = if constructor == "parametric" {
            let r = named
                .remove("t")
                .ok_or_else(|| p.err("parametric requires t: [min,max]"))?;
            let domain = range(s, r, scene)?;
            GeometryRecipe::Parametric {
                components,
                range: domain,
                breaks: plot_breaks(named.remove("breaks"), domain, scene)?,
            }
        } else {
            let x = named
                .remove("x")
                .map(|xs| range(s, xs, scene))
                .transpose()?
                .unwrap_or([-2., 2.]);
            let y = named
                .remove("y")
                .map(|ys| range(s, ys, scene))
                .transpose()?
                .unwrap_or([-2., 2.]);
            let n = named
                .remove("samples")
                .map(|ts| super::scalar(s, ts, scene))
                .transpose()?
                .unwrap_or(9.);
            if n.fract() != 0. || !(2.0..=21.).contains(&n) {
                return Err(p.err("vector_field samples must be an integer in 2..21"));
            }
            let mode = named.remove("length").map(only_id).transpose()?;
            let length = match mode.as_deref().unwrap_or("compressed") {
                "compressed" => ArrowLength::Compressed,
                "direction" => ArrowLength::Direction,
                "proportional" => {
                    let scale = named
                        .remove("scale")
                        .map(|ts| super::scalar(s, ts, scene))
                        .transpose()?
                        .unwrap_or(1.);
                    if !scale.is_finite() || scale <= 0. {
                        return Err(p.err("proportional arrow scale must be finite and positive"));
                    }
                    ArrowLength::Proportional { scale }
                }
                _ => {
                    return Err(
                        p.err("vector_field length must be compressed, direction, or proportional")
                    )
                }
            };
            GeometryRecipe::VectorField {
                length,
                components,
                x,
                y,
                samples: n as usize,
            }
        };
        if !named.is_empty() {
            return Err(p.err("unknown component plot option"));
        }
        return Ok(Some(Value::Geometry(recipe)));
    }
    let geometry = if matches!(constructor, "axes_2d" | "number_line") {
        let (positional, rest) = match args.as_slice() {
            [first, rest @ ..]
                if constructor == "number_line" && first.first().is_some_and(|t| t.text == "[") =>
            {
                (Some(*first), rest)
            }
            _ => (None, args.as_slice()),
        };
        let mut values = options(rest)?;
        let x = positional
            .or_else(|| values.remove("x"))
            .or_else(|| values.remove("range"))
            .ok_or_else(|| p.err("axis requires x: [min,max]"))?;
        let x = range(s, x, scene)?;
        let y = if constructor == "axes_2d" {
            let y = values
                .remove("y")
                .ok_or_else(|| p.err("axes_2d requires y: [min,max]"))?;
            Some(range(s, y, scene)?)
        } else {
            None
        };
        let step = values
            .remove("step")
            .map(|ts| super::scalar(s, ts, scene))
            .transpose()?;
        let labels = match values.remove("labels") {
            None => false,
            Some([t]) if t.text == "true" || t.text == "false" => t.text == "true",
            Some(tokens) => return Err(Input::new(tokens).err("axis labels expects true or false")),
        };
        if !values.is_empty() {
            return Err(p.err("unknown axis option"));
        }
        let width = y.map_or(x[1] - x[0], |v| (x[1] - x[0]).max(v[1] - v[0]));
        let step = step.unwrap_or(width / 8.);
        if !step.is_finite() || step <= 0. || width / step > 128. {
            return Err(p.err("axis step must yield 1 to 128 ticks"));
        }
        GeometryRecipe::Axes { x, y, step, labels }
    } else {
        if !matches!(ty, "curve" | "region") {
            return Err(p.err("plot recipes require curve or region"));
        }
        let (target, rest) = args
            .split_first()
            .ok_or_else(|| p.err("expected function as first argument"))?;
        let id = function(target, scene, 1)?;
        let mut named = options(rest)?;
        let mut get = |name: &str| {
            named
                .remove(name)
                .ok_or_else(|| p.err(format!("missing option '{name}'")))
        };
        let result = match constructor {
            "plot" => {
                let scale = named.remove("x").or_else(|| named.remove("range"));
                let domain = scale
                    .map(|ts| range(s, ts, scene))
                    .transpose()?
                    .unwrap_or([-3., 3.]);
                GeometryRecipe::Plot {
                    function: id,
                    range: domain,
                    breaks: plot_breaks(named.remove("breaks"), domain, scene)?,
                }
            }
            "secant_line" => GeometryRecipe::Secant {
                function: id,
                at: scalar_input(get("x0")?, scene)?,
                step: scalar_input(get("dx")?, scene)?,
            },
            "tangent" => GeometryRecipe::Tangent {
                function: id,
                at: scalar_input(get("at")?, scene)?,
            },
            "area_under" | "riemann_sum" => {
                let a = super::scalar(s, get("from")?, scene)?;
                let b = super::scalar(s, get("to")?, scene)?;
                if a >= b {
                    return Err(p.err("integration interval must be increasing"));
                }
                if constructor == "area_under" {
                    GeometryRecipe::Area {
                        function: id,
                        range: [a, b],
                        breaks: plot_breaks(named.remove("breaks"), [a, b], scene)?,
                    }
                } else {
                    GeometryRecipe::Riemann {
                        function: id,
                        range: [a, b],
                        count: scalar_input(get("n")?, scene)?,
                    }
                }
            }
            _ => unreachable!(),
        };
        if !named.is_empty() {
            return Err(p.err("unknown function geometry option"));
        }
        result
    };
    Ok(Some(Value::Geometry(geometry)))
}

fn math(s: &str, name: &str, args: &[&[Token]], scene: &SemanticScene) -> Result<Value> {
    let p = Input::new(args.first().copied().unwrap_or(&[]));
    let (target, rest) = args
        .split_first()
        .ok_or_else(|| p.err("missing function"))?;
    let mut opts = options(rest)?;
    let make_kernel = |name: &str| -> Result<FieldKernel> {
        let Some(Value::Field {
            variables,
            expression,
            parameters,
        }) = scene.world.get(name).map(|e| &e.value)
        else {
            return Err(p.err("expected a scalar function"));
        };
        FieldKernel::new(variables, expression, parameters).map_err(|e| p.err(e))
    };
    let result = match name {
        "diff" => {
            let f = function(target, scene, 1)?;
            let Value::Field {
                variables,
                expression,
                parameters,
            } = &scene.world[&f].value
            else {
                unreachable!()
            };
            let expression = Expr::parse(expression)
                .map_err(|e| p.err(e))?
                .derivative(&variables[0])
                .to_string();
            Value::Field {
                variables: variables.clone(),
                expression,
                parameters: parameters.clone(),
            }
        }
        "div" | "curl" => {
            let id = only_id(target)?;
            let Some(Value::Geometry(GeometryRecipe::VectorField { components, .. })) =
                scene.world.get(&id).map(|e| &e.value)
            else {
                return Err(p.err("div/curl requires a declared vector_field"));
            };
            let point = super::vector(
                s,
                opts.remove("at")
                    .ok_or_else(|| p.err("div/curl requires at: [x,y]"))?,
                scene,
            )?;
            let a = make_kernel(&components[0])?
                .gradient(&point)
                .map_err(|e| p.err(e))?;
            let b = make_kernel(&components[1])?
                .gradient(&point)
                .map_err(|e| p.err(e))?;
            Value::Scalar(if name == "div" {
                a[0] + b[1]
            } else {
                b[0] - a[1]
            })
        }
        "limit" => {
            let id = function(target, scene, 1)?;
            let f = make_kernel(&id)?;
            let at = super::scalar(
                s,
                opts.remove("at").ok_or_else(|| p.err("limit needs at:"))?,
                scene,
            )?;
            let side = opts.remove("side").map(only_id).transpose()?;
            let signs: &[f64] = match side.as_deref() {
                Some("left") => &[-1.],
                Some("right") => &[1.],
                None | Some("both") => &[-1., 1.],
                _ => return Err(p.err("limit side must be left, right or both")),
            };
            let mut estimates = Vec::with_capacity(signs.len());
            for sign in signs {
                let mut step = at.abs().max(1.) * 0.125;
                let mut previous = None;
                let mut stable = 0;
                let mut estimate = None;
                for _ in 0..40 {
                    let probe = at + sign * step;
                    if probe == at || !probe.is_finite() {
                        break;
                    }
                    let value = f.evaluate(&[probe]).map_err(|e| p.err(e))?;
                    if previous.is_some_and(|prev| near_limit(prev, value)) {
                        stable += 1;
                        if stable == 3 {
                            estimate = Some(value);
                            break;
                        }
                    } else {
                        stable = 0;
                    }
                    previous = Some(value);
                    step *= 0.5;
                }
                estimates.push(estimate.ok_or_else(|| p.err("numeric limit did not converge"))?);
            }
            let value = estimates[0];
            if estimates.iter().any(|&other| !near_limit(value, other)) {
                return Err(p.err("the left and right numeric limits disagree"));
            }
            Value::Scalar(if estimates.len() == 2 {
                value * 0.5 + estimates[1] * 0.5
            } else {
                value
            })
        }
        "sum" | "integrate" | "integral" => {
            let id = function(target, scene, 1)?;
            let f = make_kernel(&id)?;
            let a = super::scalar(
                s,
                opts.remove("from").ok_or_else(|| p.err("expected from:"))?,
                scene,
            )?;
            let b = super::scalar(
                s,
                opts.remove("to").ok_or_else(|| p.err("expected to:"))?,
                scene,
            )?;
            let evaluate = |x| f.evaluate(&[x]).map_err(|e| p.err(e));
            let v = if name == "sum" {
                if a.fract() != 0.
                    || b.fract() != 0.
                    || b < a
                    || b - a > 4095.
                    || a.abs().max(b.abs()) > 9e15
                {
                    return Err(
                        p.err("sum expects an increasing integer range of at most 4096 terms")
                    );
                }
                let mut value = 0.;
                let mut correction = 0.;
                for k in 0..=(b - a) as usize {
                    let increment = evaluate(a + k as f64)? - correction;
                    let next = value + increment;
                    correction = (next - value) - increment;
                    value = next;
                }
                value
            } else {
                if !(b > a) {
                    return Err(p.err("integrate requires increasing finite bounds"));
                }
                let mut previous: Option<f64> = None;
                let mut result = None;
                for count in [32, 64, 128, 256, 512, 1024, 2048, 4096] {
                    let step = (b - a) / count as f64;
                    let mut sum = evaluate(a)? + evaluate(b)?;
                    for i in 1..count {
                        sum += if i % 2 == 0 { 2. } else { 4. } * evaluate(a + i as f64 * step)?;
                    }
                    let estimate = step / 3. * sum;
                    if previous
                        .is_some_and(|v| (v - estimate).abs() <= 1e-10 * estimate.abs().max(1.))
                    {
                        result = Some(estimate);
                        break;
                    }
                    previous = Some(estimate);
                }
                result.ok_or_else(|| {
                    p.err("finite integral did not converge within 4096 subdivisions")
                })?
            };
            Value::Scalar(v)
        }
        _ => unreachable!(),
    };
    if !opts.is_empty() {
        return Err(p.err("unrecognized calculus option"));
    }
    if matches!(result,Value::Scalar(v) if !v.is_finite()) {
        return Err(p.err("non-finite calculus result"));
    }
    Ok(result)
}

fn near_limit(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-8 * a.abs().max(b.abs()).max(1.)
}
