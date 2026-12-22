//! Produce comparable scene fingerprints independently of OS paths and timing.
use noema_ir::{Diagnostic, Result};
use serde_json::json;
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};
fn err(e: impl ToString) -> Diagnostic {
    Diagnostic::error("E_BENCH", "Phase0", e.to_string())
}
fn walk(dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir).map_err(err)? {
        let e = entry.map_err(err)?;
        let ty = e.file_type().map_err(err)?;
        if ty.is_dir() {
            walk(&e.path(), files)?
        } else if ty.is_file() && e.path().extension().is_some_and(|s| s == "noema") {
            files.push(e.path())
        }
    }
    Ok(())
}
fn run() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let dir = PathBuf::from(
        args.next()
            .ok_or_else(|| err("usage: noema-bench CORPUS [--check]"))?,
    );
    let check = args.next().is_some_and(|x| x == "--check");
    let mut files = vec![];
    walk(&dir, &mut files)?;
    files.sort();
    if files.is_empty() {
        return Err(err("empty corpus"));
    }
    let mut report = BTreeMap::new();
    for p in files {
        let result: Result<_> = (|| {
            let s = noema_dsl::parse(&fs::read_to_string(&p).map_err(err)?)?;
            let ir = noema_solver::solve(&s, &BTreeMap::new())?;
            let mut v =
                json!({"hash":ir.content_hash,"duration":ir.duration,"beats":ir.beats.len()});
            if check {
                let c = noema_checker::check(&ir, 12.)?;
                v["first_render_errors"] = json!(c.hard_errors.len());
                v["score"] = json!(c.aesthetic_score);
            }
            Ok(v)
        })();
        match result {
            Ok(v) => {
                report.insert(
                    p.strip_prefix(&dir).unwrap().to_string_lossy().into_owned(),
                    v,
                );
            }
            Err(mut e) => {
                e.message = format!("{}: {}", p.display(), e.message);
                return Err(e);
            }
        }
    }
    println!("{}", serde_json::to_string_pretty(&report).map_err(err)?);
    Ok(())
}
fn main() {
    if let Err(d) = run() {
        eprintln!("{}", serde_json::to_string(&d).unwrap());
        std::process::exit(1)
    }
}
