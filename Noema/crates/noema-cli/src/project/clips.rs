//! Local video reuse is independent of authoring history. Re-run validation
//! before consulting the cache, and decode the assembled movie as usual.
use super::*;

pub(super) fn key(p: &Project, chapter: &Chapter, program: &Program) -> Result<String> {
    let mut hash = blake3::Hasher::new();
    hash.update(engine_id()?.as_bytes());
    let encoder = std::env::var_os("FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    hash.update(encoder.as_encoded_bytes());
    hash.update(&p.width.to_le_bytes());
    hash.update(&p.fps.to_le_bytes());
    match program {
        Program::Lesson(ir, _) => hash.update(ir.content_hash.as_bytes()),
        Program::Native(_) => hash.update(
            &serde_json::to_vec(&(
                &chapter.component,
                chapter.seconds,
                &chapter.title,
                &chapter.caption,
                &chapter.label,
                p.accent,
            ))
            .map_err(err)?,
        ),
    };
    Ok(hash.finalize().to_hex().to_string())
}

#[derive(Default)]
pub(super) struct Clips(BTreeMap<String, (PathBuf, String)>);

impl Clips {
    // No persistent index or links to mutable video data. Only local completed
    // jobs are eligible. Missing files and malformed entries are cache misses.
    pub(super) fn recent(dir: &Path) -> Self {
        let mut clips = Self::default();
        let Some(root) = dir.parent() else {
            return clips;
        };
        let Ok(entries) = fs::read_dir(root) else {
            return clips;
        };
        let mut jobs = Vec::new();
        for entry in entries.flatten() {
            let Ok(id) = entry.file_name().into_string() else {
                continue;
            };
            let Ok(d) = job(root, &id) else { continue };
            if d == dir {
                continue;
            }
            let Ok(m) = d.join("movie.mp4").symlink_metadata() else {
                continue;
            };
            if m.is_file() {
                jobs.push((m.modified().ok(), d));
                jobs.sort_unstable_by(|a, b| b.cmp(a));
                jobs.truncate(8);
            }
        }
        for (_, d) in jobs {
            let Ok(state) = read_json(&d.join("state.json")) else {
                continue;
            };
            if state["status"] != "done" || state["video"].is_null() {
                continue;
            }
            let count = state["chapters"].as_array().map_or(0, Vec::len).min(128);
            for i in 0..count {
                let Ok(record) = read_json(&d.join(format!("cache-{i}.json"))) else {
                    continue;
                };
                let file = format!("part-{i}.mp4");
                if let (Some(key), Some(hash)) =
                    (record["clip"].as_str(), record["files"][&file].as_str())
                {
                    if key.len() != 64 || hash.len() != 64 {
                        continue;
                    }
                    clips
                        .0
                        .entry(key.into())
                        .or_insert_with(|| (d.join(file), hash.into()));
                }
            }
        }
        clips
    }

    pub(super) fn restore(&self, key: &str, file: &Path) -> Option<()> {
        let (source, expected) = self.0.get(key)?;
        if !source.symlink_metadata().ok()?.is_file() {
            return None;
        }
        let mut copy = tempfile::NamedTempFile::new_in(file.parent()?).ok()?;
        std::io::copy(&mut fs::File::open(source).ok()?, &mut copy).ok()?;
        if digest(copy.path()).ok()? != *expected {
            return None;
        }
        copy.persist(file).ok()?;
        Some(())
    }
}
