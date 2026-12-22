//! Typed relations and a deliberately small verifier for covariant contraction.
//! Author-supplied propositions and checked rewrites have separate entry points.
use crate::token::{lex, split, Input, Token};
use noema_ir::{Entity, Result, SemanticScene, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Node {
    Number(String),
    Symbol(String),
    Indices(Vec<usize>),
    Binary(char, Box<Node>, Box<Node>),
    Call(String, Vec<Node>),
}
impl Node {
    fn binary(op: char, left: Self, right: Self) -> Self {
        Self::Binary(op, Box::new(left), Box::new(right))
    }
    fn call(name: &str, args: Vec<Self>) -> Self {
        Self::Call(name.into(), args)
    }
    fn display(&self, scene: &SemanticScene) -> String {
        match self {
            Self::Number(n) => n.clone(),
            Self::Indices(indices) => format!("{indices:?}"),
            Self::Symbol(s) if scene.world.contains_key(s) => format!("@{s}"),
            Self::Symbol(s) => s.clone(),
            Self::Binary(op, l, r) => format!("({} {op} {})", l.display(scene), r.display(scene)),
            Self::Call(name, args) => format!(
                "{name}({})",
                args.iter()
                    .map(|e| e.display(scene))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
    fn typed(&self, scene: &SemanticScene) -> bool {
        match self {
            Self::Number(_) | Self::Indices(_) => false,
            Self::Symbol(name) => matches!(
                scene.world.get(name).map(|entity| &entity.value),
                Some(
                    Value::Field { .. }
                        | Value::Tensor { .. }
                        | Value::Connection { .. }
                        | Value::Symbolic { .. }
                )
            ),
            Self::Binary(_, l, r) => l.typed(scene) || r.typed(scene),
            Self::Call(name, args) => {
                matches!(
                    name.as_str(),
                    "div" | "grad" | "laplacian" | "trace" | "component"
                ) || args.iter().any(|e| e.typed(scene))
            }
        }
    }
    fn constant(&self, scene: &SemanticScene) -> bool {
        match self {
            Self::Number(_) => true,
            Self::Indices(_) => false,
            Self::Symbol(name) => {
                name == "pi"
                    || matches!(
                        scene.world.get(name).map(|e| &e.value),
                        Some(Value::Scalar(_) | Value::Parameter(_))
                    )
            }
            Self::Binary(_, l, r) => l.constant(scene) && r.constant(scene),
            Self::Call(name, args) => {
                (scalar_function(name) || named_field(name, scene).is_some())
                    && args.iter().all(|v| v.constant(scene))
            }
        }
    }
}

fn parse_term(p: &mut Input<'_>, min: u8) -> Result<Node> {
    let mut left = match p.peek() {
        "+" | "-" => {
            let op = p.next()?.text.as_str();
            let inner = parse_term(p, 3)?;
            if op == "-" {
                Node::binary('*', Node::Number("-1".into()), inner)
            } else {
                inner
            }
        }
        "(" => parse_expr(p.group("(")?)?,
        "[" => {
            let indices = split(p.group("[")?)
                .map(|tokens| {
                    if let [token] = tokens {
                        if let Ok(index) = token.text.parse::<usize>() {
                            return Ok(index);
                        }
                    }
                    Err(Input::new(tokens).err("tensor indices must be nonnegative integers"))
                })
                .collect::<Result<_>>()?;
            Node::Indices(indices)
        }
        _ => {
            let reference = p.eat("@");
            if !reference && p.peek().parse::<f64>().is_ok() {
                let number = p.next()?;
                if number.unit.is_some() {
                    return Err(number.err("E_UNIT", "formula coefficients are unitless"));
                }
                Node::Number(number.text.clone())
            } else {
                let name = p.id()?;
                if p.peek() == "(" {
                    let args = split(p.group("(")?)
                        .map(parse_expr)
                        .collect::<Result<_>>()?;
                    Node::Call(name, args)
                } else {
                    Node::Symbol(name)
                }
            }
        }
    };
    loop {
        let (op, lb, rb) = match p.peek() {
            "+" => ('+', 1, 2),
            "-" => ('-', 1, 2),
            "*" => ('*', 2, 3),
            "/" => ('/', 2, 3),
            "^" => ('^', 4, 4),
            _ => break,
        };
        if lb < min {
            break;
        }
        p.next()?;
        left = Node::binary(op, left, parse_term(p, rb)?);
    }
    Ok(left)
}
fn parse_expr(tokens: &[Token]) -> Result<Node> {
    let mut p = Input::new(tokens);
    let node = parse_term(&mut p, 0)?;
    p.finish()?;
    Ok(node)
}
fn expression(source: &str) -> Result<Node> {
    parse_expr(&lex(source)?)
}
const COMPARISONS: &[&str] = &["==", "!=", "<", "<=", ">", ">=", "~=", "propto"];
fn relations(tokens: &[Token]) -> Result<(Vec<Node>, Vec<String>)> {
    let mut expressions = Vec::new();
    let mut ops = Vec::new();
    let mut start = 0;
    for (i, t) in tokens.iter().enumerate() {
        if COMPARISONS.contains(&t.text.as_str()) {
            expressions.push(parse_expr(&tokens[start..i])?);
            ops.push(t.text.clone());
            start = i + 1;
        }
    }
    expressions.push(parse_expr(&tokens[start..])?);
    Ok((expressions, ops))
}
pub(super) fn has_comparisons(source: &str) -> bool {
    lex(source).is_ok_and(|tokens| {
        tokens.iter().filter(|t| t.text == "==").count() > 1
            || tokens
                .iter()
                .any(|t| t.text == "=>" || t.text != "==" && COMPARISONS.contains(&t.text.as_str()))
    })
}
pub(super) fn numeric_relation(source: &str, scene: &SemanticScene) -> bool {
    let Ok(input) = lex(source) else { return false };
    let Ok((values, ops)) = relations(&input) else {
        return false;
    };
    !ops.is_empty()
        && values
            .iter()
            .all(|v| numeric_components(v, scene).is_some())
}
pub(super) fn involved(source: &str, scene: &SemanticScene) -> bool {
    fn has_tensor(tokens: &[Token], scene: &SemanticScene) -> bool {
        tokens.iter().any(|t| {
            matches!(
                t.text.as_str(),
                "div" | "grad" | "laplacian" | "trace" | "component"
            ) && t.group.is_none()
                || Node::Symbol(t.text.clone()).typed(scene)
                || t.group.as_ref().is_some_and(|g| has_tensor(g, scene))
        })
    }
    lex(source).is_ok_and(|tokens| has_tensor(&tokens, scene))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Type {
    Zero,
    Rank([usize; 2]),
    Connection,
}
const SCALAR: Type = Type::Rank([0, 0]);
const COVECTOR: Type = Type::Rank([0, 1]);
fn scalar(type_: Type) -> bool {
    matches!(type_, Type::Zero | SCALAR)
}
fn scalar_function(name: &str) -> bool {
    matches!(name, "sin" | "cos" | "tan" | "exp" | "ln" | "log" | "sqrt")
}
fn connection<'a>(node: &Node, scene: &'a SemanticScene) -> Option<&'a str> {
    let Node::Symbol(id) = node else { return None };
    match &scene.world.get(id)?.value {
        Value::Connection { metric } => Some(metric),
        _ => None,
    }
}
fn tensor_data<'a>(
    node: &Node,
    scene: &'a SemanticScene,
) -> Option<(bool, Option<&'a [Vec<f64>]>)> {
    let Node::Symbol(id) = node else { return None };
    match &scene.world.get(id)?.value {
        Value::Tensor {
            rank: [0, 2],
            symmetric,
            components,
            ..
        } => Some((*symmetric, components.as_deref())),
        _ => None,
    }
}
fn concrete_matrix<'a>(node: &Node, scene: &'a SemanticScene) -> Option<&'a [Vec<f64>]> {
    let Node::Symbol(id) = node else { return None };
    match &scene.world.get(id)?.value {
        Value::Matrix(values)
        | Value::Tensor {
            components: Some(values),
            ..
        } => Some(values),
        _ => None,
    }
}
fn shape(node: &Node, scene: &SemanticScene) -> std::result::Result<Type, String> {
    infer_shape(node, scene, false)
}
fn infer_shape(
    node: &Node,
    scene: &SemanticScene,
    free: bool,
) -> std::result::Result<Type, String> {
    let shape = |node: &Node| infer_shape(node, scene, free);
    let mismatch = |op, a, b| format!("operator {op} cannot combine {a:?} with {b:?}");
    match node {
        Node::Indices(_) => Err("indices can only appear in component(tensor, [i, j])".into()),
        Node::Number(n) => match n.parse::<f64>() {
            Ok(v) if v == 0. => Ok(Type::Zero),
            Ok(v) if v.is_finite() => Ok(SCALAR),
            _ => Err("expected a finite coefficient".into()),
        },
        Node::Symbol(s) if s == "pi" => Ok(SCALAR),
        Node::Symbol(s) => match scene.world.get(s).map(|e| &e.value) {
            Some(Value::Tensor { rank, .. } | Value::Symbolic { rank, .. }) => {
                Ok(Type::Rank(*rank))
            }
            Some(Value::Vector(_)) => Ok(Type::Rank([1, 0])),
            Some(Value::Matrix(_)) => Ok(Type::Rank([1, 1])),
            Some(
                Value::Scalar(_) | Value::Parameter(_) | Value::Field { .. } | Value::Expression(_),
            ) => Ok(SCALAR),
            Some(Value::Connection { .. }) => Ok(Type::Connection),
            None if free => Ok(SCALAR),
            _ => Err(format!(
                "'{s}' is not a declared tensor, field, connection or scalar"
            )),
        },
        Node::Binary(op, l, r) => {
            let a = shape(l)?;
            let b = shape(r)?;
            match (*op, a, b) {
                (_, Type::Connection, _) | (_, _, Type::Connection) => Err(mismatch(op, a, b)),
                ('+' | '-', Type::Zero, _) => Ok(b),
                ('+' | '-', _, Type::Zero) => Ok(a),
                ('+' | '-', _, _) if a == b => Ok(a),
                ('*', Type::Zero, _) | ('*', _, Type::Zero) => Ok(Type::Zero),
                ('*', Type::Rank([1, 1]), Type::Rank([1, 0])) => Ok(Type::Rank([1, 0])),
                ('*', Type::Rank([1, 1]), Type::Rank([1, 1])) => Ok(Type::Rank([1, 1])),
                ('*', Type::Rank([u, d]), Type::Rank([v, e])) => Ok(Type::Rank([u + v, d + e])),
                ('/', _, SCALAR) => Ok(a),
                ('^', _, _) if scalar(a) && scalar(b) => Ok(SCALAR),
                _ => Err(mismatch(op, a, b)),
            }
        }
        Node::Call(name, args) => match (name.as_str(), args.as_slice()) {
            ("trace", [metric, tensor]) => {
                let Some((true, g)) = tensor_data(metric, scene) else {
                    return Err(
                        "trace requires a symmetric (0, 2) metric as its first argument".into(),
                    );
                };
                if let (Some(g), Some((_, Some(t)))) = (g, tensor_data(tensor, scene)) {
                    noema_math::metric_trace(g, t)?;
                } else if let Some(g) = g {
                    noema_math::inverse_metric(g)?;
                }
                if shape(tensor)? != Type::Rank([0, 2]) {
                    return Err("trace requires a covariant rank-two tensor".into());
                }
                Ok(SCALAR)
            }
            ("component", [tensor, Node::Indices(indices)]) => {
                let Type::Rank([up, down]) = shape(tensor)? else {
                    return Err("component requires a tensor with indices".into());
                };
                if indices.len() != up + down || indices.is_empty() {
                    return Err("component index count does not match tensor rank".into());
                }
                if let Some(components) = concrete_matrix(tensor, scene) {
                    if let [row, col] = indices.as_slice() {
                        if components.get(*row).and_then(|row| row.get(*col)).is_none() {
                            return Err("component index is out of bounds".into());
                        }
                    }
                }
                Ok(SCALAR)
            }
            ("grad", [a]) if scalar(shape(a)?) => Ok(COVECTOR),
            ("laplacian", [a]) if scalar(shape(a)?) => Ok(SCALAR),
            ("div", [conn, arg]) if connection(conn, scene).is_some() => match shape(arg)? {
                Type::Zero => Ok(Type::Zero),
                Type::Rank([u, d]) if u > 0 => Ok(Type::Rank([u - 1, d])),
                Type::Rank([0, d]) if d > 0 => Ok(Type::Rank([0, d - 1])),
                _ => Err("div requires a tensor with an index to contract".into()),
            },
            (f, [a]) if scalar_function(f) && scalar(shape(a)?) => {
                if numeric(a, scene).is_some() && numeric(node, scene).is_none() {
                    return Err(format!("'{f}' is undefined on the supplied argument"));
                }
                Ok(SCALAR)
            }
            (name, args) if named_field(name, scene).is_some() => {
                let (variables, expression, parameters) = named_field(name, scene).unwrap();
                if args.len() != variables.len() {
                    return Err(format!("'{name}' expects {} arguments", variables.len()));
                }
                for (arg, label) in args.iter().zip(variables) {
                    let is_formal_coordinate =
                        matches!(arg, Node::Symbol(s) if s==label && !scene.world.contains_key(s));
                    if !is_formal_coordinate && !scalar(shape(arg)?) {
                        return Err(format!("'{name}' takes scalar coordinates"));
                    }
                }
                if let Some(point) = args
                    .iter()
                    .map(|a| numeric(a, scene))
                    .collect::<Option<Vec<_>>>()
                {
                    noema_math::FieldKernel::new(variables, expression, parameters)?
                        .evaluate(&point)?;
                }
                Ok(SCALAR)
            }
            _ => Err(format!("invalid arguments to '{name}' in a typed relation")),
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rational {
    numerator: i128,
    denominator: i128,
}
const ONE: Rational = Rational {
    numerator: 1,
    denominator: 1,
};
impl Rational {
    fn new(mut n: i128, mut d: i128) -> Option<Self> {
        if d == 0 {
            return None;
        }
        if d < 0 {
            n = n.checked_neg()?;
            d = d.checked_neg()?;
        }
        let (mut a, mut b) = (d, n.checked_rem(d)?.abs());
        while b != 0 {
            (a, b) = (b, a % b);
        }
        Some(Self {
            numerator: n / a,
            denominator: d / a,
        })
    }
    fn decimal(text: &str) -> Option<Self> {
        let (digits, exp) = match text.split_once(['e', 'E']) {
            Some((s, e)) => (s, e.parse::<i32>().ok()?),
            None => (text, 0),
        };
        let scale = digits
            .split_once('.')
            .map_or(0_i32, |(_, fraction)| fraction.len() as i32)
            .checked_sub(exp)?;
        let n = digits.replace('.', "").parse::<i128>().ok()?;
        if scale >= 0 {
            Self::new(n, 10_i128.checked_pow(scale as u32)?)
        } else {
            Self::new(
                n.checked_mul(10_i128.checked_pow(scale.unsigned_abs())?)?,
                1,
            )
        }
    }
    fn add(self, other: Self) -> Option<Self> {
        Self::new(
            self.numerator
                .checked_mul(other.denominator)?
                .checked_add(other.numerator.checked_mul(self.denominator)?)?,
            self.denominator.checked_mul(other.denominator)?,
        )
    }
    fn multiply(self, other: Self) -> Option<Self> {
        Self::new(
            self.numerator.checked_mul(other.numerator)?,
            self.denominator.checked_mul(other.denominator)?,
        )
    }
    fn neg(self) -> Option<Self> {
        Self::new(self.numerator.checked_neg()?, self.denominator)
    }
    fn reciprocal(self) -> Option<Self> {
        Self::new(self.denominator, self.numerator)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
struct Product {
    scalar: Vec<String>,
    tensor: Vec<String>,
}
type Poly = BTreeMap<Product, Rational>;
fn insert(out: &mut Poly, word: Product, coefficient: Rational) -> Option<()> {
    let value = match out.get(&word) {
        Some(old) => old.add(coefficient)?,
        None => coefficient,
    };
    if value.numerator == 0 {
        out.remove(&word);
    } else {
        out.insert(word, value);
    }
    Some(())
}
fn one(value: Rational) -> Poly {
    if value.numerator == 0 {
        return Poly::new();
    }
    BTreeMap::from([(Product::default(), value)])
}
fn add(mut a: Poly, b: Poly, negative: bool) -> Option<Poly> {
    if a.len().checked_add(b.len())? > 4096 {
        return None;
    }
    for (word, value) in b {
        insert(&mut a, word, if negative { value.neg()? } else { value })?;
    }
    Some(a)
}
fn mult(a: &Poly, b: &Poly) -> Option<Poly> {
    if a.len().checked_mul(b.len())? > 4096 {
        return None;
    }
    let mut out = Poly::new();
    for (x, ca) in a {
        for (y, cb) in b {
            let mut product = x.clone();
            product.scalar.extend(y.scalar.iter().cloned());
            product.scalar.sort_unstable();
            product.tensor.extend(y.tensor.iter().cloned());
            if product.scalar.len() + product.tensor.len() > 256 {
                return None;
            }
            insert(&mut out, product, ca.multiply(*cb)?)?;
        }
    }
    Some(out)
}
fn atom(label: String, scalar: bool) -> Poly {
    let key = if scalar {
        Product {
            scalar: vec![label],
            tensor: vec![],
        }
    } else {
        Product {
            scalar: vec![],
            tensor: vec![label],
        }
    };
    BTreeMap::from([(key, ONE)])
}
fn pure_coefficient(poly: &Poly) -> Option<Rational> {
    match poly.len() {
        0 => Rational::new(0, 1),
        1 => poly.get(&Product::default()).copied(),
        _ => None,
    }
}
fn fold_linear(
    arg: &Node,
    scene: &SemanticScene,
    opaque: &impl Fn(&Node) -> Option<Poly>,
) -> Option<Poly> {
    match arg {
        Node::Binary(op @ ('+' | '-'), l, r) => add(
            fold_linear(l, scene, opaque)?,
            fold_linear(r, scene, opaque)?,
            *op == '-',
        ),
        Node::Binary('*', l, r) if l.constant(scene) => {
            mult(&normal(l, scene)?, &fold_linear(r, scene, opaque)?)
        }
        Node::Binary('*', l, r) if r.constant(scene) => {
            mult(&fold_linear(l, scene, opaque)?, &normal(r, scene)?)
        }
        Node::Binary('/', l, r) if r.constant(scene) => mult(
            &fold_linear(l, scene, opaque)?,
            &one(pure_coefficient(&normal(r, scene)?)?.reciprocal()?),
        ),
        _ => opaque(arg),
    }
}
fn scalar_derivative(name: &str, arg: &Node, scene: &SemanticScene) -> Option<Poly> {
    fold_linear(arg, scene, &|inner| {
        if inner.constant(scene) {
            return Some(Poly::new());
        }
        Some(atom(
            format!("{name}:{:?}", normal(inner, scene)?),
            name == "laplacian",
        ))
    })
}
fn divergence(conn: &Node, arg: &Node, scene: &SemanticScene) -> Option<Poly> {
    let metric = connection(conn, scene)?;
    fold_linear(arg, scene, &|inner| {
        match inner {
            Node::Symbol(id) if id == metric => return Some(Poly::new()),
            Node::Binary('*', l, r) => {
                let varying_scalar = match (l.as_ref(), r.as_ref()) {
                    (Node::Symbol(id), b) if id == metric && scalar(shape(b, scene).ok()?) => {
                        Some(b)
                    }
                    (a, Node::Symbol(id)) if id == metric && scalar(shape(a, scene).ok()?) => {
                        Some(a)
                    }
                    _ => None,
                };
                if let Some(f) = varying_scalar {
                    return scalar_derivative("grad", f, scene);
                }
            }
            _ => {}
        }
        let scalar =
            scalar(shape(&Node::call("div", vec![conn.clone(), inner.clone()]), scene).ok()?);
        Some(atom(
            format!("div:{}:{:?}", conn.display(scene), normal(inner, scene)?),
            scalar,
        ))
    })
}
fn normal(node: &Node, scene: &SemanticScene) -> Option<Poly> {
    Some(match node {
        Node::Number(v) => one(Rational::decimal(v)?),
        Node::Indices(_) => return None,
        Node::Symbol(s) => atom(s.clone(), scalar(shape(node, scene).ok()?)),
        Node::Binary(op, l, r) => {
            let left = normal(l, scene)?;
            let right = normal(r, scene)?;
            match op {
                '+' | '-' => add(left, right, *op == '-')?,
                '*' => mult(&left, &right)?,
                '/' => mult(&left, &one(pure_coefficient(&right)?.reciprocal()?))?,
                '^' => {
                    let exponent = pure_coefficient(&right)?;
                    if exponent.denominator != 1 || !(0..=16).contains(&exponent.numerator) {
                        return None;
                    }
                    let mut out = one(ONE);
                    for _ in 0..exponent.numerator {
                        out = mult(&out, &left)?;
                    }
                    out
                }
                _ => return None,
            }
        }
        Node::Call(name, args) => match (name.as_str(), args.as_slice()) {
            ("div", [conn, arg]) => divergence(conn, arg, scene)?,
            ("trace" | "component", [_, _]) => atom(node.display(scene), true),
            (name @ ("grad" | "laplacian"), [a]) => scalar_derivative(name, a, scene)?,
            (name, [a]) if scalar_function(name) => {
                atom(format!("{name}:{:?}", normal(a, scene)?), true)
            }
            (name, args) if named_field(name, scene).is_some() => {
                let canonical: Option<Vec<_>> = args.iter().map(|arg| normal(arg, scene)).collect();
                let label = canonical.map_or_else(
                    || node.display(scene),
                    |values| format!("{name}:{values:?}"),
                );
                atom(label, true)
            }
            _ => return None,
        },
    })
}
fn equality(source: &str) -> Option<(Node, Node)> {
    let input = lex(source).ok()?;
    let (mut values, operators) = relations(&input).ok()?;
    if operators != ["=="] {
        return None;
    }
    let right = values.pop()?;
    Some((values.pop()?, right))
}

pub(super) fn equivalent(a: &str, b: &str, scene: &SemanticScene) -> bool {
    let residual = |text: &str| {
        let (l, r) = equality(text)?;
        shape(&l, scene).ok()?;
        shape(&r, scene).ok()?;
        add(normal(&l, scene)?, normal(&r, scene)?, true)
    };
    let (Some(x), Some(y)) = (residual(a), residual(b)) else {
        return false;
    };
    x == y
        || (x.len() == y.len()
            && x.iter()
                .all(|(k, v)| y.get(k).and_then(|w| w.neg()) == Some(*v)))
}

fn numeric(node: &Node, scene: &SemanticScene) -> Option<f64> {
    use noema_math::Expr;
    match node {
        Node::Number(value) => value.parse::<f64>().ok().filter(|v| v.is_finite()),
        Node::Symbol(name) if name == "pi" => Some(std::f64::consts::PI),
        Node::Symbol(name) => match scene.world.get(name)?.value {
            Value::Scalar(x) | Value::Parameter(x) => Some(x),
            _ => None,
        },
        Node::Binary(op, l, r) => {
            let left = Expr::Number(numeric(l, scene)?);
            let right = Expr::Number(numeric(r, scene)?);
            Expr::Binary(*op, Box::new(left), Box::new(right))
                .eval(&BTreeMap::new())
                .ok()
        }
        Node::Call(name, args) => match (name.as_str(), args.as_slice()) {
            ("trace", [metric, tensor]) => {
                let (true, Some(g)) = tensor_data(metric, scene)? else {
                    return None;
                };
                let (_, Some(t)) = tensor_data(tensor, scene)? else {
                    return None;
                };
                noema_math::metric_trace(g, t).ok()
            }
            ("component", [target, Node::Indices(indices)]) => {
                let matrix = concrete_matrix(target, scene)?;
                match indices.as_slice() {
                    [row, col] => matrix.get(*row)?.get(*col).copied(),
                    _ => None,
                }
            }
            (f, [arg]) if scalar_function(f) => {
                Expr::Call(f.into(), Box::new(Expr::Number(numeric(arg, scene)?)))
                    .eval(&BTreeMap::new())
                    .ok()
            }
            (name, args) => {
                let (variables, expression, parameters) = named_field(name, scene)?;
                let point = args
                    .iter()
                    .map(|a| numeric(a, scene))
                    .collect::<Option<Vec<_>>>()?;
                noema_math::FieldKernel::new(variables, expression, parameters)
                    .ok()?
                    .evaluate(&point)
                    .ok()
            }
        },
        Node::Indices(_) => None,
    }
}

type FieldParts<'a> = (&'a [String], &'a str, &'a BTreeMap<String, f64>);
fn named_field<'a>(id: &str, scene: &'a SemanticScene) -> Option<FieldParts<'a>> {
    if let Value::Field {
        variables,
        expression,
        parameters,
    } = &scene.world.get(id)?.value
    {
        Some((variables, expression, parameters))
    } else {
        None
    }
}
fn field_kernel(node: &Node, scene: &SemanticScene) -> Option<noema_math::FieldKernel> {
    let Node::Symbol(id) = node else { return None };
    let (variables, expression, parameters) = named_field(id, scene)?;
    noema_math::FieldKernel::new(variables, expression, parameters).ok()
}
fn evaluate_sample(node: &Node, scene: &SemanticScene, point: &[f64]) -> Option<f64> {
    if let Some(value) = numeric(node, scene) {
        return Some(value);
    }
    match node {
        Node::Symbol(_) => field_kernel(node, scene)?.evaluate(point).ok(),
        Node::Call(name, args) if name == "laplacian" && args.len() == 1 => {
            field_kernel(&args[0], scene)?.laplacian(point).ok()
        }
        Node::Binary(op, l, r) => {
            let l = evaluate_sample(l, scene, point)?;
            let r = evaluate_sample(r, scene, point)?;
            noema_math::Expr::Binary(
                *op,
                Box::new(noema_math::Expr::Number(l)),
                Box::new(noema_math::Expr::Number(r)),
            )
            .eval(&BTreeMap::new())
            .ok()
        }
        _ => None,
    }
}
fn field_comparison(left: &Node, right: &Node, scene: &SemanticScene) -> Option<(bool, String)> {
    fn has_laplacian(node: &Node) -> bool {
        match node {
            Node::Call(name, _) if name == "laplacian" => true,
            Node::Binary(_, l, r) => has_laplacian(l) || has_laplacian(r),
            _ => false,
        }
    }
    if !has_laplacian(left) && !has_laplacian(right) {
        return None;
    }
    fn chart<'a>(node: &Node, scene: &'a SemanticScene, charts: &mut Vec<&'a [String]>) {
        match node {
            Node::Symbol(id) => {
                if let Some(Value::Field { variables, .. }) = scene.world.get(id).map(|e| &e.value)
                {
                    charts.push(variables);
                }
            }
            Node::Binary(_, l, r) => {
                chart(l, scene, charts);
                chart(r, scene, charts);
            }
            Node::Call(_, args) => {
                for arg in args {
                    chart(arg, scene, charts);
                }
            }
            _ => {}
        }
    }
    let mut charts = Vec::new();
    chart(left, scene, &mut charts);
    chart(right, scene, &mut charts);
    let coordinates = *charts.first()?;
    if charts.len() < 2 || charts.iter().any(|labels| *labels != coordinates) {
        return None;
    }
    let points = [vec![0.; coordinates.len()], vec![0.5; coordinates.len()]];
    let mut samples = Vec::new();
    let mut differs = false;
    for point in points {
        let Some(a) = evaluate_sample(left, scene, &point) else {
            continue;
        };
        let Some(b) = evaluate_sample(right, scene, &point) else {
            continue;
        };
        differs |= (a - b).abs() > 1e-10 * a.abs().max(b.abs()).max(1.);
        samples.push(format!("{point:?}: {a:.8} vs {b:.8}"));
    }
    if samples.is_empty() {
        return None;
    }
    let report = if differs {
        "The illustrative fields disagree with the displayed equation"
    } else {
        "The field expressions agree at the sampled coordinates"
    };
    Some((
        differs,
        format!(
            "{report} in the declared Euclidean chart (lhs vs rhs, {}).",
            samples.join("; ")
        ),
    ))
}

#[derive(PartialEq, Eq)]
enum Truth {
    True,
    False(String),
    Unknown,
}
fn proposition(
    tokens: &[Token],
    scene: &SemanticScene,
    free: bool,
    inside_implication: bool,
    level: usize,
    evidence: &mut Vec<String>,
) -> Result<Truth> {
    let input = Input::new(tokens);
    if level > 128 {
        return Err(input.err("implication nesting exceeds 128"));
    }
    if let [one] = tokens {
        if one.text == "(" {
            return proposition(
                one.children("(")?,
                scene,
                free,
                inside_implication,
                level + 1,
                evidence,
            );
        }
    }
    if let Some(at) = tokens.iter().position(|token| token.text == "=>") {
        let antecedent = proposition(&tokens[..at], scene, free, true, level + 1, evidence)?;
        let consequent = proposition(&tokens[at + 1..], scene, free, true, level + 1, evidence)?;
        return Ok(match (antecedent, consequent) {
            (Truth::False(_), _) | (_, Truth::True) => Truth::True,
            (Truth::True, other) => other,
            _ => Truth::Unknown,
        });
    }

    let (values, operators) = relations(tokens)?;
    if operators.is_empty() {
        let node = &values[0];
        if inside_implication {
            if let Node::Symbol(id) = node {
                if id == "true" {
                    return Ok(Truth::True);
                }
                if id == "false" {
                    return Ok(Truth::False("false proposition".into()));
                }
                if let Some(source) = scene.equations.get(id) {
                    return proposition(
                        &lex(source)?,
                        scene,
                        !involved(source, scene),
                        true,
                        level + 1,
                        evidence,
                    );
                }
                if !scene.world.contains_key(id) {
                    return Ok(Truth::Unknown);
                }
            }
            return Err(input.err("=> expects propositions on both sides"));
        }
        infer_shape(node, scene, free).map_err(|why| input.err(why))?;
        return Ok(Truth::True);
    }

    let mut truth = Truth::True;
    for (pair, relation) in values.windows(2).zip(operators) {
        let (left, right) = (&pair[0], &pair[1]);
        let a = infer_shape(left, scene, free).map_err(|why| input.err(why))?;
        let b = infer_shape(right, scene, free).map_err(|why| input.err(why))?;
        if a == Type::Connection
            || b == Type::Connection
            || (a != b && a != Type::Zero && b != Type::Zero)
        {
            return Err(input.err(format!("cannot compare tensor ranks {a:?} and {b:?}")));
        }
        if ["<", "<=", ">", ">="].contains(&relation.as_str()) && !(scalar(a) && scalar(b)) {
            return Err(input.err("ordered comparisons require scalars"));
        }
        let exact = left == right
            || normal(left, scene)
                .zip(normal(right, scene))
                .is_some_and(|(p, q)| p == q)
            || (relation == "==" && definition_matches(left, right, scene));
        let evaluated = if exact {
            Some(!matches!(relation.as_str(), "!=" | "<" | ">"))
        } else {
            let entries = |node| numeric_components(node, scene);
            match (entries(left), entries(right)) {
                (Some(mut left_entries), Some(mut right_entries)) => {
                    if let (Some(left_matrix), Some(right_matrix)) =
                        (concrete_matrix(left, scene), concrete_matrix(right, scene))
                    {
                        let dimensions = |m: &[Vec<f64>]| (m.len(), m.first().map_or(0, Vec::len));
                        if dimensions(left_matrix) != dimensions(right_matrix) {
                            return Err(input.err("numeric tensor dimensions differ"));
                        }
                    }
                    if a == Type::Zero {
                        left_entries.resize(right_entries.len(), 0.);
                    }
                    if b == Type::Zero {
                        right_entries.resize(left_entries.len(), 0.);
                    }
                    if left_entries.len() != right_entries.len() {
                        return Err(input.err("numeric tensor dimensions differ"));
                    }
                    Some(compare_entries(&left_entries, &right_entries, &relation))
                }
                _ => None,
            }
        };
        match evaluated {
            Some(false) => {
                truth = Truth::False(format!(
                    "relation is false: {} {relation} {}",
                    left.display(scene),
                    right.display(scene)
                ))
            }
            Some(true) => {}
            None => {
                if truth == Truth::True {
                    truth = Truth::Unknown;
                }
                if relation == "==" {
                    if let Some((conflict, observation)) = field_comparison(left, right, scene) {
                        if conflict && !inside_implication {
                            return Err(tokens[0].err("E_FIELD_CONTRADICTION", observation));
                        }
                        evidence.push(observation);
                    }
                }
            }
        }
    }
    Ok(truth)
}
fn definition_matches(left: &Node, right: &Node, scene: &SemanticScene) -> bool {
    let Node::Symbol(id) = left else { return false };
    let Some(Value::Tensor {
        expression: Some(definition),
        ..
    }) = scene.world.get(id).map(|e| &e.value)
    else {
        return false;
    };
    expression(definition)
        .ok()
        .and_then(|e| normal(&e, scene))
        .zip(normal(right, scene))
        .is_some_and(|(a, b)| a == b)
}
fn numeric_components(node: &Node, scene: &SemanticScene) -> Option<Vec<f64>> {
    if let Some(number) = numeric(node, scene) {
        return Some(vec![number]);
    }
    let Node::Symbol(id) = node else { return None };
    match &scene.world.get(id)?.value {
        Value::Vector(v) => Some(v.clone()),
        Value::Matrix(m)
        | Value::Tensor {
            components: Some(m),
            ..
        } => Some(m.iter().flatten().copied().collect()),
        _ => None,
    }
}
fn compare_entries(a: &[f64], b: &[f64], operator: &str) -> bool {
    let near = |x: f64, y: f64| (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.);
    match operator {
        "==" => a == b,
        "!=" => a != b,
        "~=" => a.iter().zip(b).all(|(&x, &y)| near(x, y)),
        "<" => a[0] < b[0],
        "<=" => a[0] <= b[0],
        ">" => a[0] > b[0],
        ">=" => a[0] >= b[0],
        "propto" => {
            let scale = |values: &[f64]| values.iter().fold(0_f64, |max, &v| max.max(v.abs()));
            let (sa, sb) = (scale(a), scale(b));
            if sa == 0. || sb == 0. {
                return sa == sb;
            }
            let positive = a.iter().zip(b).all(|(&x, &y)| near(x / sa, y / sb));
            let negative = a.iter().zip(b).all(|(&x, &y)| near(x / sa, -y / sb));
            positive || negative
        }
        _ => unreachable!("unknown comparison operator"),
    }
}

pub(super) fn validate(
    name: &str,
    source: &str,
    at: &Token,
    scene: &mut SemanticScene,
    prior: Option<&str>,
    rewrite: bool,
) -> Result<()> {
    let err = |message: String| at.err("E_TENSOR_RELATION", message);
    let mut evidence = Vec::new();
    let free = !involved(source, scene);
    let value = proposition(&lex(source)?, scene, free, false, 0, &mut evidence).map_err(|e| {
        if matches!(e.code.as_str(), "E_UNIT" | "E_FIELD_CONTRADICTION") {
            e
        } else {
            err(e.message)
        }
    })?;
    match value {
        Truth::False(message) => return Err(err(message)),
        Truth::Unknown if !rewrite && !prior.is_some_and(|p| equivalent(p, source, scene)) => {
            let statement = if evidence.is_empty() {
                format!("Authored proposition {name}: {source}")
            } else {
                format!(
                    "Authored proposition {name}: {source}. {}",
                    evidence.join(" ")
                )
            };
            scene.world.insert(
                format!("!assumption:equation:{name}"),
                Entity {
                    role: "assumption".into(),
                    value: Value::Assumption { statement },
                },
            );
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn substitute(
    old: &str,
    from: &[Token],
    to: &[Token],
    at: &Token,
    scene: &SemanticScene,
) -> Result<String> {
    let err = |why: &str| at.err("E_REWRITE_UNVERIFIED", why);
    let from = parse_expr(from)?;
    let to = parse_expr(to)?;
    if shape(&from, scene).ok() != shape(&to, scene).ok()
        || !normal(&from, scene)
            .zip(normal(&to, scene))
            .is_some_and(|(a, b)| a == b)
    {
        return Err(err(
            "substitution is not supported by the declared metric and connection",
        ));
    }
    fn replace(expr: &mut Node, from: &Node, to: &Node) -> bool {
        if expr == from {
            *expr = to.clone();
            return true;
        }
        match expr {
            Node::Binary(_, l, r) => replace(l, from, to) | replace(r, from, to),
            Node::Call(_, args) => args
                .iter_mut()
                .fold(false, |hit, e| replace(e, from, to) | hit),
            _ => false,
        }
    }
    let (mut l, mut r) = equality(old).ok_or_else(|| err("substitute needs a single equality"))?;
    if !(replace(&mut l, &from, &to) | replace(&mut r, &from, &to)) {
        return Err(err(
            "the substitution source does not appear in the equation",
        ));
    }
    Ok(format!("{} == {}", l.display(scene), r.display(scene)))
}

pub(super) fn factor_connection(
    old: &str,
    id: &str,
    at: &Token,
    scene: &SemanticScene,
) -> Result<String> {
    let err = || {
        at.err(
            "E_REWRITE_UNVERIFIED",
            "factor_out needs divergences under the same connection and constant coefficients",
        )
    };
    fn inside(node: Node, id: &str, scene: &SemanticScene) -> Option<Node> {
        match node {
            Node::Number(ref value) if value.parse::<f64>().ok() == Some(0.0) => Some(node),
            Node::Call(name, mut args)
                if name == "div" && args.len() == 2 && args[0] == Node::Symbol(id.into()) =>
            {
                args.pop()
            }
            Node::Binary(op @ ('+' | '-'), l, r) => Some(Node::binary(
                op,
                inside(*l, id, scene)?,
                inside(*r, id, scene)?,
            )),
            Node::Binary(op @ ('*' | '/'), l, r) if r.constant(scene) => {
                Some(Node::binary(op, inside(*l, id, scene)?, *r))
            }
            Node::Binary('*', l, r) if l.constant(scene) => {
                Some(Node::binary('*', *l, inside(*r, id, scene)?))
            }
            _ => None,
        }
    }
    let (lhs, rhs) = equality(old).ok_or_else(err)?;
    let arg = inside(lhs, id, scene).ok_or_else(err)?;
    let merged = Node::call("div", vec![Node::Symbol(id.into()), arg]);
    Ok(format!(
        "{} == {}",
        merged.display(scene),
        rhs.display(scene)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn context() -> SemanticScene {
        let tensor = Value::Tensor {
            rank: [0, 2],
            symmetric: true,
            components: None,
            expression: None,
        };
        let field = |expression: &str| Value::Field {
            variables: vec!["x".into(), "y".into()],
            expression: expression.into(),
            parameters: BTreeMap::new(),
        };
        let entities = [
            ("g", tensor.clone()),
            ("h", tensor.clone()),
            ("R", tensor),
            (
                "scalar",
                Value::Symbolic {
                    expression: "trace(g,R)".into(),
                    rank: [0, 0],
                },
            ),
            ("nabla", Value::Connection { metric: "g".into() }),
            ("other", Value::Connection { metric: "h".into() }),
            ("potential", field("x^2+y^2")),
            ("density", field("1+x^2")),
        ];
        SemanticScene {
            dsl_version: "0.2".into(),
            name: "tensor".into(),
            seed: 0,
            theme: "midnight_oklch".into(),
            aspect: [16, 9],
            equations: BTreeMap::new(),
            beats: vec![],
            world: entities
                .into_iter()
                .map(|(name, value)| {
                    (
                        name.into(),
                        Entity {
                            value,
                            role: "operator".into(),
                        },
                    )
                })
                .collect(),
        }
    }
    #[test]
    fn contracted_product_identity_uses_the_actual_connection_metric() {
        let scene = context();
        let df = "grad(@scalar) == 0";
        assert!(equivalent(df, "div(@nabla, @scalar * @g) == 0", &scene));
        assert!(!equivalent(df, "div(@nabla, @scalar * @h) == 0", &scene));
        assert!(!equivalent(df, "div(@other, @scalar * @g) == 0", &scene));
    }
    #[test]
    fn factorization_accepts_constants_and_rejects_fields_as_constants() {
        let scene = context();
        let old = "div(@nabla,@R) - (1/2) * div(@nabla,@scalar*@g) == 0";
        let at = lex("test").unwrap().remove(0);
        let merged = factor_connection(old, "nabla", &at, &scene).unwrap();
        assert!(equivalent(old, &merged, &scene));
        let varying = old.replace("(1/2)", "@potential");
        assert!(factor_connection(&varying, "nabla", &at, &scene).is_err());
    }
    #[test]
    fn field_equality_records_failed_sample_and_does_not_become_an_identity() {
        let mut scene = context();
        let at = lex("poisson").unwrap().remove(0);
        let conflict = validate(
            "poisson",
            "laplacian(@potential) == @density",
            &at,
            &mut scene,
            None,
            false,
        )
        .unwrap_err();
        assert_eq!(conflict.code, "E_FIELD_CONTRADICTION");
        assert!(conflict.message.contains("4.00000000 vs 1.00000000"));
        assert!(!scene.world.contains_key("!assumption:equation:poisson"));
        assert!(validate(
            "not_equal",
            "grad(@potential) != grad(@potential)",
            &at,
            &mut scene,
            None,
            false
        )
        .is_err());
        assert!(validate(
            "bad_rank",
            "div(@nabla,@R) == @R",
            &at,
            &mut scene,
            None,
            false
        )
        .is_err());
    }
    #[test]
    fn numeric_trace_and_components_validate_type_and_value() {
        let mut scene = context();
        for (name, values) in [
            ("g", vec![vec![-1., 0.], vec![0., 1.]]),
            ("R", vec![vec![3., 1.], vec![1., 2.]]),
        ] {
            scene.world.get_mut(name).unwrap().value = Value::Tensor {
                rank: [0, 2],
                symmetric: true,
                components: Some(values),
                expression: None,
            };
        }
        let at = lex("trace_check").unwrap().remove(0);
        assert!(validate("trace", "trace(@g, @R) == -1", &at, &mut scene, None, false).is_ok());
        assert!(validate("wrong", "trace(@g, @R) == 5", &at, &mut scene, None, false).is_err());
        assert!(validate(
            "component",
            "component(@R, [0, 0]) == 3",
            &at,
            &mut scene,
            None,
            false
        )
        .is_ok());
        assert!(validate(
            "bounds",
            "component(@R, [2, 2]) == 0",
            &at,
            &mut scene,
            None,
            false
        )
        .is_err());
    }

    #[test]
    fn fixed_constants_reject_false_relations_in_proof_calibration() {
        let mut scene = context();
        let at = lex("coupling").unwrap().remove(0);
        assert!(validate("a", "(1/2) == 0.5", &at, &mut scene, None, false).is_ok());
        assert!(validate("decimal", "0.1 + 0.2 == 0.3", &at, &mut scene, None, false).is_ok());
        assert!(validate("b", "(1/2) == 0.6", &at, &mut scene, None, false).is_err());
    }
}

#[cfg(test)]
mod comparison_tests {
    use crate::parse;
    fn script(formula: &str) -> String {
        format!(
            r#"dsl_version="0.2" scene "comparisons" {{
            world {{scalar a = 2 vec p = [1, 2] vec q = [-3, -6] vec r = [5, 1]}}
            beat b {{slot.formula: witness = ({formula})}}
        }}"#
        )
    }
    #[test]
    fn finite_numeric_relations_check_each_link() {
        for formula in [
            "1 < @a <= 2 == 2 != 0",
            "@a > 1 >= 1",
            "1.00000000001 ~= 1",
            "@p propto @q",
            "@q != 0",
            "true => (@a > 0 => @a >= 2)",
            "false => 1 > 2",
        ] {
            assert!(parse(&script(formula)).is_ok(), "{formula}");
        }
        for formula in [
            "1 < @a <= 1",
            "1.01 ~= 1",
            "@p propto @r",
            "@p <= @q",
            "true => 1 > 2",
            "1 => 2",
            "1 == 2",
            "2s < 3s",
        ] {
            assert!(parse(&script(formula)).is_err(), "{formula}");
        }
    }
    #[test]
    fn authored_symbolic_chain_is_explicitly_a_premise() {
        let scene = parse(&script("a_new == b_new != 0")).unwrap();
        assert!(scene.world.contains_key("!assumption:equation:witness"));
    }
}

#[cfg(test)]
mod callable_tests {
    #[test]
    fn declared_functions_are_typechecked_and_evaluated_inside_equations() {
        let script = r#"dsl_version = "0.2" scene "function" {
            world { fn f(x) = x^2 ; fn reciprocal(x) = 1 / x }
            beat demo { slot.formula: checked = (f(-2) == 4) }
        }"#;
        assert!(crate::parse(script).is_ok());
        assert!(crate::parse(&script.replace("f(-2) == 4", "f(-2) > 4")).is_err());
        assert!(crate::parse(&script.replace("f(-2) == 4", "f(1, 2) > 0")).is_err());
        assert!(crate::parse(&script.replace("f(-2) == 4", "reciprocal(0) == 0")).is_err());
        assert!(crate::parse(&script.replace("f(-2) == 4", "f(x) >= 0")).is_ok());
        assert!(crate::parse(&script.replace("f(-2) == 4", "@f(-2) == 4")).is_ok());
    }
}
