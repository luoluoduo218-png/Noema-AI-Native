use std::collections::BTreeMap;
use std::ops::Range;
use typst::syntax::{parse_math, SyntaxKind, SyntaxNode};

#[derive(Clone)]
pub struct Scope {
    pub id: String,
    pub range: Range<usize>,
}
pub struct Document {
    pub text: String,
    pub offset: usize,
    pub spans: Vec<Range<usize>>,
    pub scopes: Vec<Scope>,
}
fn scopes(node: &SyntaxNode, start: usize, out: &mut Vec<Scope>) {
    if matches!(
        node.kind(),
        SyntaxKind::MathFrac
            | SyntaxKind::MathRoot
            | SyntaxKind::MathDelimited
            | SyntaxKind::MathAttach
            | SyntaxKind::FuncCall
    ) {
        out.push(Scope {
            id: format!("ast/{start}-{}", start + node.len()),
            range: start..start + node.len(),
        });
    }
    let mut offset = start;
    for child in node.children() {
        scopes(child, offset, out);
        offset += child.len();
    }
}
fn builtin(name: &str) -> bool {
    matches!(
        name,
        "alpha"
            | "beta"
            | "gamma"
            | "delta"
            | "epsilon"
            | "zeta"
            | "eta"
            | "theta"
            | "iota"
            | "kappa"
            | "lambda"
            | "nabla"
            | "mu"
            | "nu"
            | "xi"
            | "pi"
            | "rho"
            | "sigma"
            | "tau"
            | "phi"
            | "chi"
            | "psi"
            | "omega"
            | "Gamma"
            | "Delta"
            | "Theta"
            | "Lambda"
            | "Xi"
            | "Pi"
            | "Sigma"
            | "Phi"
            | "Psi"
            | "Omega"
            | "oo"
            | "infinity"
            | "sqrt"
            | "root"
            | "frac"
            | "binom"
            | "mat"
            | "vec"
            | "abs"
            | "norm"
            | "sin"
            | "cos"
            | "tan"
            | "exp"
            | "log"
            | "ln"
            | "lim"
            | "sum"
            | "product"
            | "integral"
            | "dif"
            | "times"
            | "dot"
            | "arrow"
            | "in"
            | "hat"
            | "bold"
            | "upright"
            | "italic"
            | "bb"
            | "floor"
            | "ceil"
            | "min"
            | "max"
            | "det"
            | "cases"
            | "lr"
            | "quad"
            | "dots"
            | "mod"
    )
}
fn math_symbol(word: &str) -> String {
    // Preserve the full source entity ID for glyph anchoring while displaying
    // conventional mathematical names from spoken-variable-style identifiers.
    match word {
        "R_scalar" => return "R".into(),
        "G_const" => return "G".into(),
        "c_light" => return "c".into(),
        "newton_phi" => return "Phi".into(),
        "rho_matter" => return "rho".into(),
        "div_leak" => return "delta_(nu)".into(),
        _ => {}
    }
    if builtin(word) || word.chars().count() == 1 {
        return word.to_string();
    }
    if let Some((head, index)) = word.split_once('_') {
        if !head.is_empty() {
            let greek = match index {
                "munu" => Some("mu nu"),
                "mu" | "nu" | "alpha" | "beta" | "gamma" => Some(index),
                _ => None,
            };
            if let Some(index) = greek {
                return format!("{}_({index})", math_symbol(head));
            }
            if index.chars().all(|c| c.is_ascii_digit()) {
                return if index.is_empty() {
                    format!("{}_", math_symbol(head))
                } else {
                    format!("{}_({index})", math_symbol(head))
                };
            }
        }
    }
    if let Some(split) = word.find(|c: char| c.is_ascii_digit()) {
        let (letter, index) = word.split_at(split);
        if letter.chars().count() == 1 && index.chars().all(|c| c.is_ascii_digit()) {
            return format!("{letter}_({index})");
        }
    }
    format!("\"{word}\"")
}

/// Turn one DSL derivative-call prefix into conventional index notation.
/// Return the first unconsumed byte, leaving the operand's own mapping intact.
fn derivative(
    input: &str,
    word: &str,
    after_word: usize,
) -> Option<(&'static str, usize, Range<usize>)> {
    let rest = input[after_word..].trim_start();
    let at = input.len() - rest.len();
    let inside = rest.strip_prefix('(')?;
    match word {
        "grad" => Some(("nabla_(nu) (", at + 1, after_word - word.len()..after_word)),
        "laplacian" => Some(("nabla^2 (", at + 1, after_word - word.len()..after_word)),
        "div" => {
            let first = inside.trim_start();
            let start = input.len() - first.len();
            let id_start = usize::from(first.starts_with('@'));
            let end =
                first[id_start..].find(|c: char| c != '_' && !c.is_alphanumeric())? + id_start;
            let id = &first[id_start..end];
            if !id
                .chars()
                .next()
                .is_some_and(|c| c == '_' || c.is_alphabetic())
            {
                return None;
            }
            let after_comma = first[end..].trim_start().strip_prefix(',')?;
            Some((
                "nabla^(mu) (",
                input.len() - after_comma.len(),
                start..start + end,
            ))
        }
        _ => None,
    }
}
fn comparison(rest: &str) -> Option<&'static str> {
    Some(match rest.as_bytes().get(..2)? {
        b"==" => "=",
        b"!=" => "≠",
        b"<=" => "≤",
        b">=" => "≥",
        b"~=" => "≈",
        b"=>" => "⇒",
        _ => return None,
    })
}
fn safe_alias(input: &str) -> Result<String, String> {
    if input.trim().is_empty()
        || input.len() > 256
        || input.chars().any(|c| !noema_ir::alias_character(c))
    {
        return Err("display alias must be a nonempty Noema math fragment, up to 256 bytes".into());
    }
    Ok(render_content(input, true, &BTreeMap::new())?.0)
}
fn render_content(
    input: &str,
    math: bool,
    aliases: &BTreeMap<String, String>,
) -> Result<(String, Vec<Range<usize>>), String> {
    let mut body = String::new();
    // Map every generated UTF-8 byte to an inclusive/exclusive range in the original input.
    let mut spans = Vec::new();
    let mut append = |s: &str, r: Range<usize>| {
        body.push_str(s);
        spans.extend(std::iter::repeat_n(r, s.len()));
    };
    let mut chars = input.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        let end = start + ch.len_utf8();
        if math && (ch == '@' || ch.is_alphabetic()) {
            let word_start = if ch == '@' { end } else { start };
            while chars
                .peek()
                .is_some_and(|(_, c)| c.is_alphanumeric() || *c == '_')
            {
                chars.next();
            }
            let end = chars.peek().map_or(input.len(), |(i, _)| *i);
            let word = &input[word_start..end];
            if word.is_empty() {
                return Err("empty math entity reference".into());
            }
            if let Some(alias) = aliases.get(word) {
                // Aliases may spell a whole field, e.g. Phi(x,y). In a call,
                // use its callee name and preserve the caller's actual arguments.
                let fragment = if input[end..].trim_start().starts_with('(') {
                    alias
                        .split_once('(')
                        .map_or(alias.as_str(), |(callee, signature)| {
                            if signature.ends_with(')')
                                && !callee.trim().is_empty()
                                && callee
                                    .trim()
                                    .chars()
                                    .all(|c| c.is_alphanumeric() || c == '_')
                            {
                                callee
                            } else {
                                alias
                            }
                        })
                } else {
                    alias
                };
                append(&safe_alias(fragment)?, start..end);
                continue;
            }
            if ch != '@' {
                if word == "propto" {
                    append(" ∝ ", start..end);
                    continue;
                }
                if let Some((notation, tail, range)) = derivative(input, word, end) {
                    while chars.peek().is_some_and(|(i, _)| *i < tail) {
                        chars.next();
                    }
                    let connection = input[range.clone()].trim_start_matches('@');
                    if word == "div" {
                        if let Some(alias) = aliases.get(connection) {
                            append(&format!("({})^(mu) (", safe_alias(alias)?), range);
                            continue;
                        }
                    }
                    append(notation, range);
                    continue;
                }
            }
            append(&math_symbol(word), start..end);
        } else if let Some(symbol) = math.then(|| comparison(&input[start..])).flatten() {
            chars.next();
            append(symbol, start..end + 1);
        } else if math && ch == '*' {
            append(" dot ", start..end);
        } else if math && matches!(ch, '#' | '$' | '{' | '}' | '\\' | '`') {
            return Err(format!(
                "unsupported formula character {ch:?} at byte {start}"
            ));
        } else if !math && ch == '\n' {
            append("\\ ", start..end);
        } else if !math && !ch.is_alphanumeric() && !ch.is_whitespace() && ch.is_ascii() {
            append(&format!("\\{ch}"), start..end);
        } else {
            append(&ch.to_string(), start..end);
        }
    }
    Ok((body, spans))
}

impl Document {
    pub fn build(
        input: &str,
        size: f64,
        math: bool,
        aliases: &BTreeMap<String, String>,
    ) -> Result<Self, String> {
        if !(size.is_finite() && size > 0.) {
            return Err("font size must be positive and finite".into());
        }
        let (body, spans) = render_content(input, math, aliases)?;
        let mut list = vec![Scope {
            id: "ast/root".into(),
            range: 0..body.len(),
        }];
        if math {
            scopes(&parse_math(&body), 0, &mut list);
        }
        let mut text=format!("#set page(width:auto,height:auto,margin:0pt)\n#set text(font:\"Noto Sans CJK SC\",size:{size}pt,lang:\"zh\")\n#show math.equation: set text(font:\"New Computer Modern Math\")\n");
        // A span-indexed side table of zero-width metadata markers keeps Typst's native
        // numerator/denominator style inheritance and delimiter stretching intact.
        for scope in &list {
            text.push_str(&format!("#metadata(\"{}\")", scope.id));
        }
        if math {
            text.push_str("$ ");
        }
        let offset = text.len();
        text.push_str(&body);
        if math {
            text.push_str(" $");
        }
        Ok(Self {
            text,
            offset,
            spans,
            scopes: list,
        })
    }
    pub fn original(&self, range: Range<usize>) -> Option<[usize; 2]> {
        let start = range.start.checked_sub(self.offset)?;
        let end = range.end.checked_sub(self.offset)?.min(self.spans.len());
        if end <= start {
            return None;
        }
        Some([self.spans.get(start)?.start, self.spans.get(end - 1)?.end])
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn derivative_index_notation_typesets_and_keeps_complete_source_entities() {
        let input = "div(@nabla, @R_munu) == (1/2) * grad(@R_scalar) != 0";
        let asset = crate::layout_math(input, 36.).unwrap();
        for expected in ["@nabla", "@R_munu", "@R_scalar"] {
            assert!(
                asset
                    .parts
                    .iter()
                    .filter_map(|p| p.source)
                    .any(|[start, end]| input.get(start..end) == Some(expected)),
                "{expected}"
            );
        }
        let linked =
            crate::layout_math("@R_00 == laplacian(@newton_phi) / @c_light^2", 36.).unwrap();
        assert!(!linked.parts.is_empty());
    }
}

#[cfg(test)]
mod alias_tests {
    use std::collections::BTreeMap;
    #[test]
    fn math_aliases_and_comparisons_preserve_binding_spans_and_reject_code() {
        let input = "@potential ~= @density => 0 < @density <= 2";
        let aliases = BTreeMap::from([("potential".to_string(), "Phi(x, y)".to_string())]);
        let layout = crate::layout_math_with_aliases(input, 40., &aliases).unwrap();
        assert_ne!(layout, crate::layout_math(input, 40.).unwrap());
        assert!(layout
            .parts
            .iter()
            .filter_map(|p| p.source)
            .any(|[start, end]| input.get(start..end) == Some("@potential")));
        let called = super::Document::build("potential(2, 3)", 40., true, &aliases).unwrap();
        assert!(called.text.ends_with("$ Phi(2, 3) $"), "{}", called.text);
        let bad = BTreeMap::from([("potential".to_string(), "#read(\"file\")".to_string())]);
        assert!(crate::layout_math_with_aliases(input, 40., &bad).is_err());
        assert!(crate::layout_math("@potential propto @density", 40.).is_ok());
    }
}
