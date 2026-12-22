//! Bounded declarations for indexed cells and undirected graphs.

use crate::token::*;
use noema_ir::{DiscreteRecipe, Result, ScalarInput, SemanticScene, Value};
use std::collections::{BTreeMap, BTreeSet};

const MAX_ARRAY_LENGTH: usize = 24;
const MAX_MATRIX_CELLS: usize = 64;
const MAX_GRAPH_NODES: usize = 12;
const MAX_NODE_LABEL: usize = 16;

pub(super) fn value(
    source: &str,
    ty: &str,
    tokens: &[Token],
    scene: &SemanticScene,
) -> Result<Option<Value>> {
    let p = Input::new(tokens);
    let constructor = p.peek();
    let expected = match constructor {
        "array" | "matrix_cells" => "array",
        "graph" => "graph",
        "pointer" => "pointer",
        _ => return Ok(None),
    };
    if ty != expected {
        return Err(p.err(format!(
            "{constructor} requires an '{expected}' declaration"
        )));
    }
    let args = super::call_args(tokens)?;
    let recipe = match constructor {
        "array" => {
            super::arity(&args, 1, &p)?;
            if args[0].first().is_none_or(|t| t.text != "[") {
                return Err(p.err("array requires a list of numeric cells"));
            }
            let cells = super::vector(source, args[0], scene)?;
            if !(1..=MAX_ARRAY_LENGTH).contains(&cells.len()) {
                return Err(p.err(format!("array requires 1 to {MAX_ARRAY_LENGTH} cells")));
            }
            DiscreteRecipe::Array { rows: vec![cells] }
        }
        "matrix_cells" => {
            super::arity(&args, 1, &p)?;
            let name = only_id(args[0])?;
            let Some(Value::Matrix(rows)) = scene.world.get(&name).map(|e| &e.value) else {
                return Err(p.err("matrix_cells requires a declared numeric matrix"));
            };
            if rows.iter().map(Vec::len).sum::<usize>() > MAX_MATRIX_CELLS {
                return Err(p.err(format!(
                    "matrix_cells supports up to {MAX_MATRIX_CELLS} cells"
                )));
            }
            DiscreteRecipe::Array { rows: rows.clone() }
        }
        "graph" => graph(source, &args, scene, &p)?,
        "pointer" => pointer(source, &args, scene, &p)?,
        _ => unreachable!(),
    };
    Ok(Some(Value::Discrete(recipe)))
}

fn graph(
    source: &str,
    args: &[&[Token]],
    scene: &SemanticScene,
    p: &Input,
) -> Result<DiscreteRecipe> {
    super::arity(args, 2, p)?;
    let mut options = BTreeMap::new();
    for tokens in args {
        let (name, value) = argument(tokens)?;
        if options.insert(name, value).is_some() {
            return Err(Input::new(tokens).err(format!("duplicate graph option '{name}'")));
        }
    }
    let mut nodes = Input::new(
        options
            .remove("nodes")
            .ok_or_else(|| p.err("expected nodes: [...]"))?,
    );
    let mut edges = Input::new(
        options
            .remove("edges")
            .ok_or_else(|| p.err("expected edges: [...]"))?,
    );
    let node_tokens = nodes.group("[")?;
    let edge_tokens = edges.group("[")?;
    nodes.finish()?;
    edges.finish()?;
    let nodes = split(node_tokens)
        .map(|tokens| {
            let mut node = Input::new(tokens);
            let label = node.string()?;
            node.finish()?;
            if label.trim().is_empty()
                || label.chars().count() > MAX_NODE_LABEL
                || label.chars().any(char::is_control)
            {
                return Err(node.err(format!(
                    "node labels must contain 1 to {MAX_NODE_LABEL} printable characters"
                )));
            }
            Ok(label)
        })
        .collect::<Result<Vec<_>>>()?;
    if !(1..=MAX_GRAPH_NODES).contains(&nodes.len()) {
        return Err(p.err(format!("graph supports 1 to {MAX_GRAPH_NODES} nodes")));
    }
    if nodes.iter().collect::<BTreeSet<_>>().len() != nodes.len() {
        return Err(p.err("graph node labels must be distinct"));
    }
    let mut edges = BTreeSet::new();
    for tokens in split(edge_tokens) {
        let edge = super::vector(source, tokens, scene)?;
        let [a, b] = edge[..] else {
            return Err(Input::new(tokens).err("edge requires two zero-based node indices"));
        };
        if !valid_index(a, nodes.len()) || !valid_index(b, nodes.len()) || a == b {
            return Err(
                Input::new(tokens).err("edge requires two distinct, in-range integer indices")
            );
        }
        let edge = [a.min(b) as usize, a.max(b) as usize];
        if !edges.insert(edge) {
            return Err(Input::new(tokens).err("duplicate undirected graph edge"));
        }
    }
    Ok(DiscreteRecipe::Graph {
        nodes,
        edges: edges.into_iter().collect(),
    })
}

fn pointer(
    source: &str,
    args: &[&[Token]],
    scene: &SemanticScene,
    p: &Input,
) -> Result<DiscreteRecipe> {
    super::arity(args, 2, p)?;
    let array = only_id(args[0])?;
    let Some(Value::Discrete(DiscreteRecipe::Array { rows })) =
        scene.world.get(&array).map(|e| &e.value)
    else {
        return Err(p.err("pointer requires a declared array or matrix_cells"));
    };
    let index_tokens = args[1];
    let parameter = only_id(index_tokens)
        .ok()
        .and_then(|id| match scene.world.get(&id)?.value {
            Value::Parameter(value) => Some(value),
            _ => None,
        });
    let (initial, index) = if let Some(initial) = parameter {
        let tokens = if index_tokens[0].text == "@" {
            &index_tokens[1..]
        } else {
            index_tokens
        };
        (initial, super::primitives::scalar_input(tokens, scene)?)
    } else {
        let initial = super::scalar(source, index_tokens, scene)?;
        (
            initial,
            ScalarInput {
                expression: initial.to_string(),
                constants: BTreeMap::new(),
            },
        )
    };
    let cells = rows.iter().map(Vec::len).sum();
    if !valid_index(initial, cells) {
        return Err(p.err(format!(
            "pointer index must be a whole number in 0..{cells}"
        )));
    }
    Ok(DiscreteRecipe::Pointer { array, index })
}

fn valid_index(value: f64, len: usize) -> bool {
    value.fract() == 0. && 0. <= value && value < len as f64
}
