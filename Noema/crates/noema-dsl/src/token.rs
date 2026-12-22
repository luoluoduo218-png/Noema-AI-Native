use noema_ir::{Diagnostic, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Seconds,
    Degrees,
    Percent,
    Vu,
}
impl Unit {
    pub fn spelling(self) -> &'static str {
        match self {
            Self::Seconds => "s",
            Self::Degrees => "deg",
            Self::Percent => "%",
            Self::Vu => "vu",
        }
    }
}
#[derive(Clone, Debug)]
pub struct Token {
    pub text: String,
    pub group: Option<Vec<Token>>,
    pub line: usize,
    pub col: usize,
    pub start: usize,
    pub end: usize,
    pub unit: Option<Unit>,
}
impl Token {
    pub fn children(&self, open: &str) -> Result<&[Token]> {
        if self.text == open {
            if let Some(c) = &self.group {
                return Ok(c);
            }
        }
        Err(self.err("E_SYNTAX", format!("expected '{open}'")))
    }
    pub fn err(&self, code: &str, msg: impl Into<String>) -> Diagnostic {
        let mut d = Diagnostic::error(code, "Layer0_DSL", msg);
        d.line = Some(self.line);
        d.col = Some(self.col);
        d
    }
}
pub fn lex(s: &str) -> Result<Vec<Token>> {
    let mut stack: Vec<(Token, Vec<Token>)> = Vec::new();
    let (mut line, mut col, mut i) = (1, 1, 0);
    let mut out = Vec::new();
    while i < s.len() {
        let rest = &s[i..];
        let c = rest.chars().next().unwrap();
        let token = Token {
            text: String::new(),
            group: None,
            line,
            col,
            start: i,
            end: i,
            unit: None,
        };
        let mut advance = |text: &str| {
            for ch in text.chars() {
                if ch == '\n' {
                    line += 1;
                    col = 1;
                } else {
                    col += 1;
                }
            }
            i += text.len();
        };
        if c.is_whitespace() {
            advance(&rest[..c.len_utf8()]);
            continue;
        }
        if rest.starts_with("//") {
            let n = rest.find('\n').unwrap_or(rest.len());
            advance(&rest[..n]);
            continue;
        }
        let len = if c == '"' {
            let mut escaped = false;
            let mut end = None;
            for (n, ch) in rest.char_indices().skip(1) {
                if !escaped && ch == '"' {
                    end = Some(n + 1);
                    break;
                }
                if ch == '\n' {
                    break;
                }
                escaped = !escaped && ch == '\\';
            }
            end.ok_or_else(|| token.err("E_SYNTAX", "unterminated string"))?
        } else if c.is_ascii_digit()
            || (c == '.' && rest.as_bytes().get(1).is_some_and(u8::is_ascii_digit))
        {
            let bytes = rest.as_bytes();
            let mut n = 0;
            while n < bytes.len() && (bytes[n].is_ascii_digit() || bytes[n] == b'.') {
                n += 1;
            }
            if matches!(bytes.get(n), Some(b'e' | b'E')) {
                n += 1;
                if matches!(bytes.get(n), Some(b'+' | b'-')) {
                    n += 1;
                }
                while n < bytes.len() && bytes[n].is_ascii_digit() {
                    n += 1;
                }
            }
            n
        } else if c == '_' || c.is_alphabetic() {
            rest.find(|x: char| !(x == '_' || x.is_alphanumeric()))
                .unwrap_or(rest.len())
        } else if ["==", "!=", "->", "<=", ">=", "~=", "=>"]
            .iter()
            .any(|operator| rest.starts_with(operator))
        {
            2
        } else if "{}()[]@.,:;=%+-*/^<>".contains(c) {
            c.len_utf8()
        } else {
            return Err(token.err("E_SYNTAX", format!("unexpected character '{c}'")));
        };
        let spelling = &rest[..len];
        let suffix = &rest[len..];
        let unit = if spelling.parse::<f64>().is_ok() {
            [Unit::Degrees, Unit::Vu, Unit::Seconds, Unit::Percent]
                .into_iter()
                .find(|&unit| {
                    suffix.strip_prefix(unit.spelling()).is_some_and(|after| {
                        unit == Unit::Percent
                            || after
                                .chars()
                                .next()
                                .is_none_or(|c| !c.is_alphanumeric() && c != '_')
                    })
                })
        } else {
            None
        };
        advance(&rest[..len + unit.map_or(0, |u| u.spelling().len())]);
        let t = Token {
            text: spelling.to_string(),
            end: i,
            unit,
            ..token
        };
        if matches!(spelling, "(" | "[" | "{") {
            if stack.len() >= 128 {
                return Err(t.err("E_SYNTAX", "delimiter nesting exceeds 128"));
            }
            stack.push((t, std::mem::take(&mut out)));
        } else if matches!(spelling, ")" | "]" | "}") {
            let (mut open, mut parent) = stack
                .pop()
                .ok_or_else(|| t.err("E_SYNTAX", "unmatched closing delimiter"))?;
            if !matches!(
                (open.text.as_str(), spelling),
                ("(", ")") | ("[", "]") | ("{", "}")
            ) {
                return Err(t.err("E_SYNTAX", "mismatched closing delimiter"));
            }
            open.end = t.end;
            open.group = Some(std::mem::take(&mut out));
            parent.push(open);
            out = parent;
        } else {
            out.push(t);
        }
    }
    if let Some((t, _)) = stack.last() {
        return Err(t.err("E_SYNTAX", "unclosed delimiter"));
    }
    Ok(out)
}

pub struct Input<'a> {
    pub ts: &'a [Token],
    pub pos: usize,
}
impl<'a> Input<'a> {
    pub fn new(ts: &'a [Token]) -> Self {
        Self { ts, pos: 0 }
    }
    pub fn peek(&self) -> &str {
        self.ts.get(self.pos).map_or("", |t| t.text.as_str())
    }
    pub fn err(&self, msg: impl Into<String>) -> Diagnostic {
        if let Some(t) = self.ts.get(self.pos).or(self.ts.last()) {
            t.err("E_SYNTAX", msg)
        } else {
            Diagnostic::error("E_SYNTAX", "Layer0_DSL", msg)
        }
    }
    pub fn next(&mut self) -> Result<&'a Token> {
        let t = self
            .ts
            .get(self.pos)
            .ok_or_else(|| self.err("unexpected end of input"))?;
        self.pos += 1;
        Ok(t)
    }
    pub fn eat(&mut self, s: &str) -> bool {
        if self.peek() == s {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    pub fn expect(&mut self, s: &str) -> Result<&'a Token> {
        let t = self.next()?;
        if t.text == s {
            Ok(t)
        } else {
            Err(t.err("E_SYNTAX", format!("expected '{s}', found '{}'", t.text)))
        }
    }
    pub fn group(&mut self, s: &str) -> Result<&'a [Token]> {
        self.expect(s)?.children(s)
    }
    pub fn id(&mut self) -> Result<String> {
        let t = self.next()?;
        if t.text
            .chars()
            .next()
            .is_some_and(|c| c == '_' || c.is_alphabetic())
        {
            Ok(t.text.clone())
        } else {
            Err(t.err("E_SYNTAX", "expected identifier"))
        }
    }
    /// Accept attached typed literals and the legacy spaced unit syntax.
    pub fn quantity(&mut self, unit: Unit, optional: bool) -> Result<f64> {
        let sign = if self.eat("-") {
            -1.
        } else {
            self.eat("+");
            1.
        };
        let token = self.next()?;
        let n = token
            .text
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or_else(|| token.err("E_UNIT", "expected a finite numeric quantity"))?;
        match token.unit {
            Some(actual) if actual == unit => {}
            None if self.eat(unit.spelling()) || optional => {}
            _ => return Err(token.err("E_UNIT", format!("expected unit '{}'", unit.spelling()))),
        }
        Ok(sign * n)
    }
    pub fn string(&mut self) -> Result<String> {
        let t = self.next()?;
        serde_json::from_str(&t.text).map_err(|_| t.err("E_SYNTAX", "expected a quoted string"))
    }
    pub fn finish(&self) -> Result<()> {
        if self.pos == self.ts.len() {
            Ok(())
        } else {
            Err(self.err("unexpected trailing tokens"))
        }
    }
}
pub fn split(ts: &[Token]) -> impl Iterator<Item = &[Token]> {
    ts.split(|t| t.text == ",").filter(|s| !s.is_empty())
}
pub fn source<'a>(s: &'a str, t: &[Token]) -> &'a str {
    match (t.first(), t.last()) {
        (Some(a), Some(b)) => &s[a.start..b.end],
        _ => "",
    }
}
pub fn argument(ts: &[Token]) -> Result<(&str, &[Token])> {
    if ts.len() < 3 || ts[1].text != ":" {
        return Err(Input::new(ts).err("expected name: value"));
    }
    Ok((&ts[0].text, &ts[2..]))
}
pub fn only_id(ts: &[Token]) -> Result<String> {
    let mut p = Input::new(ts);
    p.eat("@");
    let name = p.id()?;
    p.finish()?;
    Ok(name)
}
