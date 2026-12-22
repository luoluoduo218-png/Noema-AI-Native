//! Offline Typst shaping and source-addressed vector assets.
pub mod color;
mod extract;
mod source;
mod world;
pub use world::font_manifest_sha256;

use noema_ir::Asset;
use std::collections::BTreeMap;
use typst::{layout::PagedDocument, syntax::Source};
use world::{LayoutWorld, Resources};

pub fn layout_math(formula: &str, size_vu: f64) -> Result<Asset, String> {
    layout_math_with_aliases(formula, size_vu, &BTreeMap::new())
}
/// Alias substitution only affects visual math and keeps the original source spans.
pub fn layout_math_with_aliases(
    formula: &str,
    size_vu: f64,
    aliases: &BTreeMap<String, String>,
) -> Result<Asset, String> {
    layout(formula, size_vu, true, aliases)
}
pub fn layout_text(text: &str, size_vu: f64) -> Result<Asset, String> {
    layout(text, size_vu, false, &BTreeMap::new())
}

fn layout(
    input: &str,
    size: f64,
    math: bool,
    aliases: &BTreeMap<String, String>,
) -> Result<Asset, String> {
    if input.trim().is_empty() {
        return Ok(Asset {
            width: 0.,
            height: 0.,
            parts: vec![],
        });
    }
    let doc = source::Document::build(input, size, math, aliases)?;
    let world = LayoutWorld {
        source: Source::detached(doc.text.clone()),
        resources: Resources::get()?,
    };
    let compiled = typst::compile::<PagedDocument>(&world)
        .output
        .map_err(|errors| {
            errors
                .iter()
                .map(|d| d.message.to_string())
                .collect::<Vec<_>>()
                .join("; ")
        })?;
    if compiled.pages.len() != 1 {
        return Err("typesetting must produce a single frame".into());
    }
    extract::asset(&compiled.pages[0].frame, &world.source, &doc, input)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chinese_and_latin_produce_distinct_pinned_outlines() {
        let a = layout_text("\u{7279}\u{5f81}\u{5411}\u{91cf} A", 32.).unwrap();
        assert!(a.width > 90. && a.parts.len() >= 5);
        assert_ne!(a.parts[0].path, a.parts[1].path);
        assert_eq!(
            a,
            layout_text("\u{7279}\u{5f81}\u{5411}\u{91cf} A", 32.).unwrap()
        );
    }
    #[test]
    fn radicals_and_fraction_bars_have_source_owners() {
        let s = "sqrt(@x)/(@v + @v)";
        let a = layout_math(s, 40.).unwrap();
        let structures: Vec<_> = a.parts.iter().filter(|p| p.structural).collect();
        assert!(structures.len() >= 2, "{structures:?}");
        assert!(structures
            .iter()
            .all(|p| p.source.is_some() && !p.node.starts_with("ast/root")));
        let spans: std::collections::BTreeSet<_> =
            a.parts.iter().filter_map(|p| p.source).collect();
        assert!(
            spans.contains(&[10, 12]) && spans.contains(&[15, 17]),
            "{spans:?}"
        );
    }
    #[test]
    fn dim_preserves_readable_text() {
        for c in [
            [41, 98, 255, 255],
            [252, 218, 56, 255],
            [129, 225, 189, 255],
        ] {
            let bg = [10, 19, 31, 255];
            let c = color::dim(c, bg, true);
            assert!(color::contrast(c, bg) >= 4.5 && color::apca(c, bg).abs() >= 60.);
        }
        assert!((color::contrast([255; 4], [0, 0, 0, 255]) - 21.).abs() < 1e-7);
    }
}
