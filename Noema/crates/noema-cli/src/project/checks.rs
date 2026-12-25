//! Chapter checks share the exported clock and a single measurement per frame.
//! Keep the report complete, but give the author only distinct repair locations.
use super::*;
use noema_math::Expr;

fn references_input(expr: &Expr) -> bool {
    match expr {
        Expr::Number(_) => false,
        Expr::Symbol(_) => true,
        Expr::Call(_, v) => references_input(v),
        Expr::Binary(_, a, b) => references_input(a) || references_input(b),
    }
}
pub(super) fn at_frame(mut e: Diagnostic, clock: FrameClock, frame: usize) -> Diagnostic {
    e.metrics
        .entry("first_failure".into())
        .or_insert_with(|| json!({"time":clock.time(frame),"frame":frame}));
    e
}

pub(super) struct Observations {
    pub probes: Vec<Json>,
    pub failure: Option<(Diagnostic, usize)>,
}

pub(super) fn verify(p: &Project, c: &Chapter, program: &mut Program) -> Result<Observations> {
    let clock = FrameClock::new(c.seconds, p.fps).map_err(err)?;
    let mut measured = BTreeMap::new();
    let mut relations = vec![];
    let mut tests: Vec<_> = c.checks.iter().cloned().map(|a| (a, None)).collect();
    let mut sample_frames = vec![
        0,
        clock.frames / 4,
        clock.frames / 2,
        3 * clock.frames / 4,
        clock.frames - 1,
    ];
    sample_frames.dedup();
    for (id, (expr, value, tol)) in c.invariants.iter().enumerate() {
        let relation = sketch::expression(expr).map_err(|mut e| {
            e.message = format!("invariants[{id}]: {}", e.message);
            e
        })?;
        if !references_input(&relation) {
            return Err(err(format!("invariants[{id}] must reference measurements")));
        }
        relations.push(relation);
        for &frame in &sample_frames {
            tests.push((
                Probe {
                    at: clock.time(frame).unwrap(),
                    metric: expr.clone(),
                    value: *value,
                    tolerance: *tol,
                },
                Some(id),
            ));
        }
    }
    let mut probes = Vec::with_capacity(tests.len());
    let mut failures = Vec::new();
    let mut failed_samples = 0;
    let mut last_relation = None;
    let mut first = None;
    if matches!(program, Program::Custom(_)) {
        let samples = focus::plan(p, c, program, clock, &mut Json::Null);
        if let Program::Custom(shot) = program {
            shot.plan(clock, samples, p.auto_repair)?;
        }
    }
    for (i, (a, relation)) in tests.iter().enumerate() {
        let frame = clock
            .sample_at(a.at)
            .ok_or_else(|| err("probe outside chapter"))?;
        let t = clock.time(frame).unwrap();
        let values = match measured.entry(frame) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => {
                let m = match &mut *program {
                    Program::Native(n) => n.measure(t / c.seconds).map_err(err),
                    Program::Custom(shot) => shot.probe(clock, frame),
                    Program::Lesson(..) => return Err(err("expected a component")),
                }
                .map_err(|d| at_frame(d, clock, frame))?;
                e.insert(m)
            }
        };
        let resolve = |name| {
            if p.auto_repair && c.component.is_some() && relation.is_none() {
                autofix::metric(name, values)
            } else {
                name
            }
        };
        let metric = resolve(&a.metric);
        let result = match relation {
            Some(id) => relations[*id].eval(values),
            None => values
                .get(metric)
                .copied()
                .ok_or_else(|| "unknown metric".to_string()),
        };
        let actual = result.as_ref().ok().copied();
        let ok = actual.is_some_and(|x| (x - a.value).abs() <= a.tolerance);
        let mut record = json!({"at":t,"actual":actual,"check":a,"passed":ok});
        if metric != a.metric {
            record["resolved_metric"] = json!(metric);
        }
        if let Err(reason) = &result {
            record["error"] = json!(reason);
        }
        probes.push(record);
        if ok {
            continue;
        }
        failed_samples += 1;
        // Repeated misses of one invariant share one editable location.
        if relation.is_some() && last_relation == *relation {
            continue;
        }
        last_relation = *relation;
        let field = relation.map_or_else(|| format!("checks[{i}]"), |k| format!("invariants[{k}]"));
        let name = a.metric.chars().take(96).collect::<String>();
        let mut f = json!({"field":field,"time":t,"frame":frame,"metric":name,"expected":a.value,"tolerance":a.tolerance});
        if clock.frame_at(a.at).is_none() {
            f["at"] = json!(a.at);
        }
        let message = match result {
            Ok(x) => {
                f["actual"] = json!(x);
                format!(
                    "{name} at {t}s: actual {x}, expected {} ± {}",
                    a.value, a.tolerance
                )
            }
            Err(reason) => {
                f["reason"] = json!(reason.chars().take(128).collect::<String>());
                f["available"] = json!(values
                    .keys()
                    .take(12)
                    .map(|s| s.chars().take(48).collect::<String>())
                    .collect::<Vec<_>>());
                format!("{name} at {t}s: {reason}")
            }
        };
        if relation.is_none() {
            if let Some(conflict) = c.checks.iter().enumerate().find(|(j, b)| {
                *j != i
                    && resolve(&b.metric) == metric
                    && clock.sample_at(b.at) == Some(frame)
                    && (b.value - a.value).abs() > b.tolerance + a.tolerance
            }) {
                f["conflicts_with"] = json!(format!("checks[{}]", conflict.0));
            }
        }
        if first.is_none() {
            if let Program::Custom(shot) = program {
                shot.settle(Some(frame));
            }
        }
        first.get_or_insert_with(|| (err(message), frame));
        failures.push(f);
    }
    if let Program::Custom(shot) = program {
        shot.settle(None);
    }
    if let Some((diagnostic, _)) = &mut first {
        diagnostic
            .metrics
            .insert("first_failure".into(), failures.remove(0));
        if failed_samples > 1 {
            diagnostic
                .metrics
                .insert("failed_samples".into(), json!(failed_samples));
        }
        if !failures.is_empty() {
            failures.truncate(3);
            diagnostic
                .metrics
                .insert("also".into(), Json::Array(failures));
        }
    }
    Ok(Observations {
        probes,
        failure: first,
    })
}

// Summarize independent layout and evidence errors from the same checker pass.
// Surface the first actionable failure and keep the full trace in report-i.json.
pub(super) fn lesson_error(
    c: &Chapter,
    report: &noema_checker::Report,
    ev: Option<&noema_checker::evidence::Evidence>,
) -> Diagnostic {
    let mut d = err(format!("chapter {} did not pass validation", c.id));
    let mut first = None;
    let mut also = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for f in &report.hard_errors {
        let object = f.entities.first().map(|id| id.math_id.as_str());
        if !seen.insert((&f.beat, &f.code, object)) {
            continue;
        }
        if first.is_none() {
            let mut detail = json!(f);
            let [_, _, width, height] = f.region;
            if width > 0. && height > 0. {
                detail["clearance_vu"] = json!([width, height]);
                detail["direction"] = json!(if width < height {
                    "horizontal"
                } else {
                    "vertical"
                });
            }
            first = Some(detail)
        } else {
            also.push(json!({"code":f.code,"beat":f.beat,"time":f.time,"object":object,"region":f.region}));
        }
        if also.len() == if ev.is_some_and(|e| !e.passed) { 2 } else { 3 } {
            break;
        }
    }
    if let Some(ev) = ev {
        for (i, goal) in ev
            .results
            .iter()
            .enumerate()
            .filter(|(_, r)| r["passed"] == false)
        {
            if first.is_none() {
                first = Some(goal.clone());
                continue;
            }
            let fail = &goal["first_failure"];
            also.push(json!({"field":format!("goals[{i}]"),"reason":fail["reason"],"frame":fail["frame"],"time":fail["time"],"actual":fail["actual"]}));
            if also.len() == 3 {
                break;
            }
        }
    }
    let issue = first.or_else(|| {
        report
            .diagnostics
            .iter()
            .find(|d| d.severity == "Error")
            .map(|d| json!(d))
    });
    d.metrics.insert("first_failure".into(), json!(issue));
    if !also.is_empty() {
        d.metrics.insert("also".into(), Json::Array(also));
    }
    d
}

/// Reject impossible intervals before constructing a mesh or allocating images.
pub(super) fn compatible(p: &Project, c: &Chapter) -> Result<()> {
    // Cheap analytic programs can collect every failure in one verification pass.
    if c.checks.len() < 2
        || matches!(
            c.component,
            Some(Component::Rotation { .. } | Component::Signal { .. })
        )
    {
        return Ok(());
    }
    let clock = FrameClock::new(c.seconds, p.fps).map_err(err)?;
    let mut groups = BTreeMap::<(usize, &str), Vec<(usize, &Probe)>>::new();
    for (i, a) in c.checks.iter().enumerate() {
        let Some(frame) = clock.sample_at(a.at) else {
            continue;
        };
        let name = if p.auto_repair {
            schema::canonical(&a.metric)
        } else {
            a.metric.as_str()
        };
        let prev = groups.entry((frame, name)).or_default();
        if let Some((j, _)) = prev
            .iter()
            .find(|(_, b)| (b.value - a.value).abs() > a.tolerance + b.tolerance)
        {
            let mut e = err("incompatible checks on one displayed frame");
            e.metrics.insert("first_failure".into(),json!({"frame":frame,"time":clock.time(frame),"at":a.at,"expected":a.value,"tolerance":a.tolerance,"metric":name,"field":format!("checks[{i}]"),"conflicts_with":format!("checks[{j}]")}));
            return Err(e);
        }
        prev.push((i, a))
    }
    Ok(())
}
