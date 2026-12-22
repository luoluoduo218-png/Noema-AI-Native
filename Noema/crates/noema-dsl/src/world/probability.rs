use super::{arity, call_args, scalar};
use crate::token::*;
use noema_ir::{
    DistributionModel, DistributionSpec, DistributionView, GeometryRecipe, Result, ScalarInput,
    SemanticScene, Value,
};
use noema_math::{Distribution, Expr, SampleLayout};
use std::collections::BTreeMap;

fn kernel(spec: DistributionSpec, p: &Input) -> Result<Distribution> {
    match spec {
        DistributionSpec::Normal { mean, stddev } => Distribution::normal(mean, stddev),
        DistributionSpec::Binomial {
            trials,
            probability,
        } => Distribution::binomial(trials, probability),
        DistributionSpec::Beta { alpha, beta } => Distribution::beta(alpha, beta),
    }
    .map_err(|message| p.ts[0].err("E_DISTRIBUTION", message))
}

fn args_by_name<'a>(args: &[&'a [Token]], names: [&str; 2], p: &Input) -> Result<[&'a [Token]; 2]> {
    arity(args, 2, p)?;
    if !args
        .iter()
        .any(|arg| arg.get(1).is_some_and(|token| token.text == ":"))
    {
        return Ok([args[0], args[1]]);
    }
    let mut values = [None, None];
    for arg in args {
        let (name, value) = argument(arg)?;
        let index = names
            .iter()
            .position(|expected| name == *expected)
            .ok_or_else(|| p.err(format!("unknown '{name}' argument")))?;
        if values[index].replace(value).is_some() {
            return Err(p.err(format!("duplicate '{name}' argument")));
        }
    }
    let [Some(first), Some(second)] = values else {
        return Err(p.err("missing named argument"));
    };
    Ok([first, second])
}

pub fn declaration(source_text: &str, tokens: &[Token], scene: &SemanticScene) -> Result<Value> {
    let p = Input::new(tokens);
    let names = match p.peek() {
        "normal" => ["mu", "sigma"],
        "binomial" => ["n", "p"],
        "beta" => ["a", "b"],
        _ => return Err(p.err("dist supports normal, binomial, and beta")),
    };
    let arguments = args_by_name(&call_args(tokens)?, names, &p)?;
    let [a, b] = [
        scalar(source_text, arguments[0], scene)?,
        scalar(source_text, arguments[1], scene)?,
    ];
    let inputs = std::array::from_fn(|i| {
        super::primitives::scalar_input(arguments[i], scene).unwrap_or_else(|_| ScalarInput {
            expression: [a, b][i].to_string(),
            constants: BTreeMap::new(),
        })
    });
    let animated = inputs.each_ref().map(|input| {
        Expr::parse(&input.expression)
            .and_then(|expression| expression.eval(&input.constants))
            .is_err()
    });
    let spec = match p.peek() {
        "normal" => DistributionSpec::Normal { mean: a, stddev: b },
        "beta" => DistributionSpec::Beta { alpha: a, beta: b },
        _ => {
            if animated[0] {
                return Err(p.err("binomial n must be fixed; sweep p for distribution animation"));
            }
            if a.fract() != 0.0 || !(0.0..=4096.0).contains(&a) {
                return Err(p.err("binomial n must be an integer in 0..=4096"));
            }
            DistributionSpec::Binomial {
                trials: a as u32,
                probability: b,
            }
        }
    };
    kernel(spec, &p)?;
    if animated.contains(&true) {
        return Ok(Value::DynamicDistribution(DistributionModel {
            initial: spec,
            inputs,
        }));
    }
    Ok(Value::Distribution(spec))
}

fn seed(s: &str, tokens: &[Token], scene: &SemanticScene) -> Result<u64> {
    if let [token] = tokens {
        if token.unit.is_none() {
            if let Ok(value) = token.text.parse() {
                return Ok(value);
            }
        }
    }
    let seed = scalar(s, tokens, scene)?;
    if seed.fract() != 0.0 || !(0.0..=9_007_199_254_740_991.0).contains(&seed) {
        return Err(Input::new(tokens).err(
            "seed must be a u64 literal or an exactly representable nonnegative integer expression",
        ));
    }
    Ok(seed as u64)
}

pub fn value(source_text: &str, tokens: &[Token], scene: &SemanticScene) -> Result<Option<Value>> {
    let p = Input::new(tokens);
    let name = p.peek();
    if !matches!(name, "samples" | "density" | "density_at") {
        return Ok(None);
    }
    let args = call_args(tokens)?;
    let (distribution, tail) = args
        .split_first()
        .ok_or_else(|| p.err("expected distribution as the first argument"))?;
    let id = only_id(distribution)?;
    let (spec, dynamic) = match scene.world.get(&id).map(|e| &e.value) {
        Some(Value::Distribution(spec)) => (*spec, None),
        Some(Value::DynamicDistribution(model)) => (model.initial, Some(model)),
        _ => return Err(p.err(format!("'{id}' is not a distribution"))),
    };
    let math = kernel(spec, &p)?;
    let error = |message| p.ts[0].err("E_DISTRIBUTION", message);
    let recipe = |model: &DistributionModel, view| {
        Value::Geometry(GeometryRecipe::Distribution {
            model: Box::new(model.clone()),
            view,
        })
    };
    Ok(Some(match name {
        "samples" => {
            let (mut core, mut settings) = (Vec::new(), Vec::new());
            for &arg in tail {
                if arg
                    .first()
                    .is_some_and(|t| matches!(t.text.as_str(), "view" | "bin_width"))
                    && arg.get(1).is_some_and(|t| t.text == ":")
                {
                    settings.push(arg);
                } else {
                    core.push(arg);
                }
            }
            let mut settings = super::primitives::options(&settings)?;
            let mode = settings.remove("view").map(only_id).transpose()?;
            let layout = match mode.as_deref().unwrap_or("staggered") {
                "staggered" => SampleLayout::Staggered,
                "strip" => SampleLayout::Strip,
                "frequency" => {
                    let bin_width = settings
                        .remove("bin_width")
                        .map(|ts| scalar(source_text, ts, scene))
                        .transpose()?
                        .unwrap_or(1.);
                    if !bin_width.is_finite() || bin_width <= 0. {
                        return Err(p.err("frequency bin_width must be finite and positive"));
                    }
                    SampleLayout::Frequency { bin_width }
                }
                _ => return Err(p.err("sample view must be staggered, strip, or frequency")),
            };
            if !settings.is_empty() {
                return Err(p.err("bin_width requires view:frequency"));
            }
            let [count, seed_tokens] = args_by_name(&core, ["n", "seed"], &p)?;
            let count = scalar(source_text, count, scene)?;
            if count.fract() != 0.0 || !(1.0..=2048.0).contains(&count) {
                return Err(error("sample count must be an integer in 1..=2048".into()));
            }
            let seed = seed(source_text, seed_tokens, scene)?;
            let count = count as usize;
            if let Some(model) = dynamic {
                recipe(
                    model,
                    DistributionView::Samples {
                        count,
                        seed,
                        layout,
                    },
                )
            } else {
                let points = math.sample_layout(count, seed, layout).map_err(error)?;
                Value::Geometry(GeometryRecipe::PointSet { points })
            }
        }
        "density_at" => {
            arity(tail, 1, &p)?;
            Value::Scalar(
                math.density(scalar(source_text, tail[0], scene)?)
                    .map_err(error)?,
            )
        }
        "density" => {
            let [from, to] = args_by_name(tail, ["from", "to"], &p)?;
            let range = [
                scalar(source_text, from, scene)?,
                scalar(source_text, to, scene)?,
            ];
            let paths = math.density_paths(range).map_err(error)?;
            if let Some(model) = dynamic {
                recipe(model, DistributionView::Density { range })
            } else {
                Value::CurveBundle(paths)
            }
        }
        _ => unreachable!(),
    }))
}
