//! Small exact polynomial verifier. A monomial keeps noncommuting matrix/vector
//! factors in source order; scalar factors commute. Unknown functions are opaque.
use crate::token::*;
use noema_ir::{Result, SemanticScene, Value};
use noema_math::Expr;
use std::collections::BTreeMap;

mod tensor;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Word {
    scalars: Vec<String>,
    ordered: Vec<String>,
}
type Poly = BTreeMap<Word, i128>;
fn accumulate(p: &mut Poly, w: Word, n: i128) -> Option<()> {
    let a = p.get(&w).copied().unwrap_or(0).checked_add(n)?;
    if a == 0 {
        p.remove(&w);
    } else {
        p.insert(w, a);
    }
    Some(())
}
fn multiply(x: &Poly, y: &Poly) -> Option<Poly> {
    if x.len().checked_mul(y.len())? > 4096 {
        return None;
    }
    let mut out = Poly::new();
    for (a, ca) in x {
        for (b, cb) in y {
            let mut w = a.clone();
            w.scalars.extend_from_slice(&b.scalars);
            w.scalars.sort();
            w.ordered.extend_from_slice(&b.ordered);
            if w.ordered.len() + w.scalars.len() > 256 {
                return None;
            }
            accumulate(&mut out, w, ca.checked_mul(*cb)?)?;
        }
    }
    Some(out)
}
fn polynomial(e: &Expr, scene: &SemanticScene) -> Option<Poly> {
    let unit = || BTreeMap::from([(Word::default(), 1)]);
    match e {
        Expr::Number(x) if x.fract() == 0.0 && x.abs() <= 9_007_199_254_740_991.0 => {
            let mut p = Poly::new();
            accumulate(&mut p, Word::default(), *x as i128)?;
            Some(p)
        }
        Expr::Symbol(s) if s == "I" => Some(unit()),
        Expr::Symbol(s) => {
            let scalar = match scene.world.get(s).map(|v| &v.value) {
                Some(Value::Matrix(_) | Value::Vector(_)) => false,
                Some(Value::Scalar(_)) => true,
                _ => !matches!(s.as_str(), "v" | "u" | "w") && !s.starts_with(char::is_uppercase),
            };
            let mut w = Word::default();
            if scalar {
                w.scalars.push(s.clone());
            } else {
                w.ordered.push(s.clone());
            }
            Some(BTreeMap::from([(w, 1)]))
        }
        Expr::Binary(op, a, b) => {
            let mut x = polynomial(a, scene)?;
            if *op == '^' {
                let Expr::Number(n) = b.as_ref() else {
                    return None;
                };
                if n.fract() != 0.0 || !(0.0..=16.0).contains(n) {
                    return None;
                }
                let mut out = unit();
                for _ in 0..(*n as usize) {
                    out = multiply(&out, &x)?;
                }
                return Some(out);
            }
            let y = polynomial(b, scene)?;
            match op {
                '+' | '-' => {
                    for (w, c) in y {
                        accumulate(&mut x, w, if *op == '-' { c.checked_neg()? } else { c })?;
                    }
                    Some(x)
                }
                '*' => multiply(&x, &y),
                _ => None,
            }
        }
        Expr::Call(_, _) => Some(BTreeMap::from([(
            Word {
                scalars: vec![e.to_string()],
                ordered: vec![],
            },
            1,
        )])),
        _ => None,
    }
}
fn sides(formula: &str) -> Option<(&str, &str)> {
    let (l, r) = formula.split_once("==")?;
    if l.trim().is_empty() || r.trim().is_empty() || r.contains("==") {
        None
    } else {
        Some((l.trim(), r.trim()))
    }
}
fn residual(formula: &str, scene: &SemanticScene) -> Option<Poly> {
    let (l, r) = sides(formula)?;
    let l = Expr::parse(l).ok()?;
    let r = Expr::parse(r).ok()?;
    let mut p = polynomial(&l, scene)?;
    for (w, c) in polynomial(&r, scene)? {
        accumulate(&mut p, w, c.checked_neg()?)?;
    }
    Some(p)
}
fn equivalent(a: &str, b: &str, scene: &SemanticScene) -> bool {
    if tensor::involved(a, scene) || tensor::involved(b, scene) {
        return tensor::equivalent(a, b, scene);
    }
    if a == b {
        return true;
    }
    let (Some(x), Some(y)) = (residual(a, scene), residual(b, scene)) else {
        return false;
    };
    x == y
        || (x.len() == y.len()
            && x.iter()
                .all(|(k, c)| y.get(k).and_then(|n| n.checked_neg()) == Some(*c)))
}
fn formula(s: &str, mut ts: &[Token]) -> String {
    while ts.len() == 1 && ts[0].text == "(" {
        ts = ts[0].group.as_deref().unwrap();
    }
    source(s, ts).trim().to_string()
}
pub fn define(
    s: &str,
    ts: &[Token],
    prior: Option<&str>,
    scene: &mut SemanticScene,
) -> Result<String> {
    let mut p = Input::new(ts);
    let name = p.id()?;
    p.expect("=")?;
    if scene.equations.contains_key(&name) || scene.world.contains_key(&name) {
        return Err(ts[0].err("E_DUPLICATE", format!("'{name}' already declared")));
    }
    let rewritten = p.eat("rewrite");
    let target = if rewritten {
        let args: Vec<_> = split(p.group("(")?).collect();
        p.finish()?;
        if args.len() != 2 {
            return Err(p.err("rewrite expects equation and operation or target"));
        }
        let previous = only_id(args[0])?;
        let old = scene
            .equations
            .get(&previous)
            .ok_or_else(|| p.err(format!("unknown equation '{previous}'")))?;
        let (arg, v) = argument(args[1])?;
        let verify = |goal: String| {
            if equivalent(old, &goal, scene) {
                Ok(goal)
            } else {
                Err(ts[0].err(
                    "E_REWRITE_UNVERIFIED",
                    format!("cannot prove rewrite from '{previous}' to '{goal}'"),
                ))
            }
        };
        if arg == "to" {
            verify(formula(s, v))?
        } else {
            if arg != "op" {
                return Err(p.err("expected op: or to:"));
            }
            let mut op = Input::new(v);
            let kind = op.id()?;
            let operands: Vec<_> = split(op.group("(")?).collect();
            op.finish()?;
            let (l, r) = sides(old).ok_or_else(|| p.err("rewrite source must be an equality"))?;
            match kind.as_str() {
                "move_term" => {
                    if operands.len() != 2 {
                        return Err(p.err("move_term expects term and destination"));
                    }
                    let term = formula(s, operands[0]);
                    let (k, v) = argument(operands[1])?;
                    let dest = only_id(v)?;
                    if k != "to" || !matches!(dest.as_str(), "lhs" | "rhs") {
                        return Err(p.err("destination must be lhs or rhs"));
                    }
                    let sub = |side: &str| {
                        if side.split_whitespace().collect::<String>()
                            == term.split_whitespace().collect::<String>()
                        {
                            "0".into()
                        } else {
                            format!("({side}) - ({term})")
                        }
                    };
                    // Moving a term subtracts it from both sides. Destination specifies the origin to simplify.
                    let origin = if dest == "lhs" { r } else { l };
                    if !origin
                        .split_whitespace()
                        .collect::<String>()
                        .contains(&term.split_whitespace().collect::<String>())
                    {
                        return Err(p.err("term absent from source side"));
                    }
                    let moved = format!("{} == {}", sub(l), sub(r));
                    if tensor::involved(old, scene) {
                        verify(moved)?
                    } else {
                        moved
                    }
                }
                "factor_out"
                    if operands.len() == 1 && operands[0].get(1).is_none_or(|t| t.text != ":") =>
                {
                    let id = only_id(operands[0])?;
                    if matches!(
                        scene.world.get(&id).map(|e| &e.value),
                        Some(Value::Connection { .. })
                    ) {
                        verify(tensor::factor_connection(old, &id, &ts[0], scene)?)?
                    } else {
                        let render = |e: &Expr| {
                            let mut result = format!("{e}");
                            // Restore semantic markers from the authored equation.
                            let mut out = String::new();
                            let mut buf = String::new();
                            let flush = |buf: &mut String, out: &mut String| {
                                if !buf.is_empty() {
                                    if old.contains(&format!("@{buf}")) {
                                        out.push('@');
                                    }
                                    out.push_str(buf);
                                    buf.clear();
                                }
                            };
                            for c in result.drain(..) {
                                if c == '_' || c.is_alphanumeric() {
                                    buf.push(c);
                                } else {
                                    flush(&mut buf, &mut out);
                                    out.push(c);
                                }
                            }
                            flush(&mut buf, &mut out);
                            Ok::<String, noema_ir::Diagnostic>(out)
                        };
                        fn divide_right(e: &Expr, id: &str) -> Option<Expr> {
                            match e {
                                Expr::Symbol(s) if s == id => Some(Expr::Number(1.)),
                                Expr::Binary('*', a, b) if matches!(b.as_ref(),Expr::Symbol(s) if s==id) => {
                                    Some(*a.clone())
                                }
                                _ => None,
                            }
                        }
                        let left = Expr::parse(l).map_err(|m| p.err(m))?;
                        let Expr::Binary(op @ ('+' | '-'), a, b) = left else {
                            return Err(p.err("factor_out needs a sum of multiples"));
                        };
                        let a = divide_right(&a, &id)
                            .ok_or_else(|| p.err("term missing common right factor"))?;
                        let b = divide_right(&b, &id)
                            .ok_or_else(|| p.err("term missing common right factor"))?;
                        let has_matrix = |e: &Expr| {
                            polynomial(e, scene)
                                .is_some_and(|q| q.keys().any(|w| !w.ordered.is_empty()))
                        };
                        let (am, bm) = (has_matrix(&a), has_matrix(&b));
                        let (mut lhs, mut rhs) = (render(&a)?, render(&b)?);
                        if am && !bm {
                            rhs.push_str(" * I");
                        }
                        if bm && !am {
                            lhs.push_str(" * I");
                        }
                        verify(format!("({lhs} {op} {rhs}) * @{id} == {r}"))?
                    }
                }
                "cancel" | "factor_out" => {
                    let target = operands
                        .last()
                        .ok_or_else(|| p.err("explicit target equation required"))?;
                    let (k, t) = argument(target)?;
                    if k != "to" {
                        return Err(p.err("expected to: target equation"));
                    }
                    verify(formula(s, t))?
                }
                "substitute"
                    if operands.len() == 1
                        && operands[0].iter().any(|token| token.text == "->") =>
                {
                    let [from, to] = operands[0]
                        .split(|token| token.text == "->")
                        .collect::<Vec<_>>()[..]
                    else {
                        return Err(p.err("substitute expects one source and one target around ->"));
                    };
                    verify(tensor::substitute(old, from, to, &ts[0], scene)?)?
                }
                "substitute" => {
                    if operands.len() != 2 {
                        return Err(p.err("substitute expects variable and a defining equation"));
                    }
                    let var = only_id(operands[0])?;
                    let (k, v) = argument(operands[1])?;
                    if k != "using" {
                        return Err(p.err("expected using: defining equation"));
                    }
                    let id = only_id(v)?;
                    let def = scene
                        .equations
                        .get(&id)
                        .and_then(|e| sides(e))
                        .ok_or_else(|| p.err("missing defining equation"))?;
                    if def.0.trim_start_matches('@') != var {
                        return Err(p.err("definition must bind the requested variable"));
                    }
                    let toks = lex(old)?;
                    fn replace(s: &str, ts: &[Token], var: &str, with: &str) -> String {
                        let mut ranges = Vec::new();
                        fn walk(ts: &[Token], var: &str, ranges: &mut Vec<(usize, usize)>) {
                            for (i, t) in ts.iter().enumerate() {
                                if let Some(g) = &t.group {
                                    walk(g, var, ranges);
                                } else if t.text == var {
                                    let start = if i > 0 && ts[i - 1].text == "@" {
                                        ts[i - 1].start
                                    } else {
                                        t.start
                                    };
                                    ranges.push((start, t.end));
                                }
                            }
                        }
                        walk(ts, var, &mut ranges);
                        let mut out = s.to_string();
                        for (a, b) in ranges.into_iter().rev() {
                            out.replace_range(a..b, &format!("({with})"));
                        }
                        out
                    }
                    replace(old, &toks, &var, def.1)
                }
                _ => return Err(p.err("unrecognized rewrite operator")),
            }
        }
    } else {
        fn quantity(tokens: &[Token]) -> Option<&Token> {
            tokens.iter().find_map(|t| {
                if t.unit.is_some() {
                    Some(t)
                } else {
                    t.group.as_deref().and_then(quantity)
                }
            })
        }
        if let Some(t) = quantity(&ts[p.pos..]) {
            return Err(t.err("E_UNIT", "formula coefficients are unitless"));
        }
        let goal = formula(s, &ts[p.pos..]);
        if goal.is_empty() {
            return Err(p.err("empty equation"));
        }
        goal
    };
    if !rewritten {
        check_vector_relation(&target, scene).map_err(|mut d| {
            d.line = Some(ts[0].line);
            d.col = Some(ts[0].col);
            d
        })?;
    }
    let previous = prior.and_then(|id| scene.equations.get(id)).cloned();
    let typed = tensor::involved(&target, scene)
        || tensor::has_comparisons(&target)
        || tensor::numeric_relation(&target, scene)
        || previous
            .as_ref()
            .is_some_and(|previous| tensor::involved(previous, scene));
    if typed {
        tensor::validate(
            &name,
            &target,
            &ts[0],
            scene,
            previous.as_deref(),
            rewritten,
        )?;
    } else if !rewritten {
        if let Some(previous) = previous {
            if !equivalent(&previous, &target, scene) {
                return Err(ts[0].err(
                    "E_REWRITE_UNVERIFIED",
                    "consecutive derivation steps must be algebraically equivalent",
                ));
            }
        }
    }
    scene.equations.insert(name.clone(), target);
    Ok(name)
}

// Check concrete eigen-equations independently of the subsequent algebraic rewrites.
// Symbolic definitions such as Av = λv remain available.
fn check_vector_relation(source: &str, scene: &SemanticScene) -> Result<()> {
    let Some((lhs, rhs)) = sides(source) else {
        return Ok(());
    };
    let (Ok(l), Ok(r)) = (Expr::parse(lhs), Expr::parse(rhs)) else {
        return Ok(());
    };
    let value = |name: &str| scene.world.get(name).map(|e| &e.value);
    for (a, b) in [(&l, &r), (&r, &l)] {
        let Expr::Binary('*', m, v) = a else { continue };
        let (Expr::Symbol(m), Expr::Symbol(v)) = (m.as_ref(), v.as_ref()) else {
            continue;
        };
        if !matches!(value(m), Some(Value::Matrix(_)))
            || !matches!(value(v), Some(Value::Vector(_)))
        {
            continue;
        }
        let scalar = |term: &Expr| match term {
            Expr::Number(x) => Some(*x),
            Expr::Symbol(k) => {
                if let Some(Value::Scalar(x)) = value(k) {
                    Some(*x)
                } else {
                    None
                }
            }
            _ => term
                .eval(
                    &scene
                        .world
                        .iter()
                        .filter_map(|(k, e)| {
                            if let Value::Scalar(n) = e.value {
                                Some((k.clone(), n))
                            } else {
                                None
                            }
                        })
                        .collect(),
                )
                .ok(),
        };
        let expected = match b {
            Expr::Binary('*', x, y) if matches!(y.as_ref(),Expr::Symbol(id) if id==v) => scalar(x),
            Expr::Binary('*', x, y) if matches!(x.as_ref(),Expr::Symbol(id) if id==v) => scalar(y),
            Expr::Symbol(name) if name == v => Some(1.),
            Expr::Number(0.) => Some(0.),
            _ => continue,
        };
        if let Some(expected) = expected {
            noema_ir::eigen_witness(scene, m, v, Some(expected))?.require("E_EIGENPAIR", source)?;
        }
    }
    Ok(())
}
