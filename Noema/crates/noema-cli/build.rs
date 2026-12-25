//! A cache namespace for the production library, independent of the CLI and MCP.
use std::{env, fs, path::Path, process::Command};
fn track(path: &Path, hash: &mut blake3::Hasher) {
    if path.is_dir() {
        let mut files = fs::read_dir(path)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect::<Vec<_>>();
        files.sort();
        for file in files {
            track(&file, hash);
        }
    } else if path.extension().is_some_and(|s| {
        s == "rs" || s == "json" || s == "toml" || s == "lock" || s == "otf" || s == "py"
    }) {
        hash.update(path.to_str().unwrap().replace('\\', "/").as_bytes());
        hash.update(blake3::hash(&fs::read(path).unwrap()).as_bytes());
    }
}
fn main() {
    let mut hash = blake3::Hasher::new();
    for file in [
        "build.rs",
        "Cargo.toml",
        "../../Cargo.toml",
        "../../Cargo.lock",
        "../../py/math_symbolic.py",
        "../../fonts",
        "src/lib.rs",
        "src/project",
        "src/layout_cache.rs",
        "src/contact.rs",
        "src/review.rs",
        "../noema-ir/src",
        "../noema-math/src",
        "../noema-math-layout/src",
        "../noema-dsl/src",
        "../noema-checker/src",
        "../noema-solver/src",
        "../noema-render/src",
    ] {
        println!("cargo:rerun-if-changed={file}");
        track(Path::new(file), &mut hash);
        if let Some(name) = file.strip_suffix("/src") {
            let manifest = format!("{name}/Cargo.toml");
            println!("cargo:rerun-if-changed={manifest}");
            track(Path::new(&manifest), &mut hash);
        }
    }
    let rustc = Command::new(env::var_os("RUSTC").unwrap())
        .arg("-Vv")
        .output()
        .unwrap();
    assert!(rustc.status.success());
    hash.update(&rustc.stdout);
    for key in [
        "TARGET",
        "PROFILE",
        "OPT_LEVEL",
        "DEBUG",
        "CARGO_FEATURE_GPU",
        "CARGO_ENCODED_RUSTFLAGS",
        "CARGO_CFG_TARGET_FEATURE",
    ] {
        hash.update(format!("{key}={:?}", env::var_os(key)).as_bytes());
    }
    println!(
        "cargo:rustc-env=NOEMA_ENGINE_ID={}",
        hash.finalize().to_hex()
    );
}
