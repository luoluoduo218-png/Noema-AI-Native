//! Reconstruct exactly the accepted frame program from the immutable snapshot.
//! Replaying a saved repair is much cheaper than re-running layout search.
use super::*;

pub(super) fn component(p: &Project, c: &Chapter) -> Result<Program> {
    if let Some(name) = &c.custom {
        return Ok(Program::Custom(native::Shot::new(p, c, name)?));
    }
    native_component(p, c, &Json::Null).map(Program::Native)
}
fn native_component(p: &Project, c: &Chapter, report: &Json) -> Result<Native> {
    let [r, g, b] = p.accent.unwrap_or([78, 205, 196]);
    Native::new(
        c.component
            .as_ref()
            .ok_or_else(|| err("missing component"))?,
        &c.title,
        &c.caption,
        &c.label,
        [r, g, b, 255],
        p.auto_repair,
        report,
    )
    .map_err(err)
}

pub(super) fn lesson(
    p: &Project,
    src: &str,
) -> Result<(noema_ir::SemanticScene, ResolvedScene, Option<Json>)> {
    let body = p.auto_repair.then(|| repair::fenced_lesson(src)).flatten();
    let mut scene = noema_dsl::parse(body.unwrap_or(src))?;
    let (ir, mut repair) = repair::solve(&mut scene, p.auto_repair)?;
    if body.is_some() {
        repair.get_or_insert_with(|| json!({}))["removed_fence"] = json!(true);
    }
    Ok((scene, ir, repair))
}

pub(super) fn reopen(
    p: &Project,
    dir: &Path,
    i: usize,
    row: &Json,
    build: Option<&str>,
) -> Result<(Program, f64)> {
    let c = &p.chapters[i];
    let (program, duration) = if c.component.is_some() || c.custom.is_some() {
        let repair = &row["verification"]["repair"];
        let model = if c.component.is_some()
            && (repair.get("section_mesh").is_some() || repair.get("text_fit").is_some())
        {
            let saved = read_json(&dir.join(format!("cache-{i}.json")))?;
            let file = format!("report-{i}.json");
            let path = dir.join(&file);
            if !p.auto_repair
                || saved["key"] != chapter_key(p, i, build)?
                || saved["files"][&file] != digest(&path)?
            {
                return Err(err("repair differs from checked snapshot"));
            }
            let report = read_json(&path)?;
            let mesh = &repair["section_mesh"];
            if report["repair"]["section_mesh"] != *mesh
                || report["repair"]["text_fit"] != repair["text_fit"]
                || report.get("mesh_plan").is_none() != mesh.is_null()
            {
                return Err(err("invalid replay plan"));
            }
            let n = native_component(p, c, &report)?;
            if !mesh.is_null() && n.mesh_plan().as_ref() != report.get("mesh_plan") {
                return Err(err("mesh differs from checked snapshot"));
            }
            Program::Native(n)
        } else {
            component(p, c)?
        };
        (model, c.seconds)
    } else {
        let expanded;
        let src = if let Some(s) = &c.source {
            s
        } else {
            expanded = sketch::expand(c.sketch.as_ref().ok_or_else(|| err("missing sketch"))?)?.0;
            &expanded
        };
        let (mut scene, mut ir, _) = lesson(p, src)?;
        let repair = &row["verification"]["repair"];
        if let Some(panels) = repair["panels"].as_array() {
            for item in panels {
                noema_checker::apply_patch(
                    &mut scene,
                    serde_json::from_value(item.clone()).map_err(err)?,
                )?;
            }
            ir = noema_solver::solve(&scene, &BTreeMap::new())?;
        }
        let report = read_json(&dir.join(format!("report-{i}.json")))?;
        if report["hash"] != ir.content_hash {
            return Err(err("scene differs from checked snapshot"));
        }
        let duration = ir.duration;
        let cpu = CpuRenderer::new(&ir);
        (Program::Lesson(Box::new(ir), cpu), duration)
    };
    let clock = FrameClock::new(duration, p.fps).map_err(err)?;
    if row["id"] != c.id || row["frames"].as_u64() != Some(clock.frames as u64) {
        return Err(err("chapter timing differs from checked snapshot"));
    }
    Ok((program, duration))
}
