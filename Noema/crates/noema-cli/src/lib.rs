//! Shared production engine for the CLI, MCP and compiled local films.
use noema_ir::{Diagnostic, Rect, ResolvedScene, Result};
use std::{io::Write, path::Path};
pub mod contact;
pub mod layout_cache;
pub mod project;
pub use noema_ir as ir;
pub use noema_math as math;
pub use noema_math_layout as layout;
pub use noema_render as render;
pub use project::native;
pub use serde_json;
pub fn fail(msg: impl Into<String>) -> Diagnostic {
    Diagnostic::error("E_IO", "CLI", msg)
}
pub fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| fail(e.to_string()))?;
    file.write_all(bytes).map_err(|e| fail(e.to_string()))?;
    file.persist(path).map_err(|e| fail(e.to_string()))?;
    Ok(())
}

/// Register compiled, trusted callbacks. The job format itself cannot run code.
#[macro_export]
macro_rules! film {
    ($($scene:ident $(=> $measure:ident)?),+ $(,)?) => {
        $(mod $scene;)+
        fn main() {
            // Cargo tracks this per film crate. Copies with the same package
            // name must re-link their own entry even when mtimes are identical.
            let _ = option_env!("NOEMA_FILM_ROOT");
            if let Ok(expected) = std::env::var("NOEMA_FILM_CODE") {
                if option_env!("NOEMA_FILM_CODE") != Some(expected.as_str()) {
                    eprintln!("native build changed during launch, repeat the command");
                    std::process::exit(1);
                }
            }
            $crate::native::measured_entry(env!("CARGO_MANIFEST_DIR"), &[
                $((stringify!($scene), include_bytes!(concat!(stringify!($scene),".rs")), $scene::draw)),+
            ],&[$($( (stringify!($scene), $scene::$measure), )?)+]);
        }
    };
}
