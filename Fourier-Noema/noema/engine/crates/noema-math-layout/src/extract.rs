use crate::source::{Document, Scope};
use kurbo::{Affine, BezPath, PathEl, Point, Shape as _, Stroke};
use noema_ir::{Asset, AssetPart, PathOp};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};
use ttf_parser::{GlyphId, OutlineBuilder};
use typst::{
    foundations::Value,
    introspection::{MetadataElem, Tag},
    layout::{Frame, FrameItem},
    syntax::{Source, Span},
    visualize::{CurveItem, Geometry},
};

struct Outline(BezPath);
impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((x as f64, y as f64));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((x as f64, y as f64));
    }
    fn quad_to(&mut self, x: f32, y: f32, a: f32, b: f32) {
        self.0.quad_to((x as f64, y as f64), (a as f64, b as f64));
    }
    fn curve_to(&mut self, x: f32, y: f32, a: f32, b: f32, c: f32, d: f32) {
        self.0.curve_to(
            (x as f64, y as f64),
            (a as f64, b as f64),
            (c as f64, d as f64),
        );
    }
    fn close(&mut self) {
        self.0.close_path();
    }
}
fn q(v: f64) -> f64 {
    (v * 1024.).round() / 1024.
}
fn xy(p: Point) -> [f64; 2] {
    [q(p.x), q(p.y)]
}
fn ops(path: BezPath, tr: Affine) -> Vec<PathOp> {
    (tr * path)
        .elements()
        .iter()
        .map(|el| match *el {
            PathEl::MoveTo(p) => PathOp::Move(xy(p)),
            PathEl::LineTo(p) => PathOp::Line(xy(p)),
            PathEl::QuadTo(a, b) => PathOp::Quad(xy(a), xy(b)),
            PathEl::CurveTo(a, b, c) => PathOp::Cubic(xy(a), xy(b), xy(c)),
            PathEl::ClosePath => PathOp::Close,
        })
        .collect()
}

struct Extract<'a> {
    source: &'a Source,
    doc: &'a Document,
    input: &'a str,
    metadata: BTreeSet<String>,
    parts: Vec<AssetPart>,
    outlines: BTreeMap<(String, u16), BezPath>,
}
impl Extract<'_> {
    fn scope(&self, range: &Range<usize>) -> Option<&Scope> {
        let start = range.start.checked_sub(self.doc.offset)?;
        let end = range.end.checked_sub(self.doc.offset)?;
        self.doc
            .scopes
            .iter()
            .filter(|s| {
                s.range.start <= start && s.range.end >= end && self.metadata.contains(&s.id)
            })
            .min_by_key(|s| (s.range.len(), s.id == "ast/root"))
    }
    fn emit(
        &mut self,
        path: BezPath,
        tr: Affine,
        span: Span,
        offset: usize,
        len: usize,
        structural: bool,
    ) {
        if path.is_empty() {
            return;
        }
        let range = self.source.range(span);
        let scope = range.as_ref().and_then(|r| self.scope(r));
        let owner = scope.map(|s| s.id.as_str()).unwrap_or("ast/root");
        let src = range.and_then(|r| {
            if structural {
                return self.doc.original(r);
            }
            let start = (r.start + offset).min(r.end);
            self.doc.original(start..(start + len.max(1)).min(r.end))
        });
        let node = if structural {
            format!("{owner}/structure")
        } else if let Some([a, b]) = src {
            format!("{owner}/{}@{a}", &self.input.get(a..b).unwrap_or("glyph"))
        } else {
            format!("{owner}/glyph")
        };
        self.parts.push(AssetPart {
            node,
            source: src,
            structural,
            path: ops(path, tr),
        });
    }
    fn visit(&mut self, frame: &Frame, parent: Affine) -> Result<(), String> {
        for (position, item) in frame.items() {
            let tr = parent * Affine::translate((position.x.to_pt(), position.y.to_pt()));
            match item {
                FrameItem::Tag(Tag::Start(content)) => {
                    if let Some(meta) = content.to_packed::<MetadataElem>() {
                        if let Value::Str(s) = &meta.value {
                            self.metadata.insert(s.as_str().to_owned());
                        }
                    }
                }
                FrameItem::Group(group) => {
                    let m = group.transform;
                    self.visit(
                        &group.frame,
                        tr * Affine::new([
                            m.sx.get(),
                            m.ky.get(),
                            m.kx.get(),
                            m.sy.get(),
                            m.tx.to_pt(),
                            m.ty.to_pt(),
                        ]),
                    )?;
                }
                FrameItem::Text(text) => {
                    let mut advance = 0.;
                    let scale = text.size.to_pt() / text.font.units_per_em();
                    for glyph in &text.glyphs {
                        let label = text.text.get(glyph.range()).unwrap_or("");
                        if glyph.id == 0 && !label.trim().is_empty() {
                            return Err(format!("pinned fonts do not cover {label:?}"));
                        }
                        let key = (text.font.info().family.clone(), glyph.id);
                        let path = self
                            .outlines
                            .entry(key)
                            .or_insert_with(|| {
                                let mut builder = Outline(BezPath::new());
                                text.font
                                    .ttf()
                                    .outline_glyph(GlyphId(glyph.id), &mut builder);
                                builder.0
                            })
                            .clone();
                        let origin = advance + glyph.x_offset.at(text.size).to_pt();
                        let mt = tr
                            * Affine::translate((origin, 0.))
                            * Affine::scale_non_uniform(scale, -scale);
                        let structural = label == "√"
                            || label.chars().any(|c| "()[]{}⌊⌋⌈⌉".contains(c))
                                && self
                                    .source
                                    .range(glyph.span.0)
                                    .and_then(|r| self.scope(&r))
                                    .is_some_and(|s| s.id != "ast/root");
                        self.emit(
                            path,
                            mt,
                            glyph.span.0,
                            glyph.span.1 as usize,
                            label.len(),
                            structural,
                        );
                        advance += glyph.x_advance.at(text.size).to_pt();
                    }
                }
                FrameItem::Shape(shape, span) => {
                    let p = |v: typst::layout::Point| Point::new(v.x.to_pt(), v.y.to_pt());
                    let mut path = BezPath::new();
                    match &shape.geometry {
                        Geometry::Line(v) => {
                            path.move_to(Point::ORIGIN);
                            path.line_to(p(*v));
                        }
                        Geometry::Rect(sz) => {
                            path =
                                kurbo::Rect::new(0., 0., sz.x.to_pt(), sz.y.to_pt()).to_path(0.01);
                        }
                        Geometry::Curve(curve) => {
                            for el in &curve.0 {
                                match *el {
                                    CurveItem::Move(v) => path.move_to(p(v)),
                                    CurveItem::Line(v) => path.line_to(p(v)),
                                    CurveItem::Cubic(a, b, c) => path.curve_to(p(a), p(b), p(c)),
                                    CurveItem::Close => path.close_path(),
                                }
                            }
                        }
                    }
                    if shape.fill.is_some() {
                        self.emit(path.clone(), tr, *span, 0, 0, true);
                    }
                    if let Some(pen) = &shape.stroke {
                        let cap = match pen.cap {
                            typst::visualize::LineCap::Butt => kurbo::Cap::Butt,
                            typst::visualize::LineCap::Round => kurbo::Cap::Round,
                            typst::visualize::LineCap::Square => kurbo::Cap::Square,
                        };
                        let style = Stroke::new(pen.thickness.to_pt()).with_caps(cap);
                        self.emit(
                            kurbo::stroke(path, &style, &Default::default(), 1. / 1024.),
                            tr,
                            *span,
                            0,
                            0,
                            true,
                        );
                    }
                }
                FrameItem::Image(..) => {
                    return Err("image item outside the vector math layout contract".into())
                }
                FrameItem::Link(..) | FrameItem::Tag(Tag::End(..)) => {}
            }
        }
        Ok(())
    }
}
pub fn asset(frame: &Frame, source: &Source, doc: &Document, input: &str) -> Result<Asset, String> {
    let mut ex = Extract {
        source,
        doc,
        input,
        metadata: BTreeSet::new(),
        parts: vec![],
        outlines: BTreeMap::new(),
    };
    ex.visit(frame, Affine::IDENTITY)?;
    Ok(Asset {
        width: q(frame.width().to_pt()),
        height: q(frame.height().to_pt()),
        parts: ex.parts,
    })
}
