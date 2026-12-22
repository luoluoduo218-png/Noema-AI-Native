//! Noema's versioned, declarative authoring language.
mod cue;
mod equation;
mod symbolic;
mod token;
mod world;
use noema_ir::{Beat, CanvasCarryover, Diagnostic, Result, SemanticScene, Value};
use std::collections::{BTreeMap, BTreeSet};
use token::*;

pub const CURRENT_VERSION: &str = "0.2";
pub const TEMPLATES: [&str; 10] = [
    "full_canvas_stage",
    "split_canvas_derivation",
    "before_after_dual",
    "top_formula_bottom_visual",
    "side_by_side_matrix_geo",
    "zoom_inspector",
    "proof_ladder",
    "input_machine_output",
    "grid_gallery",
    "title_thesis_card",
];
pub use cue::MACROS;

fn header(p: &mut Input) -> Result<String> {
    p.expect("dsl_version")?;
    p.expect("=")?;
    let version = p.string()?;
    if !["0.1", CURRENT_VERSION].contains(&version.as_str()) {
        return Err(p.ts[2].err(
            "E_DSL_VERSION",
            format!("unsupported DSL version '{version}'"),
        ));
    }
    Ok(version)
}
/// Keeps source spans, comments and authored formatting intact during migration.
pub fn migrate(source: &str) -> Result<String> {
    let tree = lex(source)?;
    let mut p = Input::new(&tree);
    let version = header(&mut p)?;
    parse_tokens(source, &tree)?;
    if version == CURRENT_VERSION {
        return Ok(source.to_owned());
    }
    let tok = &tree[2];
    let mut edits = vec![(tok.start, tok.end, format!("\"{CURRENT_VERSION}\""))];
    fn rename_legacy(ts: &[Token], edits: &mut Vec<(usize, usize, String)>) {
        for (i, t) in ts.iter().enumerate() {
            if t.text == "beat" && ts.get(i + 2).is_some_and(|x| x.text == "(") {
                for arg in split(ts[i + 2].group.as_deref().unwrap()) {
                    if arg.first().is_some_and(|x| x.text == "phrase") {
                        edits.push((arg[0].start, arg[0].end, "phrasing".into()));
                    }
                }
            }
            if let Some(g) = &t.group {
                rename_legacy(g, edits);
            }
        }
    }
    rename_legacy(&tree, &mut edits);
    edits.sort_by_key(|e| e.0);
    let mut out = source.to_owned();
    for (a, b, v) in edits.into_iter().rev() {
        out.replace_range(a..b, &v);
    }
    Ok(out)
}
pub fn parse(source: &str) -> Result<SemanticScene> {
    let ts = lex(source)?;
    parse_tokens(source, &ts)
}
fn parse_tokens(s: &str, ts: &[Token]) -> Result<SemanticScene> {
    let mut p = Input::new(ts);
    let version = header(&mut p)?;
    p.eat(";");
    p.expect("scene")?;
    let name = p.string()?;
    let mut scene = SemanticScene {
        dsl_version: CURRENT_VERSION.into(),
        name,
        seed: 0,
        theme: "midnight_oklch".into(),
        aspect: [16, 9],
        world: BTreeMap::new(),
        equations: BTreeMap::new(),
        beats: Vec::new(),
    };
    if p.peek() == "(" {
        let mut seen = BTreeSet::new();
        for opt in split(p.group("(")?) {
            let (k, v) = argument(opt)?;
            let mut p = Input::new(v);
            if !seen.insert(k) {
                return Err(p.err("duplicate scene option"));
            }
            match k {
                "seed" => {
                    let seed = p.next()?;
                    if seed.unit.is_some() {
                        return Err(p.err("seed is unitless"));
                    }
                    scene.seed = seed
                        .text
                        .parse()
                        .map_err(|_| p.err("seed must be an unsigned integer"))?
                }
                "theme" => scene.theme = p.string()?,
                "aspect" => {
                    let positive = |p: &mut Input| -> Result<u32> {
                        p.next()?
                            .text
                            .parse()
                            .ok()
                            .filter(|v| *v > 0)
                            .ok_or_else(|| p.err("aspect dimensions must be positive integers"))
                    };
                    scene.aspect = [positive(&mut p)?, {
                        p.expect(":")?;
                        positive(&mut p)?
                    }];
                }
                _ => return Err(p.err(format!("unrecognized scene option '{k}'"))),
            }
            p.finish()?;
        }
    }
    let mut body = Input::new(p.group("{")?);
    p.eat(";");
    p.finish()?;
    let mut seen = BTreeSet::new();
    while !body.peek().is_empty() {
        if body.eat(";") {
            continue;
        }
        let t = body.next()?;
        match t.text.as_str() {
            "world" => world::parse_world(s, body.group("{")?, &mut scene)?,
            "beat" => {
                let id = body.id()?;
                if !seen.insert(id.clone()) {
                    return Err(t.err("E_DUPLICATE", format!("duplicate beat '{id}'")));
                }
                let b = beat(s, &mut body, &mut scene, id.clone(), &version).map_err(|mut d| {
                    d.beat_id = Some(id);
                    d
                })?;
                scene.beats.push(b);
            }
            _ => return Err(t.err("E_SYNTAX", "expected world or beat")),
        }
    }
    if scene.beats.is_empty() {
        return Err(Diagnostic::error(
            "E_EMPTY_SCENE",
            "Layer0_DSL",
            "scene requires at least one beat",
        ));
    }
    cue::validate(&scene)?;
    Ok(scene)
}
fn beat(
    s: &str,
    p: &mut Input,
    scene: &mut SemanticScene,
    id: String,
    version: &str,
) -> Result<Beat> {
    let mut b = Beat {
        id,
        template: "full_canvas_stage".into(),
        weights: vec![],
        phrasing: "Setup".into(),
        caption: String::new(),
        slots: BTreeMap::new(),
        cues: vec![],
        transition: None,
        canvas_carryover: None,
        subject: None,
    };
    if p.peek() == "(" {
        let mut seen = BTreeSet::new();
        for opt in split(p.group("(")?) {
            let (mut k, v) = argument(opt)?;
            let mut p = Input::new(v);
            if k == "phrase" && version == "0.1" {
                k = "phrasing";
            }
            if !seen.insert(k) {
                return Err(p.err("duplicate beat option"));
            }
            match k {
                "template" => {
                    b.template = p.id()?;
                    if !TEMPLATES.contains(&b.template.as_str()) {
                        return Err(p.err(format!("unknown template '{}'", b.template)));
                    }
                    if p.peek() == "(" {
                        for arg in split(p.group("(")?) {
                            let mut p = Input::new(arg);
                            let n = p.quantity(Unit::Percent, true)?;
                            if n <= 0. {
                                return Err(p.err("template weights must be positive"));
                            }
                            p.finish()?;
                            b.weights.push(n);
                        }
                    }
                }
                "phrasing" => b.phrasing = p.id()?,
                "canvas_carryover" => {
                    b.canvas_carryover = Some(match p.id()?.as_str() {
                        "exit" => CanvasCarryover::Exit,
                        "backdrop_dim" => CanvasCarryover::BackdropDim,
                        _ => return Err(p.err("canvas_carryover requires exit or backdrop_dim")),
                    });
                }
                _ => return Err(p.err(format!("unrecognized beat option '{k}'"))),
            }
            p.finish()?;
        }
    }
    let mut body = Input::new(p.group("{")?);
    let mut prev = Vec::new();
    while !body.peek().is_empty() {
        if body.eat(";") {
            continue;
        }
        match body.peek() {
            "slot" => {
                body.next()?;
                body.expect(".")?;
                let slot = body.id()?;
                body.expect(":")?;
                let items = if body.peek() == "[" {
                    split(body.group("[")?).collect::<Vec<_>>()
                } else {
                    let start = body.pos;
                    body.eat("@");
                    body.next()?;
                    if body.eat("=") {
                        if body.peek() == "rewrite" {
                            body.next()?;
                        }
                        body.next()?;
                    } else if body.peek() == "(" {
                        body.next()?;
                    }
                    vec![&body.ts[start..body.pos]]
                };
                let mut ids = Vec::new();
                for item in items {
                    let prior = if slot == "derivation" {
                        ids.last().map(String::as_str)
                    } else {
                        None
                    };
                    let id = slot_item(s, item, prior, scene)?;
                    ids.push(id);
                }
                if b.slots.insert(slot.clone(), ids).is_some() {
                    return Err(body.err(format!("duplicate slot '{slot}'")));
                }
            }
            "subject" => {
                body.next()?;
                body.expect(":")?;
                let axis = match body.id()?.as_str() {
                    "read_x" => noema_ir::ReadAxis::X,
                    "read_y" => noema_ir::ReadAxis::Y,
                    _ => return Err(body.err("subject expects read_x(@entity) or read_y(@entity)")),
                };
                let entity = only_id(body.group("(")?)?;
                if !matches!(
                    scene.world.get(&entity).map(|e| &e.value),
                    Some(
                        Value::Geometry(_)
                            | Value::Polyline(_)
                            | Value::CurveBundle(_)
                            | Value::ContourView { .. }
                            | Value::Field { .. }
                            | Value::Vector(_)
                    )
                ) {
                    return Err(body.err(format!(
                        "subject '{entity}' must be a declared plot or vector"
                    )));
                }
                if b.subject
                    .replace(noema_ir::ReadSubject { entity, axis })
                    .is_some()
                {
                    return Err(body.err("duplicate subject"));
                }
            }
            "caption" => {
                body.next()?;
                body.expect(":")?;
                b.caption = body.string()?;
            }
            "transition" => {
                body.next()?;
                body.expect(":")?;
                let id = body.id()?;
                b.transition = Some(match id.as_str() {
                    "morph_along" => {
                        let path = only_id(body.group("(")?)?;
                        if !matches!(
                            scene.world.get(&path).map(|e| &e.value),
                            Some(Value::Polyline(_))
                        ) {
                            return Err(body.err("morph_along requires a declared path"));
                        }
                        format!("morph_along(@{path})")
                    }
                    "instant" | "crossfade" | "wipe" => id,
                    _ => return Err(body.err("unknown transition type")),
                });
            }
            "use" => {
                body.next()?;
                body.expect("macro")?;
                prev = cue::macro_call(s, &mut body, scene, &mut b, &prev)?;
            }
            _ => prev = cue::one(&mut body, scene, &mut b, &prev)?,
        }
    }
    if let Some(subject) = &b.subject {
        if !b.slots.values().flatten().any(|id| id == &subject.entity) {
            return Err(body.err(format!(
                "subject '{}' must appear in a slot of this beat",
                subject.entity
            )));
        }
    }
    Ok(b)
}

fn grid_alias(id: &str, scene: &SemanticScene) -> bool {
    id == "grid_2d"
        || matches!(scene.world.get(id).map(|e|&e.value),Some(Value::Expression(src)) if src.starts_with("grid_2d("))
}
fn span_line(id: &str, scene: &mut SemanticScene) -> Result<String> {
    let Some(noema_ir::Entity {
        value: Value::Vector(v),
        ..
    }) = scene.world.get(id)
    else {
        return Err(Diagnostic::error(
            "E_TYPE",
            "Layer0_DSL",
            "span_line requires a vector",
        ));
    };
    if v.len() != 2 || v.iter().all(|c| *c == 0.) {
        return Err(Diagnostic::error(
            "E_DIMENSION",
            "Layer0_DSL",
            "span_line requires a nonzero 2D vector",
        ));
    }
    let mult = 3.0 / v[0].abs().max(v[1].abs());
    let val = Value::Polyline(vec![
        [-v[0] * mult, -v[1] * mult],
        [v[0] * mult, v[1] * mult],
    ]);
    let key = format!("span_line({id})");
    scene.world.entry(key.clone()).or_insert(noema_ir::Entity {
        value: val,
        role: "ambient".into(),
    });
    Ok(key)
}
fn slot_item(
    s: &str,
    item: &[Token],
    prior: Option<&str>,
    scene: &mut SemanticScene,
) -> Result<String> {
    if item.get(1).is_some_and(|x| x.text == "=") {
        return equation::define(s, item, prior, scene);
    }
    let mut p = Input::new(item);
    p.eat("@");
    let id = p.id()?;
    if id == "index_of" && p.peek() == "(" {
        let pointer = only_id(p.group("(")?)?;
        p.finish()?;
        if !matches!(
            scene.world.get(&pointer).map(|entity| &entity.value),
            Some(Value::Discrete(noema_ir::DiscreteRecipe::Pointer { .. }))
        ) {
            return Err(item[0].err(
                "E_TYPE",
                format!("index_of expects a declared pointer, got '{pointer}'"),
            ));
        }
        return Ok(format!("!index_of:{pointer}"));
    }
    if id == "note" {
        let args: Vec<_> = split(p.group("(")?).collect();
        p.finish()?;
        let [target, content] = args.as_slice() else {
            return Err(p.err("note expects an equation ID and text"));
        };
        let target = only_id(target)?;
        if !scene.equations.contains_key(&target) {
            return Err(p.err(format!("unknown note equation '{target}'")));
        }
        let (key, text) = argument(content)?;
        if key != "text" {
            return Err(p.err("note expects text:"));
        }
        let mut text = Input::new(text);
        let label = text.string()?;
        text.finish()?;
        if label.trim().is_empty() {
            return Err(p.err("note text must not be empty"));
        }
        return Ok(format!(
            "!note:{target}:{}",
            serde_json::to_string(&label).unwrap()
        ));
    }
    if grid_alias(&id, scene) {
        let args = if p.peek() == "(" { p.group("(")? } else { &[] };
        p.finish()?;
        if args.is_empty() {
            return Ok("grid_2d()".into());
        }
        let (kind, value) = argument(args)?;
        if kind == "warped_by" {
            let separator = value.iter().position(|token| token.text == "*");
            let (coefficient, reference) = match separator {
                Some(index) => {
                    let expression = source(s, &value[..index]);
                    let expression = noema_math::Expr::parse(expression).map_err(|e| p.err(e))?;
                    let constants = scene
                        .world
                        .iter()
                        .filter_map(|(id, binding)| {
                            if let Value::Scalar(n) = binding.value {
                                Some((id.clone(), n))
                            } else {
                                None
                            }
                        })
                        .collect();
                    let scale = expression.eval(&constants).map_err(|e| p.err(e))?;
                    if !scale.is_finite() || scale.abs() > 8. {
                        return Err(p.err("grid warp coefficient must be finite with |scale| <= 8"));
                    }
                    (scale, &value[index + 1..])
                }
                None => (1., value),
            };
            let by = only_id(reference)?;
            if !matches!(scene.world.get(&by).map(|entity| &entity.value),
                Some(Value::Field { variables, .. }) if variables.len() == 2)
            {
                return Err(p.err("warped_by requires a two-coordinate scalar field"));
            }
            let ghost = matches!(
                scene.world.get(&id).map(|entity| &entity.value),
                Some(Value::Expression(value)) if value == "grid_2d(ghost_reference: true)"
            );
            return Ok(format!(
                "grid_2d(warped_by:{coefficient}*{by};ghost:{ghost})"
            ));
        }
        let by = only_id(value)?;
        if kind != "transformed"
            || !matches!(scene.world.get(&by).map(|e|&e.value),Some(Value::Matrix(m)) if m.len()==2 && m[0].len()==2)
        {
            return Err(p.err("grid requires transformed: 2x2 matrix or warped_by: 2D field"));
        }
        return Ok(format!("grid_2d(transformed: @{by})"));
    }
    if id == "span_line" {
        let target = only_id(p.group("(")?)?;
        p.finish()?;
        return span_line(&target, scene);
    }
    p.finish()?;
    if !scene.world.contains_key(&id) && !scene.equations.contains_key(&id) {
        return Err(p.err(format!("unknown slot entity '{id}'")));
    }
    Ok(id)
}

/// Keep declarations including assertions that do not survive semantic lowering.
pub fn world_blocks(source: &str) -> Result<Vec<&str>> {
    let tree = lex(source)?;
    let body = tree
        .iter()
        .find(|t| t.text == "{" && t.group.is_some())
        .ok_or_else(|| Diagnostic::error("E_SYNTAX", "DSL", "missing scene body"))?
        .children("{")?;
    Ok(body
        .windows(2)
        .filter(|pair| pair[0].text == "world" && pair[1].text == "{")
        .map(|pair| &source[pair[1].start..pair[1].end])
        .collect())
}
