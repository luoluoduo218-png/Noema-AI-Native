use super::{arity, call_args, matrix, numeric_bindings, scalar, vector};
use crate::token::*;
use noema_ir::{Entity, Result, SemanticScene, Value};
use noema_math::{inverse_metric, metric_trace, symmetric_components, FieldKernel};
use std::collections::BTreeMap;

pub fn field(
    _source_text: &str,
    coordinates: &[Token],
    body: &[Token],
    scene: &SemanticScene,
) -> Result<Value> {
    let variables = split(coordinates)
        .map(only_id)
        .collect::<Result<Vec<_>>>()?;
    if variables.iter().any(|name| !name.is_ascii()) {
        return Err(Input::new(coordinates).err("field coordinate identifiers must be ASCII"));
    }
    let expanded = super::declarations::expression_with_locals(body, scene, &variables)?;
    let kernel = FieldKernel::new(&variables, &expanded, &numeric_bindings(scene))
        .map_err(|message| Input::new(body).err(message))?;
    Ok(Value::Field {
        variables,
        expression: kernel.expression(),
        parameters: kernel.parameters().clone(),
    })
}

pub fn contour_view(tokens: &[Token], scene: &SemanticScene) -> Result<Value> {
    let p = Input::new(tokens);
    let args = call_args(tokens)?;
    let (first, options) = args
        .split_first()
        .ok_or_else(|| p.err("contours requires a scalar field"))?;
    let field = only_id(first)?;
    if !matches!(field_value(scene, &field, &p)?, Value::Field { variables, .. } if variables.len() == 2)
    {
        return Err(p.err("contours requires a two-coordinate scalar field"));
    }
    let mut named = BTreeMap::new();
    for arg in options {
        let (name, value) = argument(arg)?;
        if named.insert(name.to_owned(), value).is_some() {
            return Err(p.err(format!("duplicate contour option '{name}'")));
        }
    }
    let levels = match named.remove("levels") {
        None => None,
        Some([t]) if t.text == "relative" => None,
        Some(tokens) => {
            let mut list = Input::new(tokens);
            let entries = list.group("[")?;
            list.finish()?;
            let constants = super::numbers(scene);
            let mut levels = Vec::new();
            for entry in entries.split(|t| t.text == ",") {
                let expr = super::declarations::expression_text(entry, scene)?;
                let value = noema_math::Expr::parse(&expr)
                    .and_then(|e| e.eval(&constants))
                    .map_err(|e| {
                        p.err(format!(
                            "fixed contour levels require finite constants ({e})"
                        ))
                    })?;
                levels.push(value);
            }
            if !noema_ir::valid_contour_levels(&levels) {
                return Err(p.err("contours requires 1 to 8 strictly increasing finite levels"));
            }
            Some(levels)
        }
    };
    let legend = match named.remove("legend") {
        None => false,
        Some([t]) if t.text == "false" => false,
        Some([t]) if t.text == "true" => true,
        _ => return Err(p.err("contour legend expects true or false")),
    };
    no_unknown(&named, &p)?;
    Ok(Value::ContourView {
        field,
        levels,
        legend,
    })
}

fn field_value<'a>(scene: &'a SemanticScene, id: &str, p: &Input) -> Result<&'a Value> {
    match scene.world.get(id).map(|e| &e.value) {
        Some(value @ Value::Field { .. }) => Ok(value),
        _ => Err(p.err(format!("'{id}' is not a scalar field"))),
    }
}

fn kernel(value: &Value, p: &Input) -> Result<FieldKernel> {
    let Value::Field {
        variables,
        expression,
        parameters,
    } = value
    else {
        return Err(p.err("expected a scalar field"));
    };
    FieldKernel::new(variables, expression, parameters).map_err(|message| p.err(message))
}

fn named<'a>(tokens: &'a [Token]) -> Result<BTreeMap<String, &'a [Token]>> {
    let mut args = BTreeMap::new();
    for arg in split(tokens) {
        let (name, value) = argument(arg)?;
        if args.insert(name.to_owned(), value).is_some() {
            return Err(Input::new(arg).err(format!("duplicate argument '{name}'")));
        }
    }
    Ok(args)
}

fn take<'a>(args: &mut BTreeMap<String, &'a [Token]>, key: &str, p: &Input) -> Result<&'a [Token]> {
    args.remove(key)
        .ok_or_else(|| p.err(format!("missing '{key}' argument")))
}

fn no_unknown(args: &BTreeMap<String, &[Token]>, p: &Input) -> Result<()> {
    if let Some(key) = args.keys().next() {
        return Err(p.err(format!("unknown argument '{key}'")));
    }
    Ok(())
}

fn positive_count(value: f64, max: usize, p: &Input) -> Result<usize> {
    if value.is_finite() && value.fract() == 0.0 && value >= 1.0 && value <= max as f64 {
        Ok(value as usize)
    } else {
        Err(p.err(format!("expected an integer in 1..={max}")))
    }
}

fn tensor_ref<'a>(scene: &'a SemanticScene, id: &str, p: &Input) -> Result<&'a Value> {
    match scene.world.get(id).map(|e| &e.value) {
        Some(value @ Value::Tensor { .. }) => Ok(value),
        _ => Err(p.err(format!("'{id}' is not a tensor"))),
    }
}

fn metric<'a>(scene: &'a SemanticScene, id: &str, p: &Input) -> Result<Option<&'a [Vec<f64>]>> {
    match tensor_ref(scene, id, p)? {
        Value::Tensor {
            rank: [0, 2],
            symmetric: true,
            components,
            ..
        } => Ok(components.as_deref()),
        _ => Err(p.err(format!(
            "'{id}' must be a symmetric covariant rank-two metric"
        ))),
    }
}

fn tensor_options<'a>(
    source_text: &str,
    options: &'a [Token],
    data: &'a [Token],
    scene: &SemanticScene,
) -> Result<Value> {
    let p = Input::new(if options.is_empty() { data } else { options });
    let mut args = named(options)?;
    let rank = match args.remove("rank") {
        Some(spec) => {
            let numbers = vector(source_text, spec, scene)?;
            match numbers.as_slice() {
                [upper, lower]
                    if (0.0..=8.0).contains(upper)
                        && (0.0..=8.0).contains(lower)
                        && upper.fract() == 0.0
                        && lower.fract() == 0.0
                        && (1.0..=8.0).contains(&(upper + lower)) =>
                {
                    [*upper as usize, *lower as usize]
                }
                _ => {
                    return Err(p.err("rank needs [upper_indices, lower_indices] with total 1..=8"))
                }
            }
        }
        None if !data.is_empty() || args.contains_key("components") => [0, 2],
        None => return Err(p.err("abstract tensors require a rank")),
    };
    let declared_symmetry = args
        .remove("symmetric")
        .map(|tokens| match only_id(tokens)?.as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(p.err("symmetric requires true or false")),
        })
        .transpose()?;
    let components = match (args.remove("components"), data.is_empty()) {
        (Some(_), false) => return Err(p.err("provide components in the declaration or the body")),
        (Some(tokens), true) => Some(matrix(source_text, tokens, scene)?),
        (None, false) => Some(matrix(source_text, data, scene)?),
        (None, true) => None,
    };
    no_unknown(&args, &p)?;

    let has_permutable_indices = rank[0] >= 2 || rank[1] >= 2;
    if declared_symmetry == Some(true) && !has_permutable_indices {
        return Err(p.err("symmetric needs two indices of the same variance"));
    }
    let symmetric = match &components {
        Some(values) => {
            if rank.iter().sum::<usize>() != 2 {
                return Err(p.err("component matrices are supported only for rank-two tensors"));
            }
            let symmetric = has_permutable_indices
                && symmetric_components(values).map_err(|message| p.err(message))?;
            if !has_permutable_indices {
                // Mixed tensors still need a square finite component array.
                symmetric_components(values).map_err(|message| p.err(message))?;
            }
            if declared_symmetry == Some(true) && !symmetric {
                return Err(p.err("declared symmetric tensor has asymmetric components"));
            }
            symmetric
        }
        None => declared_symmetry.unwrap_or(false),
    };
    Ok(Value::Tensor {
        rank,
        symmetric,
        components,
        expression: None,
    })
}

pub fn tensor(
    source_text: &str,
    options: Option<&[Token]>,
    body: &[Token],
    scene: &SemanticScene,
) -> Result<Value> {
    if options.is_some() || body.first().is_some_and(|t| t.text == "[") {
        return tensor_options(source_text, options.unwrap_or(&[]), body, scene);
    }
    let p = Input::new(body);
    let value = if p.peek() == "ricci" {
        let args = call_args(body)?;
        arity(&args, 1, &p)?;
        let id = only_id(args[0])?;
        let components = if let Some(values) = metric(scene, &id, &p)? {
            inverse_metric(values).map_err(|message| p.err(message))?;
            Some(vec![vec![0.0; values.len()]; values.len()])
        } else {
            None
        };
        Value::Tensor {
            rank: [0, 2],
            symmetric: true,
            components,
            expression: Some(format!("ricci({id})")),
        }
    } else {
        let expression = parse_expr(source_text, body, scene)?;
        compute(&expression, scene, &p)?
    };
    let Value::Tensor {
        rank,
        symmetric,
        components,
        expression,
    } = value
    else {
        return Err(p.err("tensor arithmetic produced a scalar"));
    };
    Ok(Value::Tensor {
        rank,
        symmetric,
        components,
        expression: expression.or_else(|| Some(source(source_text, body).to_owned())),
    })
}

pub fn region(source_text: &str, tokens: &[Token], scene: &SemanticScene) -> Result<Value> {
    let p = Input::new(tokens);
    if p.peek() != "infinitesimal_cell" {
        return Err(p.err(
            "region expects infinitesimal_cell(center: [x, y], field: scalar_field[, extent: h])",
        ));
    }
    let _ = call_args(tokens)?;
    let mut args = named(tokens[1].children("(")?)?;
    let center: [f64; 2] = vector(source_text, take(&mut args, "center", &p)?, scene)?
        .try_into()
        .map_err(|_| p.err("cell center must be two-dimensional"))?;
    let field = only_id(take(&mut args, "field", &p)?)?;
    let extent = args
        .remove("extent")
        .map_or(Ok(0.35), |ts| scalar(source_text, ts, scene))?;
    if extent <= 0.0 {
        return Err(p.err("cell extent must be positive"));
    }
    no_unknown(&args, &p)?;
    kernel(field_value(scene, &field, &p)?, &p)?
        .evaluate(&center)
        .map_err(|message| p.err(message))?;
    Ok(Value::Region {
        center,
        extent,
        field,
    })
}

pub fn connection(tokens: &[Token], scene: &SemanticScene) -> Result<Value> {
    let p = Input::new(tokens);
    if p.peek() != "levi_civita_connection" {
        return Err(p.err("operator expects levi_civita_connection(metric)"));
    }
    let args = call_args(tokens)?;
    arity(&args, 1, &p)?;
    let id = only_id(args[0])?;
    if let Some(components) = metric(scene, &id, &p)? {
        inverse_metric(components).map_err(|message| p.err(message))?;
    }
    Ok(Value::Connection { metric: id })
}

pub fn bundle(source_text: &str, tokens: &[Token], scene: &SemanticScene) -> Result<Value> {
    let p = Input::new(tokens);
    let _ = call_args(tokens)?;
    let mut args = named(tokens[1].children("(")?)?;
    let count = positive_count(
        scalar(source_text, take(&mut args, "count", &p)?, scene)?,
        24,
        &p,
    )?;
    let potential = only_id(take(&mut args, "potential", &p)?)?;
    let strength = args
        .remove("strength")
        .map_or(Ok(1.0), |ts| scalar(source_text, ts, scene))?;
    no_unknown(&args, &p)?;
    let field = kernel(field_value(scene, &potential, &p)?, &p)?;
    Ok(Value::CurveBundle(
        field
            .parallel_trajectories(count, strength)
            .map_err(|message| p.err(message))?,
    ))
}

pub fn calculus(source_text: &str, tokens: &[Token], scene: &SemanticScene) -> Result<Value> {
    let p = Input::new(tokens);
    let name = p.peek();
    let args = call_args(tokens)?;
    if !(1..=2).contains(&args.len()) {
        return Err(p.err("expected a field and optional evaluation point"));
    }
    let id = only_id(args[0])?;
    let Some(entity) = scene.world.get(&id) else {
        return Err(p.err(format!("unknown field or scalar '{id}'")));
    };
    match &entity.value {
        Value::Field {
            variables,
            parameters,
            ..
        } => {
            let field = kernel(&entity.value, &p)?;
            let point = if let Some(tokens) = args.get(1) {
                Some(vector(source_text, tokens, scene)?)
            } else {
                None
            };
            match (name, point) {
                ("at" | "evaluate", Some(point)) => field
                    .evaluate(&point)
                    .map(Value::Scalar)
                    .map_err(|m| p.err(m)),
                ("grad" | "gradient", Some(point)) => field
                    .gradient(&point)
                    .map(Value::Vector)
                    .map_err(|m| p.err(m)),
                ("laplacian", Some(point)) => field
                    .laplacian(&point)
                    .map(Value::Scalar)
                    .map_err(|m| p.err(m)),
                ("laplacian", None) => Ok(Value::Field {
                    variables: variables.clone(),
                    parameters: parameters.clone(),
                    expression: field.laplacian_expression(),
                }),
                _ => Err(p.err("this field operator requires an evaluation point [x, y, ...]")),
            }
        }
        Value::Symbolic { rank: [0, 0], .. } if name == "grad" && args.len() == 1 => {
            Ok(Value::Symbolic {
                expression: format!("grad({id})"),
                rank: [0, 1],
            })
        }
        _ => Err(p.err("differentiation expects a numeric field or an abstract scalar gradient")),
    }
}

pub fn contraction(source_text: &str, tokens: &[Token], scene: &SemanticScene) -> Result<Value> {
    let p = Input::new(tokens);
    let args = call_args(tokens)?;
    arity(&args, 2, &p)?;
    let id = only_id(args[0])?;
    match p.peek() {
        "component" => {
            let Value::Tensor {
                rank, components, ..
            } = tensor_ref(scene, &id, &p)?
            else {
                unreachable!()
            };
            let indices = vector(source_text, args[1], scene)?;
            if indices.len() != rank.iter().sum::<usize>()
                || indices
                    .iter()
                    .any(|i| *i < 0.0 || i.fract() != 0.0 || *i > u32::MAX as f64)
            {
                return Err(p.err(
                    "component indices must be nonnegative integers matching the tensor rank",
                ));
            }
            let indices: Vec<_> = indices.into_iter().map(|i| i as usize).collect();
            if let Some(values) = components {
                let value = values
                    .get(indices[0])
                    .and_then(|row| row.get(indices[1]))
                    .ok_or_else(|| p.err("component index out of bounds"))?;
                return Ok(Value::Scalar(*value));
            }
            Ok(Value::Symbolic {
                expression: format!("component({id},{indices:?})"),
                rank: [0, 0],
            })
        }
        "trace" => {
            let target = only_id(args[1])?;
            let g = metric(scene, &id, &p)?;
            let Value::Tensor {
                rank: [0, 2],
                components,
                ..
            } = tensor_ref(scene, &target, &p)?
            else {
                return Err(p.err("metric trace requires a covariant rank-two tensor"));
            };
            if let Some(g) = g {
                if let Some(t) = components {
                    return metric_trace(g, t)
                        .map(Value::Scalar)
                        .map_err(|message| p.err(message));
                }
                inverse_metric(g).map_err(|message| p.err(message))?;
            }
            Ok(Value::Symbolic {
                expression: format!("trace({id},{target})"),
                rank: [0, 0],
            })
        }
        _ => Err(p.err("unknown contraction")),
    }
}

#[derive(Clone, Debug)]
enum Expression {
    Number(f64),
    Entity(String),
    Function(String, Value),
    Operation(char, Box<Expression>, Box<Expression>),
}
impl Expression {
    fn number(&self) -> Option<f64> {
        match self {
            Self::Number(x) => Some(*x),
            Self::Operation('/', a, b) => Some(a.number()? / b.number()?),
            _ => None,
        }
    }
    fn spelling(&self) -> String {
        match self {
            Self::Number(value) => value.to_string(),
            Self::Entity(id) => id.clone(),
            Self::Function(spelling, _) => spelling.clone(),
            Self::Operation(op, a, b) => format!("({} {op} {})", a.spelling(), b.spelling()),
        }
    }
}

fn parse_expr(source_text: &str, tokens: &[Token], scene: &SemanticScene) -> Result<Expression> {
    let p = Input::new(tokens);
    if tokens.len() == 1 && p.peek() == "(" {
        return parse_expr(source_text, tokens[0].children("(")?, scene);
    }
    for operators in ["+-", "*/"] {
        if let Some((index, token)) = tokens.iter().enumerate().rev().find(|&(i, t)| {
            i > 0
                && t.text.len() == 1
                && operators.contains(t.text.as_str())
                && !["+", "-", "*", "/"].contains(&tokens[i - 1].text.as_str())
        }) {
            let op = token.text.chars().next().unwrap();
            return Ok(Expression::Operation(
                op,
                Box::new(parse_expr(source_text, &tokens[..index], scene)?),
                Box::new(parse_expr(source_text, &tokens[index + 1..], scene)?),
            ));
        }
    }
    if p.peek() == "-" && tokens.len() > 1 {
        return Ok(Expression::Operation(
            '*',
            Box::new(Expression::Number(-1.0)),
            Box::new(parse_expr(source_text, &tokens[1..], scene)?),
        ));
    }
    if ["grad", "gradient", "laplacian", "at", "evaluate"].contains(&p.peek()) && tokens.len() == 2
    {
        return calculus(source_text, tokens, scene)
            .map(|value| Expression::Function(source(source_text, tokens).to_owned(), value));
    }
    if ["component", "trace"].contains(&p.peek()) && tokens.len() == 2 {
        return contraction(source_text, tokens, scene)
            .map(|value| Expression::Function(source(source_text, tokens).to_owned(), value));
    }
    if let Ok(id) = only_id(tokens) {
        if scene.world.contains_key(&id) {
            return Ok(Expression::Entity(id));
        }
    }
    noema_math::Expr::parse(&super::declarations::expression_text(tokens, scene)?)
        .and_then(|expr| expr.eval(&numeric_bindings(scene)))
        .map(Expression::Number)
        .map_err(|message| p.err(message))
}

fn multiply_values(
    op: char,
    lhs: &Value,
    rhs: &Value,
    spelling: String,
    p: &Input,
) -> Result<Value> {
    let scale = match (op, lhs, rhs) {
        ('*', Value::Scalar(scale), value) | ('*', value, Value::Scalar(scale)) => {
            Some((*scale, value))
        }
        ('/', value, Value::Scalar(scale)) if *scale != 0.0 => Some((1.0 / scale, value)),
        _ => None,
    };
    if let Some((scale, value)) = scale {
        match value {
            Value::Vector(v) => {
                let values: Vec<_> = v.iter().map(|x| x * scale).collect();
                if values.iter().any(|x| !x.is_finite()) {
                    return Err(p.err("non-finite vector arithmetic"));
                }
                return Ok(Value::Vector(values));
            }
            Value::Tensor {
                rank,
                symmetric,
                components,
                ..
            } => {
                let values = components.as_ref().map(|rows| {
                    rows.iter()
                        .map(|row| row.iter().map(|x| x * scale).collect::<Vec<_>>())
                        .collect::<Vec<_>>()
                });
                if values
                    .as_ref()
                    .is_some_and(|rows| rows.iter().flatten().any(|x| !x.is_finite()))
                {
                    return Err(p.err("non-finite tensor arithmetic"));
                }
                return Ok(Value::Tensor {
                    rank: *rank,
                    symmetric: *symmetric,
                    components: values,
                    expression: Some(spelling),
                });
            }
            Value::Symbolic { rank, .. } => {
                return Ok(Value::Symbolic {
                    rank: *rank,
                    expression: spelling,
                })
            }
            _ => {}
        }
    }
    let abstract_scalar = |value: &Value| {
        matches!(
            value,
            Value::Scalar(_) | Value::Symbolic { rank: [0, 0], .. }
        )
    };
    if op == '*' || op == '/' {
        let tensor = if abstract_scalar(rhs) {
            Some(lhs)
        } else if op == '*' && abstract_scalar(lhs) {
            Some(rhs)
        } else {
            None
        };
        match tensor {
            Some(Value::Tensor {
                rank, symmetric, ..
            }) => {
                return Ok(Value::Tensor {
                    rank: *rank,
                    symmetric: *symmetric,
                    components: None,
                    expression: Some(spelling),
                })
            }
            Some(Value::Vector(_)) => {
                return Ok(Value::Symbolic {
                    rank: [0, 1],
                    expression: spelling,
                })
            }
            Some(Value::Scalar(_) | Value::Symbolic { rank: [0, 0], .. })
                if abstract_scalar(lhs)
                    && abstract_scalar(rhs)
                    && !matches!(rhs, Value::Scalar(x) if *x==0.0 && op=='/') =>
            {
                return Ok(Value::Symbolic {
                    rank: [0, 0],
                    expression: spelling,
                })
            }
            Some(Value::Symbolic { rank, .. }) if !matches!(rhs, Value::Scalar(x) if *x==0.0 && op=='/') => {
                return Ok(Value::Symbolic {
                    rank: *rank,
                    expression: spelling,
                })
            }
            _ => {}
        }
    }
    Err(p.err("tensor multiplication and division require a scalar factor and nonzero divisor"))
}

fn compute(expression: &Expression, scene: &SemanticScene, p: &Input) -> Result<Value> {
    match expression {
        Expression::Number(value) => Ok(Value::Scalar(*value)),
        Expression::Entity(id) => Ok(match &scene.world[id].value {
            Value::Parameter(value) => Value::Scalar(*value),
            value => value.clone(),
        }),
        Expression::Function(_, value) => Ok(value.clone()),
        Expression::Operation(op, a, b) => {
            let lhs = compute(a, scene, p)?;
            let rhs = compute(b, scene, p)?;
            if let (Value::Scalar(a), Value::Scalar(b)) = (&lhs, &rhs) {
                let value = match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' => a / b,
                    _ => unreachable!(),
                };
                return if value.is_finite() {
                    Ok(Value::Scalar(value))
                } else {
                    Err(p.err("non-finite arithmetic result"))
                };
            }
            let spelling = expression.spelling();
            if *op == '*' || *op == '/' {
                if *op == '/' && matches!(rhs,Value::Scalar(x) if x==0.) {
                    return Err(p.err("division by zero"));
                }
                return multiply_values(*op, &lhs, &rhs, spelling, p);
            }
            if let (
                Value::Tensor {
                    rank: a,
                    symmetric: sa,
                    components: ca,
                    ..
                },
                Value::Tensor {
                    rank: b,
                    symmetric: sb,
                    components: cb,
                    ..
                },
            ) = (&lhs, &rhs)
            {
                if a != b {
                    return Err(p.err("tensor addition requires identical index variance"));
                }
                let components = match (ca, cb) {
                    (Some(a), Some(b)) if a.len() == b.len() => {
                        let values: Vec<Vec<_>> = a
                            .iter()
                            .zip(b)
                            .map(|(left, right)| {
                                left.iter()
                                    .zip(right)
                                    .map(|(x, y)| if *op == '+' { x + y } else { x - y })
                                    .collect()
                            })
                            .collect();
                        if values.iter().flatten().any(|x| !x.is_finite()) {
                            return Err(p.err("non-finite tensor arithmetic"));
                        }
                        Some(values)
                    }
                    (Some(_), Some(_)) => return Err(p.err("tensor component dimensions differ")),
                    _ => None,
                };
                return Ok(Value::Tensor {
                    rank: *a,
                    symmetric: *sa && *sb,
                    components,
                    expression: Some(spelling),
                });
            }
            let rank = |value: &Value| match value {
                Value::Scalar(_) => Some([0, 0]),
                Value::Vector(_) => Some([0, 1]),
                Value::Symbolic { rank, .. } => Some(*rank),
                _ => None,
            };
            match (&lhs, &rhs) {
                (Value::Vector(a), Value::Vector(b)) if a.len() == b.len() => {
                    let v: Vec<_> = a
                        .iter()
                        .zip(b)
                        .map(|(x, y)| if *op == '+' { x + y } else { x - y })
                        .collect();
                    if v.iter().any(|x| !x.is_finite()) {
                        return Err(p.err("non-finite vector arithmetic"));
                    }
                    Ok(Value::Vector(v))
                }
                (Value::Vector(_), Value::Vector(_)) => Err(p.err("vector dimensions differ")),
                _ => match rank(&lhs).filter(|r| Some(*r) == rank(&rhs)) {
                    Some(rank) => Ok(Value::Symbolic {
                        rank,
                        expression: spelling,
                    }),
                    None => Err(p.err("addition requires matching scalar or tensor ranks")),
                },
            }
        }
    }
}

pub fn arithmetic(source_text: &str, tokens: &[Token], scene: &SemanticScene) -> Result<Value> {
    compute(
        &parse_expr(source_text, tokens, scene)?,
        scene,
        &Input::new(tokens),
    )
}

fn hypothesis(
    scene: &mut SemanticScene,
    p: &Input,
    predicate: &str,
    entities: &[&str],
    reason: &str,
    authored: bool,
) -> Result<bool> {
    let claim = format!("{predicate}({})", entities.join(","));
    let key = format!("!assumption:{claim}");
    if let Some(existing) = scene.world.get(&key) {
        if !authored || existing.role == "assumption_explicit" {
            return Ok(true);
        }
    }
    let explicit_symbol = entities
        .iter()
        .any(|entity| scene.world.contains_key(&format!("!symbolic:{entity}")));
    if explicit_symbol && !authored {
        return Err(p.ts[0].err(
            "E_UNPROVEN_ASSERTION",
            format!(
                "Cannot establish {claim} — {reason}. Declare the premise with assume {claim}."
            ),
        ));
    }
    scene.world.insert(
        key,
        Entity {
            value: Value::Assumption {
                statement: format!(
                    "{} {claim} — {reason}",
                    if authored {
                        "Assumed"
                    } else {
                        "Legacy premise"
                    }
                ),
            },
            role: if authored {
                "assumption_explicit"
            } else {
                "assumption"
            }
            .into(),
        },
    );
    Ok(true)
}

/// Apply contracted Bianchi only when the expression has explicit Ricci provenance.
fn bianchi_ricci(scene: &SemanticScene, id: &str, metric_id: &str, p: &Input) -> Result<bool> {
    let Value::Tensor {
        expression: Some(source_text),
        ..
    } = tensor_ref(scene, id, p)?
    else {
        return Ok(false);
    };
    let tokens = lex(source_text)?;
    let expr = parse_expr(source_text, &tokens, scene)?;
    let Expression::Operation('-', ricci, subtraction) = expr else {
        return Ok(false);
    };
    let Expression::Entity(ricci_id) = *ricci else {
        return Ok(false);
    };
    let mut factors = Vec::new();
    fn flatten(expr: Expression, out: &mut Vec<Expression>) {
        match expr {
            Expression::Operation('*', a, b) => {
                flatten(*a, out);
                flatten(*b, out);
            }
            other => out.push(other),
        }
    }
    flatten(*subtraction, &mut factors);
    if factors.len()!=3 || !factors.iter().any(|part|part.number()==Some(0.5))
        || !factors.iter().any(|part|matches!(part, Expression::Entity(id) if id==metric_id))
        || !factors.iter().any(|part| match part {
            Expression::Entity(trace)=>matches!(scene.world.get(trace).map(|e|&e.value),Some(Value::Symbolic{expression,rank:[0,0]}) if expression==&format!("trace({metric_id},{ricci_id})")),
            Expression::Function(_,Value::Symbolic{expression,rank:[0,0]})=>expression==&format!("trace({metric_id},{ricci_id})"),
            _=>false,
        }) {
        return Ok(false);
    }
    Ok(
        matches!(tensor_ref(scene,&ricci_id,p)?, Value::Tensor{expression:Some(expression),..} if expression==&format!("ricci({metric_id})")),
    )
}

pub fn assertion(
    source_text: &str,
    pred: &str,
    args: &[&[Token]],
    p: &Input,
    scene: &mut SemanticScene,
    authored: bool,
) -> Result<bool> {
    match pred {
        "positive" => {
            arity(args, 1, p)?;
            if let Ok(id) = only_id(args[0]) {
                if matches!(
                    scene.world.get(&id).map(|e| &e.value),
                    Some(Value::Symbolic { rank: [0, 0], .. })
                ) {
                    return hypothesis(
                        scene,
                        p,
                        pred,
                        &[&id],
                        "symbolic scalar has no numeric value",
                        authored,
                    );
                }
            }
            Ok(scalar(source_text, args[0], scene)? > 0.)
        }
        "non_singular" => {
            arity(args, 1, p)?;
            let id = only_id(args[0])?;
            if let Some(Value::Matrix(a)) = scene.world.get(&id).map(|e| &e.value) {
                // Matrix non-singularity is independent of eigenvalue multiplicity.
                return Ok(noema_math::non_singular_matrix(a).map_err(|m| p.err(m))?);
            }
            let Value::Tensor {
                rank, components, ..
            } = tensor_ref(scene, &id, p)?
            else {
                unreachable!()
            };
            if rank.iter().sum::<usize>() != 2 {
                return Err(p.err("non_singular requires a rank-two tensor or matrix"));
            }
            if let Some(components) = components {
                return noema_math::non_singular_matrix(components).map_err(|m| p.err(m));
            }
            hypothesis(
                scene,
                p,
                pred,
                &[&id],
                "abstract tensor has no components",
                authored,
            )
        }
        "metric_compatible" | "divergence_free" => {
            arity(args, 2, p)?;
            let connection = only_id(args[0])?;
            let target = only_id(args[1])?;
            let Some(Value::Connection { metric: g }) =
                scene.world.get(&connection).map(|e| &e.value)
            else {
                return Err(p.err(format!("'{connection}' is not a Levi-Civita connection")));
            };
            let g = g.clone();
            let components = metric(scene, &g, p)?;
            if pred == "metric_compatible" {
                if target == g {
                    return Ok(true);
                }
                let other = metric(scene, &target, p)?;
                if let (Some(a), Some(b)) = (components, other) {
                    return Ok(a.len() == b.len());
                }
                return hypothesis(
                    scene,
                    p,
                    pred,
                    &[&connection, &target],
                    "compatibility with a second abstract metric is not derived",
                    authored,
                );
            }
            let Value::Tensor {
                rank: [0, 2],
                components: target_values,
                ..
            } = tensor_ref(scene, &target, p)?
            else {
                return Err(p.err("divergence_free requires a covariant rank-two tensor"));
            };
            if let (Some(a), Some(b)) = (components, target_values) {
                return Ok(a.len() == b.len());
            }
            if bianchi_ricci(scene, &target, &g, p)? {
                return Ok(true);
            }
            hypothesis(
                scene,
                p,
                pred,
                &[&connection, &target],
                "components or explicit Ricci provenance are required to verify this claim",
                authored,
            )
        }
        _ => Err(p.err(format!("unknown assertion '{pred}'"))),
    }
}
