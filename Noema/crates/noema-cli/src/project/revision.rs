//! A file names a revision history. Inline projects and atomic edits use the
//! resolved input and parent ID. Neither transport maintains its own pointer.
use super::*;

pub struct Ticket {
    pub dir: PathBuf,
    pub start: bool,
    pub reused: bool,
}
impl Ticket {
    pub(super) fn local(self) -> Result<(PathBuf, bool, bool)> {
        let ok = if self.start {
            run(&self.dir)?
        } else if self.reused {
            true
        } else {
            while working(&self.dir)? {
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            state(&self.dir)?["status"] == "done"
        };
        Ok((self.dir, ok, self.reused))
    }
}

pub(super) fn hash(value: &impl Serialize) -> Result<String> {
    let mut h = blake3::Hasher::new();
    serde_json::to_writer(&mut h, value).map_err(err)?;
    Ok(h.finalize().to_hex().to_string())
}

// Also bind private native code, which isn't serialized in the manifest.
fn key(p: &Project) -> Result<String> {
    let modules = p
        .chapters
        .iter()
        .map(|c| &c.dependency_key)
        .collect::<Vec<_>>();
    hash(&(engine_id(), p, &p.recipe, modules))
}
fn pointer(file: &Path) -> String {
    let h = blake3::hash(file.as_os_str().as_encoded_bytes());
    format!(".source-{h}.json")
}
pub(super) fn same_inputs(dir: &Path, p: &Project) -> Result<bool> {
    if dir.join("delivery.json").exists() || digest(&dir.join("project.json"))? != hash(p)? {
        return Ok(false);
    }
    let recipe = dir.join("recipe.json");
    match &p.recipe {
        Some(r) => Ok(digest(&recipe)? == hash(r)?),
        None => Ok(!recipe.exists()),
    }
}

pub(super) fn validate(dir: &Path, p: &Project) -> Result<Json> {
    let s = state(dir)?;
    validate_snapshot(dir, p, &s)?;
    Ok(s)
}
fn validate_snapshot(dir: &Path, p: &Project, s: &Json) -> Result<()> {
    if s["status"] != "done" || s["engine"] != engine_id() || !same_inputs(dir, p)? {
        return Err(err("finish requires the current successful draft"));
    }
    for i in 0..p.chapters.len() {
        cached_result(dir, p, i)?;
    }
    Ok(())
}

// Preview and finish never silently switch to another revision of a file.
pub(super) fn current(root: &Path, file: &Path, p: &Project) -> Result<PathBuf> {
    let r = read_json(&root.join(pointer(file))).map_err(|_| err("run draft first"))?;
    if r["key"] != key(p)? {
        return Err(err("film changed, refresh the draft"));
    }
    let dir = job(root, r["job_id"].as_str().unwrap_or_default())?;
    if !same_inputs(&dir, p)? {
        return Err(err("draft snapshot changed, refresh the draft"));
    }
    Ok(dir)
}

pub fn reserve(
    root: &Path,
    p: &Project,
    file: Option<&Path>,
    base: Option<&Path>,
) -> Result<Ticket> {
    let signature = key(p)?;
    let name = match file {
        Some(path) => pointer(path),
        None => format!(
            ".draft-{}.json",
            hash(&(&signature, base.and_then(Path::file_name)))?
        ),
    };
    // Serialize competing submissions of the same input, never worker execution.
    let _lock = guard(
        root,
        &format!(
            ".draft-{}.lock",
            &blake3::hash(name.as_bytes()).to_hex()[..2]
        ),
    )?;
    let entry = read_json(&root.join(&name)).unwrap_or_default();
    let previous = entry["job_id"].as_str().and_then(|id| job(root, id).ok());
    let parent = base.or(previous.as_deref().filter(|_| file.is_some()));
    let load_parent = || -> Result<Option<Project>> {
        let Some(dir) = parent else { return Ok(None) };
        let mut old = Project::snapshot(read_json(&dir.join("project.json"))?)?;
        let recipe = dir.join("recipe.json");
        if recipe.exists() && old.chapters.iter().any(|c| !c.checks.is_empty()) {
            old.recipe = Some(read_json(&recipe)?);
        }
        author::protect(&old, p)?;
        old.recipe = None;
        Ok(Some(old))
    };
    let save_pointer = |dir: &Path| {
        store(
            root,
            &name,
            &json!({"key":signature,"job_id":dir.file_name().unwrap().to_str()}),
        )
    };
    let cached = previous.as_deref().filter(|_| entry["key"] == signature);
    // An explicit parent can itself be an exact hit (e.g. a no-op edit).
    let candidate = cached.or(base);
    if let Some(dir) = candidate {
        let s = state(dir)?;
        let done = s["status"] == "done";
        if (done && validate_snapshot(dir, p, &s).is_ok())
            || (cached.is_some()
                && matches!(s["status"].as_str(), Some("running" | "queued"))
                && same_inputs(dir, p)?)
        {
            if base.is_some_and(|prior| prior != dir) {
                load_parent()?;
            }
            if cached.is_none() && file.is_some() {
                save_pointer(dir)?;
            }
            return Ok(Ticket {
                dir: dir.to_owned(),
                start: false,
                reused: done,
            });
        }
    }
    let old = load_parent()?;
    let dir = create(root, p)?;
    if let (Some(from), Some(prior)) = (parent, old.as_ref()) {
        inherit_from(from, &dir, p, prior)?;
    }
    save_pointer(&dir)?;
    Ok(Ticket {
        dir,
        start: true,
        reused: false,
    })
}
