//! Lower a small mathematical specification to ordinary editable DSL and
//! evidence. Both files pass through the existing compiler and checker.
use super::*;
use noema_math::Expr;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sketch {
    plot: Plot,
    sweep: [f64; 2],
    at: Option<f64>,
    x: Option<[f64; 2]>,
    y: Option<[f64; 2]>,
    step: Option<f64>,
    seconds: Option<f64>,
    caption: Option<String>,
    title: Option<String>,
    expect: Option<f64>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Plot {
    Function(String),
    Pair([String; 2]),
}

fn invalid(message: impl ToString) -> Diagnostic {
    Diagnostic::error("E_SKETCH", "Sketch", message.to_string())
}

pub(super) fn expression(text: &str) -> Result<Expr> {
    if text.len() > 256 || text.chars().filter(|c| "+-*/^(".contains(*c)).count() > 64 {
        return Err(invalid(
            "use a plot expression up to 256 bytes and 64 operations",
        ));
    }
    // Only the parsed expression's printer supplies DSL tokens. Strings such
    // as captions are always quoted by the JSON serializer.
    Expr::parse(text).map_err(invalid)
}

fn eval(expr: &Expr, symbol: &str, x: f64) -> Result<f64> {
    let vars = BTreeMap::from([(symbol.to_owned(), x), ("pi".into(), std::f64::consts::PI)]);
    expr.eval(&vars)
        .map_err(|e| invalid(format!("{e} at {symbol}={x}")))
}

fn bounds(range: [f64; 2]) -> Result<[f64; 2]> {
    if range[0] >= range[1]
        || !range.iter().all(|v| v.is_finite())
        || !(range[1] - range[0]).is_finite()
    {
        return Err(invalid("axis bounds must be finite and increasing"));
    }
    Ok(range)
}

fn padded([lo, hi]: [f64; 2]) -> [f64; 2] {
    let padding = if hi > lo { (hi - lo) * 0.12 } else { 1. };
    [lo - padding, hi + padding]
}

fn axis_step(span: f64) -> f64 {
    let base = libm::pow(10., libm::log10(span / 6.).floor());
    [1., 2., 5., 10.]
        .into_iter()
        .map(|s| s * base)
        .find(|&s| s * 8. >= span)
        .unwrap_or(base)
}

pub(super) fn expand(raw: &Json) -> Result<(String, Json)> {
    let Sketch {
        plot,
        sweep: [from, to],
        at,
        x,
        y,
        step,
        seconds,
        caption,
        title,
        expect,
    } = serde_json::from_value(raw.clone()).map_err(invalid)?;
    if from == to {
        return Err(invalid("sweep needs two different values"));
    }
    let duration = seconds.unwrap_or(5.);
    if !(0.25..=3600.).contains(&duration) {
        return Err(invalid("seconds must be in 0.25..3600"));
    }
    let range = [from.min(to), from.max(to)];
    let description = match &plot {
        Plot::Function(f) if at.is_some() => {
            format!("How does the secant approach the tangent of y = {f}?")
        }
        Plot::Function(f) => format!("Follow y = {f} as x changes."),
        Plot::Pair([a, b]) => format!("Follow x = {a} and y = {b} as t changes."),
    };
    let (xfn, yfn, symbol) = match plot {
        Plot::Function(f) => (None, expression(&f)?, "x"),
        Plot::Pair([a, b]) if at.is_none() => (Some(expression(&a)?), expression(&b)?, "t"),
        Plot::Pair(_) => return Err(invalid("at requires a function of x")),
    };
    let domain = if let Some(a) = at {
        if from * to <= 0. || a + from == a || a + to == a {
            return Err(invalid(
                "secant offsets must stay on one side of zero and move the point",
            ));
        }
        let points = [a + range[0].min(0.), a + range[1].max(0.)];
        let view = bounds(x.unwrap_or(points))?;
        if view[0] > points[0] || view[1] < points[1] {
            return Err(invalid("x must include both secant points"));
        }
        view
    } else if xfn.is_some() {
        range
    } else {
        let view = bounds(x.unwrap_or(range))?;
        if view[0] > range[0] || view[1] < range[1] {
            return Err(invalid("x must contain the sweep"));
        }
        view
    };
    let mut xs = [f64::INFINITY, f64::NEG_INFINITY];
    let mut ys = [0_f64; 2];
    for i in 0..=128 {
        let t = if i == 128 {
            domain[1]
        } else {
            domain[0] + (domain[1] - domain[0]) * (i as f64 / 128.)
        };
        let u = if let Some(f) = &xfn {
            eval(f, symbol, t)?
        } else {
            t
        };
        let v = eval(&yfn, symbol, t)?;
        xs = [xs[0].min(u), xs[1].max(u)];
        ys = [ys[0].min(v), ys[1].max(v)];
    }
    let [left, right] =
        bounds(x.unwrap_or_else(|| if xfn.is_some() { padded(xs) } else { domain }))?;
    let [bottom, top] = bounds(y.unwrap_or_else(|| padded(ys)))?;
    let span = (right - left).max(top - bottom);
    if xfn.is_some() && (left > xs[0] || right < xs[1]) {
        return Err(invalid("x must contain the moving point"));
    }
    let step = step.unwrap_or_else(|| axis_step(span));
    if step <= 0. || !step.is_finite() || span / step > 100. {
        return Err(invalid(
            "choose a positive step with at most 100 grid intervals",
        ));
    }

    let mut goals = vec![];
    let (world, canvas, formula, reading, question) = if let Some(a) = at {
        let slope = eval(&yfn.derivative("x"), "x", a)?;
        goals.push(json!({"during":"move","entity":"secant","at":"all",
            "condition":{"kind":"slope","readout":"secant_m"}}));
        goals.push(json!({"during":"result","entity":"tangent_m","at":"middle",
            "condition":{"kind":"readout","value":slope,"tolerance":0.000001}}));
        (
            format!(
                r#"fn f(x) = {yfn}
    fn slope = diff(f)
    assert equal(at(slope, [{a}]), {slope})
    readout secant_m = (f({a} + p) - f({a})) / p as "m_s"
    readout tangent_m = {slope} as "m_t"
    curve graph = plot(f, x: [{left}, {right}]) @role(primary)
    curve tangent_ref = tangent(f, at: {a}) @role(invariant)
    curve secant = secant_line(f, x0: {a}, dx: p) @role(contrast)"#
            ),
            "ax, graph, tangent_ref, secant",
            "p, secant_m, tangent_m",
            "secant_m",
            "How does the secant slope compare with the tangent slope?",
        )
    } else {
        let (functions, graph, xvalue, yvalue) = if let Some(xfn) = xfn {
            (
                format!("fn px(t) = {xfn}\n    fn py(t) = {yfn}"),
                format!("parametric(px, py, t: [{}, {}])", range[0], range[1]),
                "px(p)",
                "py(p)",
            )
        } else {
            (
                format!("fn f(x) = {yfn}"),
                format!("plot(f, x: [{left}, {right}])"),
                "p",
                "f(p)",
            )
        };
        for (axis, key) in [("x", "pos_x"), ("y", "pos_y")] {
            goals.push(json!({"during":"move","entity":"cursor","at":"all",
                "condition":{"kind":"endpoint","axis":axis,"readout":key}}));
        }
        (
            format!(
                r#"{functions}
    readout pos_x = {xvalue} as "x"
    readout pos_y = {yvalue} as "y"
    fn mark_x(t) = {xvalue}
    fn mark_y(t) = {bottom} + t * ({yvalue} - ({bottom}))
    curve graph = {graph} @role(primary)
    curve cursor = parametric(mark_x, mark_y, t: [0, 1]) @role(contrast)"#
            ),
            "ax, graph, cursor",
            "pos_x, pos_y",
            "pos_y",
            "How does the point move along the curve?",
        )
    };
    if let Some(value) = expect {
        goals.push(json!({"during":"result","entity":reading,"at":"middle",
            "condition":{"kind":"readout","value":value,"tolerance":0.000001}}));
    }
    let fallback = if description.chars().count() <= 68 {
        &description
    } else {
        question
    };
    let caption = json!(caption.as_deref().unwrap_or(fallback));
    let title = json!(title.as_deref().unwrap_or("Function sweep"));
    let scale = if at.is_some() && from > 0. && to > 0. {
        ", scale: log"
    } else {
        ""
    };
    let alias = if at.is_some() { "h" } else { "t" };
    let source = format!(
        r#"dsl_version = "0.2"
scene {title} {{
  world {{
    param p: f64 = {from} as "{alias}"
    {world}
    axes ax = axes_2d(x: [{left}, {right}], y: [{bottom}, {top}], step: {step}, labels: true)
  }}
  beat compare (template: split_canvas_derivation(68%, 32%), phrasing: Settle) {{
    slot.canvas: [{canvas}]
    slot.formula: [{formula}]
    caption: {caption}
    seq {{
      cue move (duration: range({duration}s, {duration}s, pref: {duration}s)) {{ sweep(@p, to: {to}{scale}) }}
      cue result (duration: range(1s, 1s, pref: 1s)) {{}}
    }}
  }}
}}
"#
    );
    let plan = json!({"version":1,"question":question,"transfer":"What changes if you reverse the sweep?","goals":goals});
    Ok((source, plan))
}
