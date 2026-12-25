//! Bounded in-process negative controls. No child jobs, encoder or persistent
//! control images. A rejected edit is not itself a mathematical observation.
use super::*;

fn proposals(c: &Chapter, body: &Json, kind: &str) -> Vec<Json> {
    let mut v = vec![];
    let observes = |name: &str| {
        c.checks
            .iter()
            .any(|a| schema::canonical(&a.metric) == name)
    };
    match kind {
        "rotation" => {
            let phase = body["phase"].as_f64().unwrap_or(0.);
            for offset in [std::f64::consts::FRAC_PI_2, std::f64::consts::PI, -1.] {
                v.push(json!({"phase":phase+offset}));
            }
        }
        "signal" => {
            if let Some(terms) = body["terms"].as_array() {
                for (i, t) in terms.iter().take(3).enumerate() {
                    let phase = if observes("im") {
                        std::f64::consts::FRAC_PI_2
                    } else {
                        0.
                    };
                    for angle in [None, Some(phase), Some(phase + 1.)] {
                        let mut changed = terms.clone();
                        changed[i][0] = json!(t[0].as_f64().unwrap_or(0.) + 1.);
                        if let Some(a) = angle {
                            changed[i][2] = json!(a)
                        }
                        v.push(json!({"terms":changed}));
                    }
                }
            }
        }
        "heat" => {
            v.push(json!({"alpha":body["alpha"].as_f64().unwrap_or(0.)*2.}));
            let mut modes = body["modes"].clone();
            if let Some(m) = modes.as_array_mut() {
                m.push(json!([1, 1, 1]));
                v.push(json!({"modes":modes}));
            }
        }
        "parametric" => {
            if observes("value") {
                if let Some(expr) = body["scalar"].as_str() {
                    v.push(json!({"scalar":format!("({expr})+1")}));
                }
            }
            let mut axes = [(0, "x"), (1, "y"), (2, "z")];
            axes.sort_by_key(|(_, name)| !observes(name));
            for (i, _) in axes {
                let mut xyz = body["xyz"].clone();
                if let Some(s) = xyz[i].as_str() {
                    xyz[i] = json!(format!("({s})+1"));
                    v.push(json!({"xyz":xyz}));
                }
            }
        }
        "plot" => {
            if let Some(plot) = body["plot"].as_str() {
                let term = if body["at"].is_number() { "x" } else { "1" };
                v.push(json!({"plot":format!("({plot})+{term}")}));
            }
        }
        "surface" => {
            let mut data = body["heights"].clone();
            if let Some(samples) = data.as_array_mut() {
                for x in samples {
                    *x = json!(x.as_f64().unwrap_or_default() * 0.5 + 0.25);
                }
            } else if let Some(expr) = data["expr"].as_str() {
                data["expr"] = json!(format!("({expr})*0.5+0.25"));
            }
            v.push(json!({"heights":data}));
        }
        "image" => {
            let n = body["grid"].as_u64().unwrap_or(2);
            for r in [1, n / 2] {
                v.push(json!({"radius":[r,r]}));
            }
            v.push(json!({"high_pass":!body["high_pass"].as_bool().unwrap_or(false)}));
        }
        "epicycles" => {
            for count in [1, 2] {
                v.push(json!({"counts":[count]}));
            }
        }
        _ => {}
    }
    v
}
fn reject(p: &Project, c: &Chapter) -> Result<Json> {
    if c.component.is_some() {
        let mut model = source::component(p, c)?;
        let checks::Observations { probes, failure } = checks::verify(p, c, &mut model)?;
        let (_, frame) = failure.ok_or_else(|| err("wrong variant also passed"))?;
        if probes
            .iter()
            .any(|v| !v["actual"].is_number() || !v["error"].is_null())
        {
            return Err(err("undefined control measurement"));
        }
        let miss = probes
            .iter()
            .find(|v| v["passed"] == false)
            .ok_or_else(|| err("no numeric rejection"))?;
        let clock = FrameClock::new(c.seconds, p.fps).map_err(err)?;
        if let Program::Native(n) = &model {
            n.check_sweep(clock, c.seconds, &[frame])
                .map_err(|(_, e)| err(e))?;
        }
        // Run the exact drawing path only for numerically useful variants.
        media::thumbnail(&model, clock, frame, c.seconds)?;
        return Ok(json!({"observed":miss["actual"],"at":miss["at"],"check":miss["check"]}));
    }
    lesson_rejection(p, c)
}
fn lesson_rejection(p: &Project, c: &Chapter) -> Result<Json> {
    let tmp = tempfile::tempdir().map_err(err)?;
    let dir = tmp.path();
    let failure = match prepare(p, c, dir, 0, &mut super::layers::Layer::default()) {
        Ok(_) => return Err(err("wrong variant also passed")),
        Err(e) => e,
    };
    if !dir.join("risk-0.png").is_file() || failure.metrics.contains_key("preview_error") {
        return Err(failure);
    }
    let record = read_json(&dir.join("report-0.json"))?;
    let layout = &record["layout"];
    if layout["hard_errors"]
        .as_array()
        .is_some_and(|v| !v.is_empty())
        || layout["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|v| v["severity"] == "Error")
    {
        return Err(failure);
    }
    let mut found = None;
    for item in record["evidence"]["results"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let f = &item["first_failure"];
        if f.is_null() {
            continue;
        }
        if f["reason"] != "condition_failed" || !f["actual"].is_number() {
            return Err(failure);
        }
        if found.is_none() {
            found = Some(json!({"observation":f,"goal":item["goal"]}));
        }
    }
    found.ok_or(failure)
}
pub(super) fn check(p: &Project, c: &Chapter, value: &Json) -> Result<Json> {
    let body = if let Some(component) = &c.component {
        serde_json::to_value(component).map_err(err)?
    } else if let Some(s) = &c.sketch {
        s.clone()
    } else {
        json!({"source":c.source})
    };
    let kind = body["kind"]
        .as_str()
        .unwrap_or(if c.sketch.is_some() { "plot" } else { "dsl" });
    let candidates = if value == "auto" {
        proposals(c, &body, kind)
    } else {
        vec![value.clone()]
    };
    let mut reason = "provide an explicit mathematical contrast".to_string();
    let mut tries = 0;
    for change in candidates.into_iter().take(9) {
        tries += 1;
        let Some((field, update)) = change
            .as_object()
            .filter(|m| m.len() == 1)
            .and_then(|m| m.iter().next())
        else {
            break;
        };
        if c.custom.is_some()
            || !schema::table()["contrast"][kind]
                .as_array()
                .is_some_and(|a| a.contains(&json!(field)))
            || body[field] == *update
        {
            continue;
        }
        let mut variant = c.clone();
        variant.contrast = None;
        let result = (|| {
            if kind == "dsl" {
                let source = if field == "replace" {
                    let [from, to]: [String; 2] =
                        serde_json::from_value(update.clone()).map_err(err)?;
                    let s = body["source"].as_str().ok_or_else(|| err("expected DSL"))?;
                    if from.is_empty()
                        || from == to
                        || s.find(&from).is_none()
                        || s.find(&from) != s.rfind(&from)
                    {
                        return Err(err("contrast.replace requires a unique match"));
                    }
                    s.replacen(&from, &to, 1)
                } else {
                    update
                        .as_str()
                        .ok_or_else(|| err("expected DSL text"))?
                        .to_owned()
                };
                if source.len() > 1 << 20 {
                    return Err(err("control source exceeds 1 MiB"));
                }
                variant.source = Some(source);
            } else {
                let mut altered = body.clone();
                altered[field] = update.clone();
                if kind == "plot" {
                    variant.sketch = Some(altered)
                } else {
                    variant.component = Some(serde_json::from_value(altered).map_err(err)?);
                }
            }
            reject(p, &variant)
        })();
        match result {
            Ok(mut out) => {
                out["chapter"] = json!(c.id);
                out["field"] = json!(field);
                out["caught"] = json!(true);
                out["attempts"] = json!(tries);
                return Ok(out);
            }
            Err(e) => reason = e.message.chars().take(220).collect(),
        }
    }
    let mut failure = err(format!("{} contrast: {reason}", c.id));
    failure.metrics.insert(
        "control".into(),
        json!({"caught":false,"chapter":c.id,"attempts":tries,"reason":reason}),
    );
    Err(failure)
}
