//! Fast path only for the unextended local scaffold. A record contains no
//! executable path or command. The trusted checkout and canonical film root
//! determine both. Any custom build or inconclusive check goes through Cargo.
use super::*;
use std::{env, process::Command};

pub(super) fn manifest(root: &Path) -> (String, String) {
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR"));
    let id = blake3::hash(root.as_os_str().as_encoded_bytes()).to_hex();
    let name = format!("noema-film-{}", &id[..16]);
    let body=format!("[package]\nname=\"{name}\"\nversion=\"0.1.0\"\nedition=\"2021\"\n[workspace]\n[dependencies]\nnoema-cli={{path={}}}\n",json!(sdk));
    (name, body)
}

fn track(path: &Path, h: &mut blake3::Hasher, author: bool) -> Option<()> {
    let kind = path.symlink_metadata().ok()?.file_type();
    if kind.is_dir() {
        let mut files = fs::read_dir(path)
            .ok()?
            .map(|f| f.map(|f| f.path()))
            .collect::<std::io::Result<Vec<_>>>()
            .ok()?;
        files.sort();
        for p in files {
            track(&p, h, author)?;
        }
    } else if kind.is_file() {
        h.update(blake3::hash(path.as_os_str().as_encoded_bytes()).as_bytes());
        if author {
            // Leave external compile-time files, environment variables and
            // nonstandard module layouts to Cargo's own dependency tracker.
            let src = fs::read_to_string(path).ok()?;
            if src.contains("../")
                || src
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|word| {
                        matches!(
                            word,
                            "include" | "include_str" | "include_bytes" | "option_env" | "env"
                        ) || (word == "path" && src.contains('#'))
                    })
            {
                return None;
            }
            h.update(blake3::hash(src.as_bytes()).as_bytes());
        } else {
            h.update(digest(path).ok()?.as_bytes());
        }
    } else {
        return None;
    }
    Some(())
}
fn configured(path: &Path) -> bool {
    ["config.toml", "config"]
        .iter()
        .any(|s| path.join(s).try_exists().unwrap_or(true))
}

#[derive(PartialEq)]
pub(super) struct Launch {
    pub binary: PathBuf,
    pub code: String,
}
impl Launch {
    pub fn identify(dir: &Path) -> Option<Self> {
        let (name, manifest) = manifest(dir);
        let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).parent()?.parent()?;
        if env::vars_os().any(|(key, _)| {
            let k = key.to_string_lossy();
            (k.starts_with("CARGO") || k.starts_with("RUST"))
                && !matches!(&*k, "CARGO_NET_OFFLINE" | "RUST_LOG" | "RUST_BACKTRACE")
        }) || dir.ancestors().any(|p| configured(&p.join(".cargo")))
            || configured(&PathBuf::from(env::var_os("HOME")?).join(".cargo"))
            || ["build.rs", "rust-toolchain", "src/bin", "src/lib.rs"]
                .iter()
                .any(|file| dir.join(file).exists())
            || fs::read_to_string(dir.join("Cargo.toml")).ok()? != manifest
            || fs::read(dir.join("rust-toolchain.toml")).ok()?
                != fs::read(sdk.join("rust-toolchain.toml")).ok()?
        {
            return None;
        }
        let rustc = PathBuf::from(env::var_os("HOME")?).join(".cargo/bin/rustc");
        let rust = Command::new(rustc)
            .current_dir(dir)
            .env_remove("NOEMA_API_KEY")
            .env_remove("OPENAI_API_KEY")
            .arg("-Vv")
            .output()
            .ok()?;
        if !rust.status.success() {
            return None;
        }
        let mut h = blake3::Hasher::new();
        h.update(engine_id().as_bytes())
            .update(&rust.stdout)
            .update(manifest.as_bytes());
        track(&dir.join("src"), &mut h, true)?;
        // Also detect uninstalled edits to local Rust path dependencies.
        for file in [
            "Cargo.lock",
            "Cargo.toml",
            "rust-toolchain.toml",
            "py/math_symbolic.py",
            "fonts",
        ] {
            track(&sdk.join(file), &mut h, false)?;
        }
        let mut crates = fs::read_dir(sdk.join("crates"))
            .ok()?
            .map(|item| item.map(|e| e.path()))
            .collect::<std::io::Result<Vec<_>>>()
            .ok()?;
        crates.sort();
        for path in crates.into_iter().filter(|p| p.is_dir()) {
            if path.file_name().is_some_and(|p| p == "noema-bench") {
                continue;
            }
            for input in ["Cargo.toml", "src", "build.rs"] {
                let file = path.join(input);
                if file.try_exists().ok()? {
                    track(&file, &mut h, false)?;
                }
            }
        }
        track(&sdk.join("crates/noema-cli/examples/native"), &mut h, false)?;
        Some(Self {
            binary: sdk
                .join("target/release")
                .join(format!("{name}{}", env::consts::EXE_SUFFIX)),
            code: h.finalize().to_hex().to_string(),
        })
    }

    fn receipt(&self, dir: &Path) -> Option<String> {
        revision::hash(&(
            &self.code,
            digest(&dir.join("Cargo.lock")).ok()?,
            digest(&self.binary).ok()?,
        ))
        .ok()
    }
    pub fn fresh(&self, dir: &Path) -> bool {
        fs::read_to_string(self.binary.with_extension("ready"))
            .ok()
            .is_some_and(|saved| self.receipt(dir) == Some(saved))
    }
    pub fn remember(&self, dir: &Path) {
        if let Some(key) = self.receipt(dir) {
            if Self::identify(dir).as_ref() == Some(self) {
                let _ = save(&self.binary.with_extension("ready"), key.as_bytes());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn build_receipt_binds_entry_binary_and_lockfile() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut stamp = Launch {
            binary: root.join("entry"),
            code: "a".into(),
        };
        let lock = root.join("Cargo.lock");
        fs::write(&lock, "first").unwrap();
        fs::write(&stamp.binary, "original").unwrap();
        assert!(!stamp.fresh(root));
        fs::write(
            stamp.binary.with_extension("ready"),
            stamp.receipt(root).unwrap(),
        )
        .unwrap();
        assert!(stamp.fresh(root));
        fs::write(&lock, "second").unwrap();
        assert!(!stamp.fresh(root));
        fs::write(&lock, "first").unwrap();
        fs::write(&stamp.binary, "tampered").unwrap();
        assert!(!stamp.fresh(root));
        fs::write(&stamp.binary, "original").unwrap();
        stamp.code = "b".into();
        assert!(!stamp.fresh(root));
    }
    #[test]
    fn track_nested_source_and_defer_external_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("nested");
        fs::create_dir(&p).unwrap();
        let file = p.join("draw.rs");
        let fingerprint = || {
            let mut h = blake3::Hasher::new();
            track(dir.path(), &mut h, true)?;
            Some(h.finalize())
        };
        fs::write(&file, "fn draw(){}").unwrap();
        let old = fingerprint().unwrap();
        fs::write(&file, "fn move_to(){}").unwrap();
        assert_ne!(old, fingerprint().unwrap());
        for external in [
            "include_bytes ! (file)",
            "env ! (key)",
            "#[path = file] mod x;",
        ] {
            fs::write(&file, external).unwrap();
            assert!(fingerprint().is_none());
        }
    }
}
