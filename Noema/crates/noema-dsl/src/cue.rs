use crate::token::*;
use noema_ir::{Action, Beat, Cue, Result, SemanticScene, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const MACROS: [&str; 6] = [
    "example_first",
    "invariant_tracking",
    "transform_and_compare",
    "zoom_into_term",
    "counterexample_break",
    "before_after_side_by_side",
];
fn seconds(ts: &[Token]) -> Result<f64> {
    let mut p = Input::new(ts);
    let n = p.quantity(Unit::Seconds, false)?;
    p.finish()?;
    if n.is_finite() && n >= 0.0 {
        Ok(n)
    } else {
        Err(p.err("duration must be finite and nonnegative"))
    }
}
fn refs(ts: &[Token]) -> Result<Vec<String>> {
    if ts.len() == 1 && ts[0].text == "[" {
        let mut ids = Vec::new();
        for part in split(ts[0].children("[")?) {
            ids.extend(refs(part)?);
        }
        return Ok(ids);
    }
    if ts
        .first()
        .is_some_and(|t| t.text == "span" || t.text == "span_line")
    {
        let mut p = Input::new(ts);
        p.next()?;
        let id = only_id(p.group("(")?)?;
        p.finish()?;
        Ok(vec![id])
    } else {
        Ok(vec![only_id(ts)?])
    }
}
fn make(kind: &str, targets: Vec<String>) -> Action {
    Action {
        kind: kind.into(),
        targets,
        by: None,
        stagger: None,
        callout: None,
    }
}
fn actions(kind: &str, ts: &[Token], scene: &SemanticScene) -> Result<Vec<Action>> {
    let p = Input::new(ts);
    let mut targets = Vec::new();
    let mut by = None;
    let mut stagger = None;
    let mut seen = BTreeSet::new();
    for arg in split(ts) {
        if arg.get(1).is_some_and(|t| t.text == ":") {
            let (k, v) = argument(arg)?;
            if !seen.insert(k) {
                return Err(p.err("duplicate action argument"));
            }
            match k {
                "by" => {
                    let name = only_id(v)?;
                    if !matches!(scene.world.get(&name).map(|e|&e.value),Some(Value::Matrix(m)) if m.len()==2&&m[0].len()==2)
                    {
                        return Err(p.err("transform requires a 2x2 matrix"));
                    }
                    by = Some(name);
                }
                "stagger" => stagger = Some(seconds(v)?),
                "backdrop" => {
                    if kind != "focus" || only_id(v)? != "dim" {
                        return Err(p.err("unknown backdrop"));
                    }
                }
                _ => return Err(p.err(format!("unknown action argument '{k}'"))),
            }
        } else {
            for mut id in refs(arg)? {
                if crate::grid_alias(&id, scene) {
                    id = "grid_2d".into();
                }
                if !targets.contains(&id) {
                    targets.push(id);
                }
            }
        }
    }
    if targets.is_empty() {
        return Err(p.err(format!("'{kind}' requires at least one target")));
    }
    // Equation-only symbols may be focused even when they have no numeric world binding.
    for id in &targets {
        let symbolic = scene.equations.values().any(|f| {
            f.split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|w| w == id)
        });
        if id != "grid_2d"
            && !scene.world.contains_key(id)
            && !scene.equations.contains_key(id)
            && !symbolic
        {
            return Err(p.err(format!("unknown action target '{id}'")));
        }
    }
    let action = |k: &str, ids: Vec<String>| Action {
        kind: k.into(),
        targets: ids,
        by: if k == "transform" { by.clone() } else { None },
        stagger: if k == "reveal_steps" { stagger } else { None },
        callout: None,
    };
    let transform = || {
        if by.is_some() {
            Ok(action("transform", targets.clone()))
        } else {
            Err(p.err(format!("{kind} requires by: matrix")))
        }
    };
    if kind == "invariant_tracking" {
        let transform = transform()?;
        for id in &targets {
            noema_ir::eigen_witness(scene, transform.by.as_deref().unwrap(), id, None)?
                .require("E_NOT_INVARIANT", id)?;
        }
    }
    let steps = match kind {
        "transform" => vec![transform()?],
        "focus" | "reveal_steps" => vec![action(kind, targets.clone())],
        "example_first" | "counterexample_break" => {
            if targets.len() < 2 {
                return Err(p.err(format!("{kind} requires two or more targets")));
            }
            vec![
                make("focus", vec![targets[0].clone()]),
                action("reveal_steps", targets[1..].to_vec()),
            ]
        }
        "invariant_tracking" | "transform_and_compare" => {
            vec![transform()?, make("focus", targets.clone())]
        }
        "zoom_into_term" => vec![action("focus", targets.clone())],
        "before_after_side_by_side" => vec![
            action("reveal_steps", targets.clone()),
            action("focus", targets.clone()),
        ],
        _ => return Err(p.err(format!("unknown cue action '{kind}'"))),
    };
    if by.is_some() && !steps.iter().any(|a| a.kind == "transform") {
        return Err(p.err("unexpected by: matrix"));
    }
    if stagger.is_some() && !steps.iter().any(|a| a.kind == "reveal_steps") {
        return Err(p.err("stagger requires a reveal action"));
    }
    Ok(steps)
}
fn defaults(id: String, after: Vec<String>) -> Cue {
    Cue {
        id,
        min: 0.4,
        pref: 1.2,
        max: 4.0,
        after,
        narration_span: None,
        actions: Vec::new(),
    }
}
fn parse_options(cue: &mut Cue, ts: &[Token]) -> Result<()> {
    let mut seen = BTreeSet::new();
    for option in split(ts) {
        let (k, v) = argument(option)?;
        let mut p = Input::new(v);
        if !seen.insert(k) {
            return Err(p.err("duplicate cue option"));
        }
        match k {
            "duration" => {
                p.expect("range")?;
                let args: Vec<_> = split(p.group("(")?).collect();
                if args.len() != 3 {
                    return Err(p.err("expected range(min, max, pref: preferred)"));
                }
                cue.min = seconds(args[0])?;
                cue.max = seconds(args[1])?;
                let (name, v) = argument(args[2])?;
                if name != "pref" {
                    return Err(p.err("missing preferred duration"));
                }
                cue.pref = seconds(v)?;
                if !(cue.min <= cue.pref && cue.pref <= cue.max && cue.max > 0.0) {
                    return Err(p.err("duration requires 0 <= min <= preferred <= max, max > 0"));
                }
            }
            "narration_span" => {
                if p.eat("opt") {
                    let mut inner = Input::new(p.group("(")?);
                    cue.narration_span = Some(inner.string()?);
                    inner.finish()?;
                } else {
                    cue.narration_span = Some(p.string()?);
                }
            }
            "after" => {
                cue.after.extend(refs(v)?);
                p.pos = p.ts.len();
            }
            _ => return Err(p.err(format!("unknown cue option '{k}'"))),
        }
        p.finish()?;
    }
    Ok(())
}

pub fn group(
    p: &mut Input,
    scene: &SemanticScene,
    beat: &mut Beat,
    incoming: &[String],
    sequential: bool,
) -> Result<Vec<String>> {
    let mut frontier = incoming.to_vec();
    let mut parallel = Vec::new();
    while !p.peek().is_empty() {
        if p.eat(";") {
            continue;
        }
        let parents = if sequential { &frontier[..] } else { incoming };
        let term = one(p, scene, beat, parents)?;
        if sequential {
            frontier = term;
        } else {
            parallel.extend(term);
        }
    }
    Ok(if sequential {
        frontier
    } else if parallel.is_empty() {
        incoming.to_vec()
    } else {
        parallel
    })
}

pub fn one(
    p: &mut Input,
    scene: &SemanticScene,
    beat: &mut Beat,
    parents: &[String],
) -> Result<Vec<String>> {
    let name = p.id()?;
    if name == "seq" || name == "par" {
        return group(
            &mut Input::new(p.group("{")?),
            scene,
            beat,
            parents,
            name == "seq",
        );
    }
    let mut cue = if name == "cue" {
        let id = p.id()?;
        let mut cue = defaults(id, parents.to_vec());
        if p.peek() == "(" {
            parse_options(&mut cue, p.group("(")?)?;
        }
        let mut body = Input::new(p.group("{")?);
        while !body.peek().is_empty() {
            if body.eat(";") {
                continue;
            }
            if body.eat("caption") {
                body.expect(":")?;
                if cue.actions.iter().any(|a| a.kind == "claim_caption") {
                    return Err(body.err("duplicate cue caption"));
                }
                let mut action = make("claim_caption", Vec::new());
                action.by = Some(body.string()?);
                cue.actions.push(action);
                continue;
            }
            cue.actions.extend(primitive(&mut body, scene)?);
        }
        cue
    } else if MACROS.contains(&name.as_str()) {
        let mut cue = defaults(
            format!("{}_{}_{}", beat.id, name, beat.cues.len() + 1),
            parents.to_vec(),
        );
        cue.actions = actions(&name, p.group("(")?, scene)?;
        cue
    } else {
        return Err(p.err(format!("unrecognized cue group or macro '{name}'")));
    };
    cue.after.sort();
    cue.after.dedup();
    let id = cue.id.clone();
    beat.cues.push(cue);
    Ok(vec![id])
}
pub fn validate(scene: &SemanticScene) -> Result<()> {
    let mut graph = BTreeMap::new();
    let diag = |code: &str, msg: String| noema_ir::Diagnostic::error(code, "Layer0_DSL", msg);
    for b in &scene.beats {
        for cue in &b.cues {
            if graph
                .insert(cue.id.as_str(), cue.after.as_slice())
                .is_some()
            {
                return Err(diag("E_DUPLICATE", format!("duplicate cue '{}'", cue.id)));
            }
        }
    }
    let mut indeg = BTreeMap::new();
    let mut edges: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (&id, parents) in &graph {
        indeg.insert(id, parents.len());
        for p in *parents {
            if !graph.contains_key(p.as_str()) {
                return Err(diag(
                    "E_CUE_REFERENCE",
                    format!("unknown predecessor '{p}' for cue '{id}'"),
                ));
            }
            edges.entry(p).or_default().push(id);
        }
    }
    let mut queue: Vec<_> = indeg
        .iter()
        .filter_map(|(&id, &n)| (n == 0).then_some(id))
        .collect();
    while let Some(id) = queue.pop() {
        indeg.remove(id);
        if let Some(deps) = edges.get(id) {
            for dep in deps {
                let n = indeg.get_mut(dep).unwrap();
                *n -= 1;
                if *n == 0 {
                    queue.push(dep);
                }
            }
        }
    }
    if !indeg.is_empty() {
        return Err(diag(
            "E_CUE_CYCLE",
            format!(
                "cyclic cue dependencies: {:?}",
                indeg.keys().collect::<Vec<_>>()
            ),
        ));
    }
    Ok(())
}

/// Lower semantic macro parameters into ordinary cues and named template slots.
pub fn macro_call(
    s: &str,
    p: &mut Input,
    scene: &mut SemanticScene,
    beat: &mut Beat,
    parents: &[String],
) -> Result<Vec<String>> {
    let name = p.id()?;
    let ts = p.group("(")?;
    let mut opts = BTreeMap::new();
    for arg in split(ts) {
        let (k, v) = argument(arg)?;
        if opts.insert(k, v).is_some() {
            return Err(p.err("duplicate macro argument"));
        }
    }
    let mut take = |k: &str| {
        opts.remove(k)
            .ok_or_else(|| p.err(format!("missing macro argument '{k}'")))
    };
    let mut cue = defaults(
        format!("{}_{}_{}", beat.id, name, beat.cues.len() + 1),
        parents.to_vec(),
    );
    let list = |v: &[Token]| -> Result<Vec<String>> { refs(v) };
    match name.as_str() {
        "before_after_side_by_side" => {
            let mut targets = Vec::new();
            for key in ["before", "after"] {
                let mut inp = Input::new(take(key)?);
                let mut ids = Vec::new();
                for it in split(inp.group("[")?) {
                    let id = crate::slot_item(s, it, None, scene)?;
                    if !id.starts_with("grid_2d(") && !targets.contains(&id) {
                        targets.push(id.clone());
                    }
                    ids.push(id);
                }
                inp.finish()?;
                if beat.slots.insert(key.into(), ids).is_some() {
                    return Err(p.err("macro would replace an explicit slot"));
                }
            }
            if only_id(take("sync_camera")?)? != "true" {
                return Err(p.err("before/after requires synchronized camera"));
            }
            if !targets.is_empty() {
                cue.actions.push(make("focus", targets));
            }
        }
        "invariant_tracking" => {
            let ids = list(take("subject")?)?;
            let by = only_id(take("transform")?)?;
            let trace = only_id(take("trace")?)?;
            if !matches!(trace.as_str(), "ghost" | "span_line") {
                return Err(p.err("expected ghost or span_line trace"));
            }
            let field = matches!(scene.world.get(&by).map(|entity| &entity.value), Some(Value::Field { variables, .. }) if variables.len() == 2);
            if !field {
                check_matrix(&by, scene, p)?;
            } else if trace != "ghost" {
                return Err(p.err("field-based invariant tracking requires trace: ghost"));
            }
            for id in &ids {
                if !field {
                    noema_ir::eigen_witness(scene, &by, id, None)?
                        .require("E_NOT_INVARIANT", id)?;
                }
                scene
                    .world
                    .get_mut(id)
                    .ok_or_else(|| p.err(format!("unknown invariant '{id}'")))?
                    .role = "invariant".into();
                if trace == "span_line" {
                    let path = crate::span_line(id, scene)?;
                    let slot = beat.slots.entry("canvas".into()).or_default();
                    if !slot.contains(&path) {
                        slot.push(path);
                    }
                }
            }
            if field {
                let mut targets = ids;
                targets.push(by);
                cue.actions.push(make("link_pulse", targets));
            } else {
                cue.actions.push(Action {
                    kind: "transform".into(),
                    targets: ids.clone(),
                    by: Some(by),
                    stagger: None,
                    callout: None,
                });
                cue.actions.push(make("focus", ids));
            }
        }
        "transform_and_compare" => {
            let mut ids = list(take("space")?)?;
            for id in &mut ids {
                if crate::grid_alias(id, scene) {
                    *id = "grid_2d".into();
                }
            }
            let by = only_id(take("by")?)?;
            check_matrix(&by, scene, p)?;
            cue.actions.push(Action {
                kind: "transform".into(),
                targets: ids,
                by: Some(by),
                stagger: None,
                callout: None,
            });
            cue.actions.push(make("focus", list(take("highlight")?)?));
        }
        "example_first" => {
            cue.actions
                .push(make("reveal_steps", list(take("concrete")?)?));
            cue.actions
                .push(make("reveal_steps", list(take("general")?)?));
            cue.actions.push(make("focus", list(take("link")?)?));
        }
        "counterexample_break" => {
            let mut cap = Input::new(take("claim_caption")?);
            let caption = cap.string()?;
            cap.finish()?;
            cue.actions.push(Action {
                kind: "claim_caption".into(),
                by: Some(caption),
                targets: vec![],
                stagger: None,
                callout: None,
            });
            cue.actions.push(make("focus", list(take("naive")?)?));
            cue.actions
                .push(make("reveal_steps", list(take("counter")?)?));
        }
        "zoom_into_term" => {
            let eq = only_id(take("eq")?)?;
            let term = only_id(take("term")?)?;
            if !scene.equations.get(&eq).is_some_and(|f| {
                f.split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|s| s == term)
            }) {
                return Err(p.err("unknown equation term"));
            }
            let geometry = list(take("target_geo")?)?;
            let mut ids = vec![term];
            ids.extend(geometry.iter().cloned());
            cue.actions.push(Action {
                kind: "link_pulse".into(),
                targets: ids,
                by: Some(eq),
                stagger: None,
                callout: None,
            });
            if let Some(option) = opts.remove("zoom") {
                match only_id(option)?.as_str() {
                    "true" => cue
                        .actions
                        .push(camera_target("zoom_to", geometry, scene, p)?),
                    "false" => {}
                    _ => return Err(p.err("macro zoom must be true or false")),
                }
            }
        }
        _ => return Err(p.err(format!("unknown teaching macro '{name}'"))),
    }
    if !opts.is_empty() {
        return Err(p.err("unrecognized macro argument"));
    }
    for action in &cue.actions {
        for id in &action.targets {
            if !known(id, scene) {
                return Err(p.err(format!("unknown macro target '{id}'")));
            }
        }
    }
    let id = cue.id.clone();
    beat.cues.push(cue);
    Ok(vec![id])
}
fn known(id: &str, scene: &SemanticScene) -> bool {
    id == "grid_2d"
        || scene.world.contains_key(id)
        || scene.equations.contains_key(id)
        || scene.equations.values().any(|f| {
            f.split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|w| w == id)
        })
}
fn check_matrix(id: &str, scene: &SemanticScene, p: &Input) -> Result<()> {
    if matches!(scene.world.get(id).map(|e|&e.value),Some(Value::Matrix(m)) if m.len()==2&&m[0].len()==2)
    {
        Ok(())
    } else {
        Err(p.err("expected a declared 2x2 transform matrix"))
    }
}
fn camera_target(
    mode: &str,
    names: Vec<String>,
    scene: &SemanticScene,
    p: &Input,
) -> Result<Action> {
    if names.is_empty() || names.iter().any(|id| !scene.world.contains_key(id)) {
        return Err(p.err(format!("camera {mode} requires declared geometry targets")));
    }
    Ok(make(&format!("camera_{mode}"), names))
}
fn primitive(p: &mut Input, scene: &SemanticScene) -> Result<Vec<Action>> {
    let kind = p.id()?;
    if kind == "camera" {
        p.expect(":")?;
        let mode = p.id()?;
        return match mode.as_str() {
            "lock" => Ok(vec![make("camera_lock", vec![])]),
            "frame" | "zoom_to" => {
                let names = refs(p.group("(")?)?;
                Ok(vec![camera_target(&mode, names, scene, p)?])
            }
            _ => Err(p.err("camera supports frame([...]), zoom_to([...]), or lock")),
        };
    }
    let ts = p.group("(")?;
    let args: Vec<_> = split(ts).collect();
    let result = match kind.as_str() {
        "stagger" => {
            let delay = seconds(ts)?;
            let mut child = Input::new(p.group("{")?);
            let mut ids = Vec::new();
            while !child.peek().is_empty() {
                if child.eat(";") {
                    continue;
                }
                child.expect("reveal")?;
                ids.push(only_id(child.group("(")?)?);
            }
            if ids.is_empty() {
                return Err(p.err("empty staggered reveal group"));
            }
            Action {
                kind: "reveal_steps".into(),
                targets: ids,
                stagger: Some(delay),
                callout: None,
                by: None,
            }
        }
        "sweep" => {
            let [target, value, options @ ..] = args.as_slice() else {
                return Err(p.err("sweep expects @parameter, to: value, and optional scale: log"));
            };
            let scale = match options {
                [] => "linear".into(),
                [option] => {
                    let (key, value) = argument(option)?;
                    let scale = only_id(value)?;
                    if key != "scale" || !matches!(scale.as_str(), "linear" | "log") {
                        return Err(p.err("sweep scale must be linear or log"));
                    }
                    scale
                }
                _ => return Err(p.err("expected at most one sweep scale")),
            };
            let id = only_id(target)?;
            if !matches!(
                scene.world.get(&id).map(|binding| &binding.value),
                Some(Value::Parameter(_))
            ) {
                return Err(p.err("sweep target must be a declared param"));
            }
            let (key, tokens) = argument(value)?;
            let mut number = Input::new(tokens);
            let sign = if number.eat("-") {
                -1.
            } else {
                number.eat("+");
                1.
            };
            let token = number.next()?;
            let value = token
                .text
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && token.unit.is_none())
                .ok_or_else(|| p.err("sweep needs a unitless finite endpoint"))?;
            number.finish()?;
            if key != "to" {
                return Err(p.err("sweep needs to: endpoint"));
            }
            Action {
                kind: if scale == "log" {
                    "sweep_log".into()
                } else {
                    kind
                },
                targets: vec![id],
                by: Some((sign * value).to_string()),
                stagger: None,
                callout: None,
            }
        }
        "hide" => make("hide", refs(ts)?),
        "trace" => {
            let id = only_id(ts)?;
            if !scene
                .world
                .get(&id)
                .is_some_and(|entity| match &entity.value {
                    Value::Vector(v) => v.len() == 2,
                    Value::Geometry(noema_ir::GeometryRecipe::Stroke { points, .. }) => {
                        points.len() == 1
                    }
                    _ => false,
                })
            {
                return Err(p.err("trace expects a numeric 2D point or vector"));
            }
            make("trace", vec![id])
        }
        "pulse" => make("link_pulse", refs(ts)?),
        "reveal" => make("reveal_steps", refs(ts)?),
        "link_pulse" => {
            if args.len() != 2 {
                return Err(p.err("link_pulse expects equation term and linked entities"));
            }
            let mut term = Input::new(args[0]);
            let eq = term.id()?;
            term.expect(".")?;
            term.expect("@")?;
            let id = term.id()?;
            term.finish()?;
            if !scene.equations.get(&eq).is_some_and(|f| {
                f.split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|w| w == id)
            }) {
                return Err(p.err("unknown equation term"));
            }
            let mut targets = vec![id];
            targets.extend(refs(args[1])?);
            Action {
                kind: "link_pulse".into(),
                targets,
                by: Some(eq),
                stagger: None,
                callout: None,
            }
        }
        "measure" => {
            if args.len() != 3 {
                return Err(p.err("measure expects target, ratio and style"));
            }
            let id = only_id(args[0])?;
            let (r, v) = argument(args[1])?;
            let ratio = only_id(v)?;
            let (k, style) = argument(args[2])?;
            if r != "ratio"
                || k != "style"
                || only_id(style)? != "bracket_pulse"
                || ratio != "auto"
                    && !matches!(
                        scene.world.get(&ratio).map(|v| &v.value),
                        Some(Value::Scalar(_))
                    )
                || !matches!(
                    scene.world.get(&id).map(|v| &v.value),
                    Some(Value::Vector(_))
                )
            {
                return Err(p.err("measure requires vector, scalar ratio and bracket_pulse style"));
            }
            Action {
                kind,
                targets: vec![id],
                by: (ratio != "auto").then_some(ratio),
                stagger: None,
                callout: None,
            }
        }
        "callout" => {
            use noema_ir::{CalloutAlign, CalloutSide, CalloutSpec};
            let (target, options) = args
                .split_first()
                .ok_or_else(|| p.err("callout expects a target and text"))?;
            let target = only_id(target)?;
            let mut text = None;
            let mut side = CalloutSide::Auto;
            let mut align = CalloutAlign::Auto;
            let mut view = None;
            let mut seen = BTreeSet::new();
            for option in options {
                let (name, value) = argument(option)?;
                if !seen.insert(name) {
                    return Err(p.err(format!("duplicate callout option '{name}'")));
                }
                match name {
                    "text" => {
                        let mut input = Input::new(value);
                        let label = input.string()?;
                        input.finish()?;
                        if label.trim().is_empty() {
                            return Err(p.err("callout needs nonempty text"));
                        }
                        text = Some(label);
                    }
                    "side" => {
                        side = match only_id(value)?.as_str() {
                            "auto" => CalloutSide::Auto,
                            "left" => CalloutSide::Left,
                            "right" => CalloutSide::Right,
                            "top" => CalloutSide::Top,
                            "bottom" => CalloutSide::Bottom,
                            _ => {
                                return Err(
                                    p.err("callout side must be auto, left, right, top or bottom")
                                )
                            }
                        }
                    }
                    "align" => {
                        align = match only_id(value)?.as_str() {
                            "auto" => CalloutAlign::Auto,
                            "left" => CalloutAlign::Left,
                            "center" => CalloutAlign::Center,
                            "right" => CalloutAlign::Right,
                            _ => {
                                return Err(
                                    p.err("callout align must be auto, left, center or right")
                                )
                            }
                        }
                    }
                    "view" => view = Some(only_id(value)?),
                    _ => return Err(p.err(format!("unknown callout option '{name}'"))),
                }
            }
            let mut action = make("callout", vec![target]);
            action.callout = Some(CalloutSpec {
                text: text.ok_or_else(|| p.err("callout requires text"))?,
                side,
                align,
                view,
            });
            action
        }
        "annotate" => {
            if args.len() != 3 {
                return Err(p.err("annotate expects target, text and layer_policy"));
            }
            let mut targets = Vec::new();
            let mut a = Input::new(args[0]);
            let angle = a.eat("angle_between");
            if angle {
                let phases: Vec<_> = split(a.group("(")?).collect();
                a.finish()?;
                if phases.len() != 2 {
                    return Err(p.err("expected before and after vectors"));
                }
                for (v, phase) in phases.iter().zip(["before", "after"]) {
                    let mut v = Input::new(v);
                    v.eat("@");
                    let id = v.id()?;
                    v.expect(".")?;
                    v.expect(phase)?;
                    v.finish()?;
                    if !matches!(
                        scene.world.get(&id).map(|e| &e.value),
                        Some(Value::Vector(_))
                    ) {
                        return Err(p.err("historical angle snapshots require numeric vectors"));
                    }
                    targets.push(id);
                }
            } else {
                targets = refs(args[0])?;
            }
            let (k, text) = argument(args[1])?;
            let mut text = Input::new(text);
            let label = text.string()?;
            text.finish()?;
            let (l, policy) = argument(args[2])?;
            if k != "text" || l != "layer_policy" || only_id(policy)? != "overlay_with_halo" {
                return Err(p.err("expected text and overlay_with_halo policy"));
            }
            Action {
                kind: if angle { "annotate_angle".into() } else { kind },
                targets,
                by: Some(label),
                stagger: None,
                callout: None,
            }
        }
        _ => return actions(&kind, ts, scene),
    };
    if result.targets.is_empty() {
        return Err(p.err("action needs at least one target"));
    }
    for id in &result.targets {
        if !known(id, scene) {
            return Err(p.err(format!("unknown action target '{id}'")));
        }
    }
    Ok(vec![result])
}
