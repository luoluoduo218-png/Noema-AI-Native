use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::sync::OnceLock;
use typst::{
    diag::{FileError, FileResult},
    foundations::{Bytes, Datetime},
    syntax::{FileId, Source},
    text::{Font, FontBook},
    utils::LazyHash,
    Library, World,
};

const MANIFEST: &str = include_str!("../../../fonts/manifest.toml");
const MATH: &[u8] = include_bytes!("../../../fonts/NewCMMath-Regular.otf");
const CJK: &[u8] = include_bytes!("../../../fonts/NotoSansCJKsc-Regular.otf");

pub fn font_manifest_sha256() -> String {
    format!("{:x}", Sha256::digest(MANIFEST))
}

#[derive(Deserialize)]
struct Manifest {
    font: Vec<FontEntry>,
}
#[derive(Deserialize)]
struct FontEntry {
    file: String,
    sha256: String,
}

pub struct Resources {
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    library: LazyHash<Library>,
}
impl Resources {
    pub fn get() -> Result<&'static Self, String> {
        static RESOURCES: OnceLock<Result<Resources, String>> = OnceLock::new();
        RESOURCES
            .get_or_init(|| {
                let manifest: Manifest =
                    toml::from_str(MANIFEST).map_err(|e| format!("invalid font manifest: {e}"))?;
                let mut fonts = Vec::new();
                for entry in manifest.font {
                    let data = match entry.file.as_str() {
                        "NewCMMath-Regular.otf" => MATH,
                        "NotoSansCJKsc-Regular.otf" => CJK,
                        unknown => return Err(format!("unbundled font: {unknown}")),
                    };
                    if format!("{:x}", Sha256::digest(data)) != entry.sha256 {
                        return Err(format!("font SHA-256 mismatch: {}", entry.file));
                    }
                    fonts.push(
                        Font::new(Bytes::new(data), 0)
                            .ok_or_else(|| format!("invalid font: {}", entry.file))?,
                    );
                }
                Ok(Resources {
                    book: LazyHash::new(FontBook::from_fonts(&fonts)),
                    fonts,
                    library: LazyHash::new(Library::default()),
                })
            })
            .as_ref()
            .map_err(Clone::clone)
    }
}
pub struct LayoutWorld {
    pub source: Source,
    pub resources: &'static Resources,
}
impl World for LayoutWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.resources.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        &self.resources.book
    }
    fn main(&self) -> FileId {
        self.source.id()
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.source.id() {
            Ok(self.source.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }
    fn file(&self, _: FileId) -> FileResult<Bytes> {
        Err(FileError::AccessDenied)
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.resources.fonts.get(index).cloned()
    }
    fn today(&self, _: Option<i64>) -> Option<Datetime> {
        None
    }
}
