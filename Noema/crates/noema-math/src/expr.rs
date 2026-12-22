//! Small, closed expression language for compile-time curve evaluation and differentiation.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Expr {
    Number(f64),
    Symbol(String),
    Binary(char, Box<Expr>, Box<Expr>),
    Call(String, Box<Expr>),
}
impl Expr {
    fn bin(op: char, a: Self, b: Self) -> Self {
        use Expr::*;
        match (&a, &b, op) {
            (Number(x), Number(y), _) => {
                if let Ok(v) = operation(op, *x, *y) {
                    return Number(v);
                }
            }
            (_, Number(0.0), '+' | '-') | (_, Number(1.0), '*' | '/' | '^') => return a,
            (Number(0.0), _, '+') | (Number(1.0), _, '*') => return b,
            (Number(0.0), _, '*') | (_, Number(0.0), '*') => return Number(0.0),
            (_, Number(0.0), '^') => return Number(1.0),
            _ => {}
        }
        Binary(op, Box::new(a), Box::new(b))
    }
    fn call(f: &str, x: Self) -> Self {
        Self::Call(f.to_string(), Box::new(x))
    }
    pub fn derivative(&self, wrt: &str) -> Self {
        use Expr::*;
        let bin = Self::bin;
        match self {
            Number(_) => Number(0.0),
            Symbol(s) => Number(if s == wrt { 1.0 } else { 0.0 }),
            Binary(op, a, b) => {
                let (u, v) = (a.as_ref().clone(), b.as_ref().clone());
                let (du, dv) = (a.derivative(wrt), b.derivative(wrt));
                match op {
                    '+' | '-' => bin(*op, du, dv),
                    '*' => bin('+', bin('*', du, v), bin('*', u, dv)),
                    '/' => bin(
                        '/',
                        bin('-', bin('*', du, v.clone()), bin('*', u, dv)),
                        bin('^', v, Number(2.0)),
                    ),
                    '^' => {
                        if let Number(p) = v {
                            bin('*', bin('*', Number(p), bin('^', u, Number(p - 1.0))), du)
                        } else {
                            bin(
                                '*',
                                self.clone(),
                                bin(
                                    '+',
                                    bin('*', dv, Self::call("ln", u.clone())),
                                    bin('/', bin('*', v, du), u),
                                ),
                            )
                        }
                    }
                    _ => unreachable!(),
                }
            }
            Call(f, x) => {
                let u = x.as_ref().clone();
                let outer = match f.as_str() {
                    "sin" => Self::call("cos", u),
                    "cos" => bin('*', Number(-1.0), Self::call("sin", u)),
                    "tan" => bin(
                        '/',
                        Number(1.0),
                        bin('^', Self::call("cos", u), Number(2.0)),
                    ),
                    "exp" => self.clone(),
                    "ln" | "log" => bin('/', Number(1.0), u),
                    "sqrt" => bin('/', Number(0.5), self.clone()),
                    _ => unreachable!(),
                };
                bin('*', outer, x.derivative(wrt))
            }
        }
    }
    pub fn eval(&self, vars: &BTreeMap<String, f64>) -> Result<f64, String> {
        use Expr::*;
        let value = match self {
            Number(v) => *v,
            Symbol(s) => *vars.get(s).ok_or_else(|| format!("unknown symbol '{s}'"))?,
            Binary(op, a, b) => operation(*op, a.eval(vars)?, b.eval(vars)?)?,
            Call(f, x) => {
                let v = x.eval(vars)?;
                match f.as_str() {
                    "sin" => libm::sin(v),
                    "cos" => libm::cos(v),
                    "tan" => libm::tan(v),
                    "exp" => libm::exp(v),
                    "ln" | "log" => libm::log(v),
                    "sqrt" => libm::sqrt(v),
                    _ => return Err(format!("unknown function {f}")),
                }
            }
        };
        if value.is_finite() {
            Ok(value)
        } else {
            Err("non-finite expression result".into())
        }
    }
    pub fn parse(source: &str) -> Result<Self, String> {
        let chars: Vec<_> = source.chars().filter(|x| !x.is_whitespace()).collect();
        let mut p = Reader { chars, pos: 0 };
        let expr = p.expr(0)?;
        if p.pos != p.chars.len() {
            return Err("unexpected trailing expression tokens".into());
        }
        Ok(expr)
    }
}
fn operation(op: char, a: f64, b: f64) -> Result<f64, String> {
    let v = match op {
        '+' => a + b,
        '-' => a - b,
        '*' => a * b,
        '/' => a / b,
        '^' => libm::pow(a, b),
        _ => return Err("invalid operator".into()),
    };
    if v.is_finite() {
        Ok(v)
    } else {
        Err("non-finite arithmetic result".into())
    }
}
impl std::fmt::Display for Expr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Number(x) => write!(f, "{x}"),
            Self::Symbol(s) => f.write_str(s),
            Self::Binary(op, a, b) => write!(f, "({a} {op} {b})"),
            Self::Call(fun, x) => write!(f, "{fun}({x})"),
        }
    }
}
struct Reader {
    chars: Vec<char>,
    pos: usize,
}
impl Reader {
    fn peek(&self) -> char {
        *self.chars.get(self.pos).unwrap_or(&'\0')
    }
    fn expr(&mut self, min: u8) -> Result<Expr, String> {
        let c = self.peek();
        let mut lhs = match c {
            '(' => {
                self.pos += 1;
                let a = self.expr(0)?;
                self.close()?;
                a
            }
            '+' | '-' => {
                self.pos += 1;
                let v = self.expr(3)?;
                if c == '-' {
                    Expr::bin('*', Expr::Number(-1.0), v)
                } else {
                    v
                }
            }
            x if x.is_ascii_digit() || x == '.' => {
                let start = self.pos;
                while self.peek().is_ascii_digit() || self.peek() == '.' {
                    self.pos += 1;
                }
                if matches!(self.peek(), 'e' | 'E') {
                    self.pos += 1;
                    if matches!(self.peek(), '+' | '-') {
                        self.pos += 1;
                    }
                    while self.peek().is_ascii_digit() {
                        self.pos += 1;
                    }
                }
                let val: f64 = self.chars[start..self.pos]
                    .iter()
                    .collect::<String>()
                    .parse()
                    .map_err(|_| "invalid number")?;
                if !val.is_finite() {
                    return Err("non-finite number".into());
                }
                Expr::Number(val)
            }
            x if x == '@' || x == '_' || x.is_alphabetic() => {
                if x == '@' {
                    self.pos += 1;
                }
                let start = self.pos;
                while self.peek().is_alphanumeric() || self.peek() == '_' {
                    self.pos += 1;
                }
                if self.pos == start {
                    return Err("expected a symbol".into());
                }
                let s: String = self.chars[start..self.pos].iter().collect();
                if self.peek() == '(' {
                    if !["sin", "cos", "tan", "exp", "ln", "log", "sqrt"].contains(&s.as_str()) {
                        return Err(format!("unknown function {s}"));
                    }
                    self.pos += 1;
                    let x = self.expr(0)?;
                    self.close()?;
                    Expr::call(&s, x)
                } else {
                    Expr::Symbol(s)
                }
            }
            _ => return Err("expected a mathematical expression".into()),
        };
        loop {
            let op = self.peek();
            let (l, r) = match op {
                '+' | '-' => (1, 2),
                '*' | '/' => (2, 3),
                '^' => (4, 4),
                _ => break,
            };
            if l < min {
                break;
            }
            self.pos += 1;
            let rhs = self.expr(r)?;
            // Unlike derivative simplification, parsing must keep the domain
            // of a discarded factor or base (e.g. 0 * (1 / x)).
            lhs = match (&lhs, &rhs, op) {
                (Expr::Number(0.), _, '*') | (_, Expr::Number(0.), '*' | '^') => {
                    Expr::Binary(op, Box::new(lhs), Box::new(rhs))
                }
                _ => Expr::bin(op, lhs, rhs),
            };
        }
        Ok(lhs)
    }
    fn close(&mut self) -> Result<(), String> {
        if self.peek() != ')' {
            return Err("expected ')'".into());
        }
        self.pos += 1;
        Ok(())
    }
}
