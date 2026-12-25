//! Single-file delivery registry shared by MCP and local films.
//! Per-output-root ownership. A receipt is an intent, never proof of success.
use super::*;
use revision::Ticket;
pub(super) fn encoder_id() -> Result<Json> {
    let exe = PathBuf::from(std::env::var_os("FFMPEG").unwrap_or_else(|| "ffmpeg".into()));
    let path = if exe.components().count() == 1 {
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|p| p.join(&exe))
            .find(|p| p.is_file())
            .unwrap_or(exe)
    } else {
        exe
    };
    let path = path
        .canonicalize()
        .map_err(|e| err(format!("encoder unavailable: {e}")))?;
    Ok(json!([path, digest(&path)?]))
}
pub(super) fn content(p: &Project) -> Result<String> {
    // Stream the semantic inputs to avoid duplicating large pixel matrices.
    let mut h = blake3::Hasher::new();
    serde_json::to_writer(
        &mut h,
        &(
            p.width,
            p.fps,
            p.encoder,
            p.auto_repair,
            p.require_evidence,
            p.accent,
            &p.chapters,
        ),
    )
    .map_err(err)?;
    h.update(engine_id().as_bytes());
    for c in &p.chapters {
        h.update(c.dependency_key.as_bytes());
    }
    Ok(h.finalize().to_hex().to_string())
}
pub(super) fn identity(p: &Project, encoder: &Json) -> Result<String> {
    let key = (content(p)?, encoder, p.encoder.profile().settings(p.fps));
    revision::hash(&key)
}
fn verified(dir: &Path, draft: &Path, s: &Json, p: &Project, original: &Json) -> Result<bool> {
    let movie = dir.join("movie.mp4");
    if !s["frames"].is_number()
        || s["frames"] != original["frames"]
        || s["frames"] != s["decoded"]["frames"]
        || s["video"] != json!(movie)
        || s["engine"] != engine_id()
        || !s["encoding"]["measured"].is_object()
        || !s["movie_hash"].is_string()
        || !digest(&movie).is_ok_and(|hash| s["movie_hash"] == hash)
    {
        return Ok(false);
    }
    let Some(rows) = original["chapters"].as_array() else {
        return Ok(false);
    };
    if !media::matching_settings(p, rows, &s["encoding"])? {
        return Ok(false);
    }
    for i in 0..p.chapters.len() {
        let key = format!("proof-{i}.png");
        if digest(&dir.join(&key)).ok() != Some(digest(&draft.join(&key))?) {
            return Ok(false);
        }
    }
    Ok(true)
}
pub fn reserve(output: &Path, draft: &Path, p: &Project) -> Result<Ticket> {
    reserve_local(output, draft, p, false)
}

// Only a completed trace can seed an empty registry. Never displace a normal
// reservation. Subsequent finish calls still go through verified() below.
pub(super) fn remember_trace(output: &Path, dir: &Path) -> Result<()> {
    let receipt = read_json(&dir.join("delivery.json"))?;
    let signature = receipt["signature"].as_str().unwrap_or_default();
    if signature.len() != 64 || !signature.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(err("invalid delivery signature"));
    }
    let _guard = guard(output, &format!(".delivery-{}.lock", &signature[..2]))?;
    let key = format!(".delivery-{signature}.json");
    if !output.join(&key).exists() {
        store(
            output,
            &key,
            &json!({"master":dir.file_name().unwrap().to_str()}),
        )?;
    }
    Ok(())
}

pub(super) fn reserve_local(
    output: &Path,
    draft: &Path,
    p: &Project,
    trace: bool,
) -> Result<Ticket> {
    let original = revision::validate(draft, p)?;
    preflight::admit(p, &original)?;
    let signature = identity(p, &encoder_id()?)?;
    let key = format!(".delivery-{signature}.json");
    // A long master digest must not block every other film in the same root.
    let _guard = guard(output, &format!(".delivery-{}.lock", &signature[..2]))?;
    if let Some(dir) = read_json(&output.join(&key))
        .ok()
        .filter(|_| !trace)
        .and_then(|v| job(output, v["master"].as_str()?).ok())
    {
        let persisted = Project::parse(read_json(&dir.join("project.json"))?)?;
        if read_json(&dir.join("delivery.json"))?["signature"] != signature
            || content(&persisted)? != content(p)?
        {
            return Err(err("delivery snapshot mismatch"));
        }
        let s = state(&dir)?;
        match s["status"].as_str() {
            Some("done") if verified(&dir, draft, &s, p, &original)? => {
                return Ok(Ticket {
                    dir,
                    start: false,
                    reused: true,
                })
            }
            Some("running" | "queued") => {
                return Ok(Ticket {
                    dir,
                    start: false,
                    reused: false,
                })
            }
            Some("interrupted")
                if persisted.render_budget_mib == p.render_budget_mib && !cancelled(&dir) =>
            {
                let _lock = lock(&dir)?;
                queue(&dir, p.chapters.len())?;
                return Ok(Ticket {
                    dir,
                    start: true,
                    reused: false,
                });
            }
            Some("failed")
                if s["phase"] != "launch" && persisted.render_budget_mib == p.render_budget_mib =>
            {
                return Ok(Ticket {
                    dir,
                    start: false,
                    reused: false,
                })
            }
            _ => {}
        }
    }
    let dir = create(output, p)?;
    // Link the accepted cache records unchanged. The worker checks the hashes
    // again before opening any frame program, including after interruption.
    for (i, ch) in p.chapters.iter().enumerate() {
        for name in files(i, ch).into_iter().chain([format!("cache-{i}.json")]) {
            link_or_copy(&draft.join(&name), &dir.join(&name))?;
        }
    }
    store(
        &dir,
        "delivery.json",
        &json!({"signature":signature,"draft":draft.file_name().unwrap().to_str(),"trace":trace}),
    )?;
    // A measured run must not replace the normal delivery registry.
    if !trace {
        store(
            output,
            &key,
            &json!({"master":dir.file_name().unwrap().to_str()}),
        )?;
    }
    Ok(Ticket {
        dir,
        start: true,
        reused: false,
    })
}
