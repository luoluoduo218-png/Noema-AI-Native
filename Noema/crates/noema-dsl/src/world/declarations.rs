use crate::token::{split, Input, Token};
use noema_ir::{Entity, Result, SemanticScene, Value};
use noema_math::Expr;
use std::collections::BTreeMap;

pub fn display(scene: &mut SemanticScene, id: &str, notation: &str, p: &Input) -> Result<()> {
    // Restrict labels to the math notation accepted by the renderer. A label
    // cannot introduce formatting directives, code, or a new source statement.
    let label =
        p.ts.windows(2)
            .find(|pair| pair[0].text == "as")
            .map(|pair| &pair[1]);
    let issue = |code: &str, message: String| {
        let mut d = label.map_or_else(|| p.err(&message), |t| t.err(code, &message));
        d.code = code.into();
        d.metrics.insert("entity".into(), id.into());
        d
    };
    if notation.trim().is_empty() || notation.chars().count() > 100 || notation.len() > 256 {
        return Err(issue(
            "E_ALIAS_LENGTH",
            "Display labels need 1–100 characters and at most 256 UTF-8 bytes.".into(),
        ));
    }
    if let Some(c) = notation.chars().find(|&c| !noema_ir::alias_character(c)) {
        let relation = "=<>!≤≥≠".contains(c);
        let mut d=issue(if relation {"E_ALIAS_RELATION"}else{"E_ALIAS_CHARACTER"},
            format!("Display label for @{id} cannot contain '{c}'. Use a math fragment in as and put relations in a formula slot."));
        d.metrics
            .insert("invalid_token".into(), c.to_string().into());
        if let Some((_, rhs)) = notation.split_once('=') {
            let rhs = rhs.trim();
            if !rhs.is_empty() && rhs.chars().all(noema_ir::alias_character) {
                d.suggestions.push(format!(
                    "Use as \"{rhs}\". Numeric readouts supply the equals sign."
                ));
                if let Some(t) = label {
                    d.metrics.insert("edit".into(),serde_json::json!({"start_byte":t.start,"end_byte":t.end,"replace":format!("\"{rhs}\"")}));
                }
            }
        }
        if d.suggestions.is_empty() {
            d.suggestions.push(format!(
                "Replace the alias with as \"{id}\" or remove the alias."
            ));
        }
        return Err(d);
    }
    let mut depth = 0;
    for c in notation.chars() {
        if c == '(' {
            depth += 1;
        } else if c == ')' {
            if depth == 0 {
                return Err(p.err("unbalanced parentheses in display notation"));
            }
            depth -= 1;
        }
    }
    if depth != 0 {
        return Err(p.err("unbalanced parentheses in display notation"));
    }
    scene.world.insert(
        format!("!display:{id}"),
        Entity {
            value: Value::Expression(notation.into()),
            role: "display".into(),
        },
    );
    Ok(())
}

pub fn uses_symbolic(tokens: &[Token], scene: &SemanticScene) -> bool {
    tokens.iter().any(|token| {
        scene
            .world
            .contains_key(&format!("!symbolic:{}", token.text))
            || token
                .group
                .as_ref()
                .is_some_and(|tokens| uses_symbolic(tokens, scene))
    })
}

pub fn symbolic_marker(scene: &mut SemanticScene, id: &str, explicitly_symbolic: bool) {
    if explicitly_symbolic {
        scene.world.insert(
            format!("!symbolic:{id}"),
            Entity {
                value: Value::Expression(id.into()),
                role: "symbolic".into(),
            },
        );
    }
}

const EXPRESSION_BYTES: usize = 65_536;

fn append(output: &mut String, text: &str) -> std::result::Result<(), &'static str> {
    if output.len().saturating_add(text.len()) > EXPRESSION_BYTES {
        return Err("expanded function expression is too large");
    }
    output.push_str(text);
    Ok(())
}

fn emit_body(
    expression: &Expr,
    arguments: &BTreeMap<&str, String>,
    parameters: &BTreeMap<String, f64>,
    scene: &SemanticScene,
    locals: &[String],
    output: &mut String,
) -> std::result::Result<(), &'static str> {
    match expression {
        Expr::Number(value) => append(output, &value.to_string())?,
        Expr::Symbol(name) => {
            append(output, "(")?;
            if let Some(argument) = arguments.get(name.as_str()) {
                append(output, argument)?;
            } else if let Some(value) = parameters.get(name) {
                if matches!(
                    scene.world.get(name).map(|entity| &entity.value),
                    Some(Value::Parameter(_))
                ) {
                    if locals.contains(name) {
                        return Err("a local coordinate shadows a parameter captured by the called function");
                    }
                    append(output, name)?;
                } else {
                    append(output, &value.to_string())?;
                }
            } else {
                return Err("uncaptured parameter in function");
            }
            append(output, ")")?;
        }
        Expr::Binary(operator, a, b) => {
            append(output, "(")?;
            emit_body(a, arguments, parameters, scene, locals, output)?;
            append(output, &operator.to_string())?;
            emit_body(b, arguments, parameters, scene, locals, output)?;
            append(output, ")")?;
        }
        Expr::Call(function, argument) => {
            append(output, function)?;
            append(output, "(")?;
            emit_body(argument, arguments, parameters, scene, locals, output)?;
            append(output, ")")?;
        }
    }
    Ok(())
}

fn emit_tokens(
    tokens: &[Token],
    scene: &SemanticScene,
    locals: &[String],
    result: &mut String,
) -> Result<()> {
    let mut index = 0;
    while let Some(token) = tokens.get(index) {
        let name_index = index + usize::from(token.text == "@");
        let callee = tokens
            .get(name_index)
            .and_then(|t| scene.world.get(&t.text));
        let group = tokens.get(name_index + 1).filter(|t| t.text == "(");
        let wrap = |message: &'static str| token.err("E_FUNCTION", message);
        if let (
            Some(Entity {
                value:
                    Value::Field {
                        variables,
                        expression,
                        parameters,
                    },
                ..
            }),
            Some(group),
        ) = (callee, group)
        {
            let args = split(group.children("(")?).collect::<Vec<_>>();
            if args.len() != variables.len() {
                return Err(token.err(
                    "E_FUNCTION",
                    format!(
                        "'{}' expects {} coordinate arguments",
                        tokens[name_index].text,
                        variables.len()
                    ),
                ));
            }
            let arguments = variables
                .iter()
                .zip(args)
                .map(|(coordinate, tokens)| {
                    Ok((
                        coordinate.as_str(),
                        expression_with_locals(tokens, scene, locals)?,
                    ))
                })
                .collect::<Result<BTreeMap<_, _>>>()?;
            let expression =
                Expr::parse(expression).map_err(|message| token.err("E_FUNCTION", message))?;
            append(result, "(").map_err(wrap)?;
            emit_body(&expression, &arguments, parameters, scene, locals, result).map_err(wrap)?;
            append(result, ")").map_err(wrap)?;
            index = name_index + 2;
            continue;
        }
        if token.unit.is_some() {
            return Err(token.err("E_UNIT", "expected a dimensionless scalar expression"));
        }
        if token.text == "@" {
            if let Some(next) = tokens.get(name_index) {
                if matches!(
                    callee.map(|entity| &entity.value),
                    Some(Value::Scalar(_) | Value::Parameter(_))
                ) {
                    if locals.contains(&next.text) {
                        return Err(wrap(
                            "a local coordinate shadows the explicitly referenced world value",
                        ));
                    }
                    index = name_index;
                    continue;
                }
            }
        }
        append(result, &token.text).map_err(wrap)?;
        if let Some(group) = &token.group {
            emit_tokens(group, scene, locals, result)?;
            let close = match token.text.as_str() {
                "(" => ")",
                "[" => "]",
                "{" => "}",
                _ => return Err(wrap("unknown expression delimiter")),
            };
            append(result, close).map_err(wrap)?;
        }
        index += 1;
    }
    Ok(())
}

pub fn expression_text(tokens: &[Token], scene: &SemanticScene) -> Result<String> {
    expression_with_locals(tokens, scene, &[])
}

pub fn expression_with_locals(
    tokens: &[Token],
    scene: &SemanticScene,
    locals: &[String],
) -> Result<String> {
    let mut result = String::new();
    emit_tokens(tokens, scene, locals, &mut result)?;
    Ok(result)
}
