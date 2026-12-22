use crate::panels::Panel;
use crate::{draw, palette, Frame};
use noema_ir::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
struct Glyph {
    key: String,
    symbol: String,
    dx: f64,
    occurrence: usize,
}
#[derive(Clone)]
struct Equation {
    width: f64,
    height: f64,
    equal: Option<f64>,
    glyphs: Vec<Glyph>,
}
#[derive(Default)]
pub struct Assets {
    pub tick_bindings: BTreeMap<String, TickValue>,
    pub pool: BTreeMap<String, Asset>,
    shaped: BTreeMap<(bool, String, u64), String>,
    equations: BTreeMap<String, Equation>,
    aliases: BTreeMap<String, String>,
    readouts: BTreeMap<String, Equation>,
}
impl Assets {
    pub fn new(scene: &SemanticScene) -> Self {
        let aliases = scene
            .world
            .iter()
            .filter_map(|(id, binding)| match &binding.value {
                Value::Expression(label) => id
                    .strip_prefix("!display:")
                    .map(|symbol| (symbol.to_owned(), label.clone())),
                _ => None,
            })
            .collect();
        Self {
            aliases,
            ..Default::default()
        }
    }
    pub fn shape(&mut self, text: &str, size: f64, math: bool) -> Result<(String, Point)> {
        let lookup = (math, text.to_string(), size.to_bits());
        if let Some(key) = self.shaped.get(&lookup) {
            let a = &self.pool[key];
            return Ok((key.clone(), [a.width, a.height]));
        }
        let a = if math {
            noema_math_layout::layout_math_with_aliases(text, size, &self.aliases)
        } else {
            noema_math_layout::layout_text(text, size)
        }
        .map_err(|s| {
            Diagnostic::error("E_TYPESET", "Pass1_Typesetting", format!("{text:?}: {s}"))
        })?;
        let key = blake3::hash(format!("{math}/{size}/{text}").as_bytes())
            .to_hex()
            .to_string();
        let dim = [a.width, a.height];
        self.pool.insert(key.clone(), a);
        self.shaped.insert(lookup, key.clone());
        Ok((key, dim))
    }
    pub fn contour_digits(&mut self) -> Result<(String, Point)> {
        let zero = format!("{CONTOUR_FONT}/0");
        if !self.pool.contains_key(&zero) {
            for c in CONTOUR_DIGITS.chars() {
                let (key, _) = self.shape(&c.to_string(), 22., false)?;
                self.pool
                    .insert(format!("{CONTOUR_FONT}/{c}"), self.pool[&key].clone());
            }
        }
        let a = &self.pool[&zero];
        Ok((zero, [a.width, a.height]))
    }

    fn equation(&mut self, input: &str) -> Result<Equation> {
        if let Some(e) = self.equations.get(input) {
            return Ok(e.clone());
        }
        let (key, _) = self.shape(input, 48., true)?;
        let mut a = self.pool[&key].clone();
        let mut eq = Equation {
            width: a.width,
            height: a.height,
            equal: None,
            glyphs: vec![],
        };
        // Typographic advance boxes may exclude tall accents and descenders.
        // Enclose the actual outlines before computing spacing and column scale.
        let (mut top, mut bottom) = (0_f64, a.height);
        for part in &mut a.parts {
            map_points(&mut part.path, |p| {
                top = top.min(p[1]);
                bottom = bottom.max(p[1]);
            });
        }
        eq.height = bottom - top;
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        for (index, mut part) in a.parts.into_iter().enumerate() {
            let mut left = f64::INFINITY;
            let mut right = f64::NEG_INFINITY;
            map_points(&mut part.path, |p| {
                left = left.min(p[0]);
                right = right.max(p[0]);
            });
            if !left.is_finite() {
                continue;
            }
            map_points(&mut part.path, |p| {
                p[0] -= left;
                p[1] -= top;
            });
            let token = part.source.and_then(|[a, b]| input.get(a..b)).unwrap_or("");
            let symbol = token.trim().trim_start_matches('@').to_owned();
            if token.contains('=') && eq.equal.is_none() {
                eq.equal = Some(left);
            }
            let sub = format!("{key}/{index}");
            self.pool.insert(
                sub.clone(),
                Asset {
                    width: right - left,
                    height: eq.height,
                    parts: vec![part],
                },
            );
            let count = seen.entry(symbol.clone()).or_default();
            eq.glyphs.push(Glyph {
                key: sub,
                symbol,
                dx: left,
                occurrence: *count,
            });
            *count += 1;
        }
        self.equations.insert(input.into(), eq.clone());
        Ok(eq)
    }
    // Shape the number alphabet on the same baseline as the display alias and equals sign.
    // The last glyph in the resulting row anchors the evaluator's variable-length value.
    fn readout(
        &mut self,
        id: &str,
        label: &str,
        values: impl Iterator<Item = f64>,
        integer: bool,
    ) -> Result<Equation> {
        if let Some(e) = self.readouts.get(id) {
            return Ok(e.clone());
        }
        const SAMPLE: &str = "0123456789.0-0";
        let mut eq = self.equation(&format!("{label} == {SAMPLE}"))?;
        let split = eq.glyphs.len().checked_sub(SAMPLE.len()).ok_or_else(|| {
            Diagnostic::error(
                "E_TYPESET",
                "Pass1_Typesetting",
                "could not shape numeric readout alphabet",
            )
        })?;
        let alphabet = eq.glyphs.split_off(split);
        let mut anchor = alphabet[0].clone();
        let mut advances = BTreeMap::new();
        for (c, glyph) in SAMPLE.chars().zip(alphabet) {
            if advances.contains_key(&c) {
                continue;
            }
            let (_, size) = self.shape(&c.to_string(), 48., true)?;
            let mut asset = self.pool[&glyph.key].clone();
            let bearing = (size[0] - asset.width) / 2.;
            if c == '0' {
                anchor.dx -= bearing;
            }
            for part in &mut asset.parts {
                map_points(&mut part.path, |p| p[0] += bearing);
            }
            asset.width = size[0];
            self.pool.insert(format!("{}/{c}", anchor.key), asset);
            advances.insert(c, size[0]);
        }
        let width = values
            .map(|v| {
                let s = if integer {
                    format!("{:.0}", v.round())
                } else {
                    format!("{v:.2}")
                };
                s.chars().map(|c| advances[&c]).sum::<f64>()
            })
            .fold(0., f64::max);
        eq.width = anchor.dx + width;
        eq.glyphs.push(anchor);
        self.readouts.insert(id.into(), eq.clone());
        Ok(eq)
    }
    pub fn hud(
        &mut self,
        scene: &SemanticScene,
        panel: &Panel,
        items: &[&str],
        out: &mut Frame,
        row_anchors: &mut BTreeMap<String, f64>,
        occupied: &mut Vec<Rect>,
        parameters: &crate::parameters::Tracks,
    ) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let r = panel.rect;
        let mut rows = Vec::new();
        for &id in items {
            if let Some(pointer) = id.strip_prefix("!index_of:") {
                let Some(Value::Discrete(DiscreteRecipe::Pointer { index, .. })) =
                    scene.world.get(pointer).map(|e| &e.value)
                else {
                    return Err(Diagnostic::error(
                        "E_SLOT_ENTITY",
                        "Pass4_SpatialLayout",
                        format!("index_of requires a declared pointer, got '{pointer}'."),
                    ));
                };
                let constant = index.expression.parse::<f64>().ok();
                let values = parameters
                    .get(&index.expression)
                    .into_iter()
                    .flat_map(|p| std::iter::once(p.initial).chain(p.spans.iter().map(|s| s.to)))
                    .chain(constant);
                let label = format!("index(@{pointer})");
                rows.push((id, self.readout(id, &label, values, true)?));
                continue;
            }
            if let Some(Value::Readout(program)) = scene.world.get(id).map(|e| &e.value) {
                if let Some(row) = self.readouts.get(id) {
                    rows.push((id, row.clone()));
                    continue;
                }
                let vars = parameters
                    .iter()
                    .map(|(k, tr)| (k.clone(), tr.initial))
                    .collect();
                let initial = program
                    .value(&vars)
                    .map_err(|m| Diagnostic::error("E_READOUT", "Pass1_Math", m))?;
                // Reserve a stable width over sweeps, including interior extrema
                // of nonlinear readouts, instead of sizing from the first value.
                let samples = parameters
                    .values()
                    .flat_map(|tr| &tr.spans)
                    .flat_map(|span| {
                        (0..=40).map(move |i| span.start + (span.end - span.start) * i as f64 / 40.)
                    })
                    .take(32768)
                    .filter_map(|time| {
                        let vars = parameters
                            .iter()
                            .map(|(k, tr)| (k.clone(), tr.at(time)))
                            .collect();
                        program.value(&vars).ok().filter(|x| x.is_finite())
                    });
                rows.push((
                    id,
                    self.readout(
                        id,
                        &format!("@{id}"),
                        [initial, -9999.99].into_iter().chain(samples),
                        false,
                    )?,
                ));
                continue;
            }
            if let Some(p) = parameters.get(id) {
                let values = std::iter::once(p.initial).chain(p.spans.iter().map(|s| s.to));
                rows.push((id, self.readout(id, &format!("@{id}"), values, false)?));
                continue;
            }
            let note = id.strip_prefix("!note:").and_then(|s| s.split_once(':'));
            let source = if let Some((_, raw)) = note {
                serde_json::from_str::<String>(raw)
                    .map_err(|e| Diagnostic::error("E_NOTE", "Pass1_Typesetting", e.to_string()))?
            } else if let Some(eq) = scene.equations.get(id) {
                eq.clone()
            } else if let Some(entity) = scene.world.get(id) {
                match &entity.value {
                    Value::Matrix(m)
                    | Value::Tensor {
                        components: Some(m),
                        ..
                    } => format!(
                        "@{id} = mat({})",
                        m.iter()
                            .map(|r| r.iter().map(f64::to_string).collect::<Vec<_>>().join(","))
                            .collect::<Vec<_>>()
                            .join(";")
                    ),
                    Value::Scalar(v) => format!("@{id} = {v}"),
                    Value::Expression(s) | Value::Symbolic { expression: s, .. } => s.clone(),
                    _ => id.to_string(),
                }
            } else if id.starts_with('"') && id.ends_with('"') {
                id.trim_matches('"').into()
            } else {
                return Err(Diagnostic::error(
                    "E_SLOT_ENTITY",
                    "Pass4_SpatialLayout",
                    format!("Unknown slot item '{id}'."),
                ));
            };
            if id.starts_with('"') || note.is_some() {
                let size = if note.is_some() { 30. } else { 48. };
                let (key, dim) = self.shape(&source, size, false)?;
                rows.push((
                    id,
                    Equation {
                        width: dim[0],
                        height: dim[1],
                        equal: None,
                        glyphs: vec![Glyph {
                            key,
                            symbol: id.into(),
                            dx: 0.,
                            occurrence: 0,
                        }],
                    },
                ));
            } else {
                rows.push((id, self.equation(&source)?));
            }
        }
        let left = rows.iter().filter_map(|(_, e)| e.equal).fold(0., f64::max);
        let right = rows
            .iter()
            .map(|(_, e)| e.width - e.equal.unwrap_or(0.))
            .fold(0., f64::max);
        let total_height = rows.iter().map(|(_, e)| e.height).sum::<f64>();
        // Preserve the normal gap when possible. Reduce it before shrinking
        // the entire column, while retaining separation between rows.
        let spaces = rows.len().saturating_sub(1) as f64;
        let gap = if spaces > 0. {
            ((r[3] - 32. - total_height) / spaces).clamp(12., 22.)
        } else {
            22.
        };
        let draw_height = total_height + gap * (rows.len() - 1) as f64;
        let scale = ((r[2] - 38.) / (left + right).max(1.))
            .min((r[3] - 32.) / draw_height.max(1.))
            .min(1.12);
        if scale <= 0.12 {
            return Err(Diagnostic::error(
                "E_PEDAGOGICAL_OVERLOAD",
                "Pass4_SpatialLayout",
                "The equation column cannot accommodate its derivation.",
            ));
        }
        let mut y = r[1] + (r[3] - draw_height * scale) / 2.;
        let equ_x = r[0] + (r[2] - (left + right) * scale) / 2. + left * scale;
        let mut note_floor = r[1] + 12.;
        let mut height_left = draw_height;
        for (id, e) in rows {
            let note = id.strip_prefix("!note:").and_then(|s| s.split_once(':'));
            let row_y = if let Some((equation, _)) = note {
                let pos = row_anchors
                    .get(equation)
                    .copied()
                    .map_or(y, |center| center - e.height * scale / 2.);
                let max_bottom = (r[1] + r[3] - height_left * scale - 12.).max(note_floor);
                let start = pos.clamp(note_floor, max_bottom);
                note_floor = start + (e.height + gap) * scale;
                start
            } else {
                row_anchors.insert(id.to_owned(), y + e.height * scale / 2.);
                y
            };
            let x = if let Some(eq) = e.equal {
                equ_x - eq * scale
            } else {
                r[0] + (r[2] - e.width * scale) / 2.
            };
            occupied.push([x, row_y, e.width * scale, e.height * scale]);
            for (g, part) in e.glyphs.iter().enumerate() {
                let symbol = if part.symbol.is_empty() {
                    id
                } else {
                    &part.symbol
                };
                let color = scene
                    .world
                    .get(symbol)
                    .map_or(palette(scene, "text"), |e| palette(scene, &e.role));
                let pointer = id.strip_prefix("!index_of:");
                let value = g + 1 == e.glyphs.len() && self.readouts.contains_key(id);
                let semantic = if !value {
                    "formula"
                } else if pointer.is_some() {
                    "index_readout"
                } else {
                    "parameter_readout"
                };
                let owner = pointer.unwrap_or(if value { id } else { symbol });
                let path = format!("view:{}/eq:{id}/glyph:{g}-{}", panel.name, part.occurrence);
                let d = draw(
                    owner,
                    &path,
                    30,
                    semantic,
                    Shape::Asset {
                        key: part.key.clone(),
                        origin: [x + part.dx * scale, row_y],
                        scale,
                    },
                    color,
                    None,
                );
                out.insert(d.id.clone(), d);
            }
            y += (e.height + gap) * scale;
            height_left -= e.height + gap;
        }
        Ok(())
    }
    pub fn caption(
        &mut self,
        scene: &SemanticScene,
        text: &str,
        viewport: Point,
        out: &mut Frame,
    ) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        let size = 32.;
        let max_width = viewport[0] - 88.;
        let (_, dim) = self.shape(text, size, false)?;
        let mut lines = Vec::new();
        if dim[0] <= max_width {
            lines.push(text.to_string());
        } else {
            let chars: Vec<_> = text.chars().collect();
            let mut first = 0;
            while first < chars.len() {
                let (mut lo, mut hi) = (first + 1, chars.len() + 1);
                while lo + 1 < hi {
                    let end = lo + (hi - lo) / 2;
                    let s: String = chars[first..end].iter().collect();
                    if self.shape(&s, size, false)?.1[0] <= max_width {
                        lo = end;
                    } else {
                        hi = end;
                    }
                }
                let end = if lo < chars.len() {
                    (first + 1..=lo)
                        .rev()
                        .find(|&i| chars[i - 1].is_whitespace())
                        .filter(|i| i - first > (lo - first) / 2)
                        .unwrap_or(lo)
                } else {
                    lo
                };
                lines.push(
                    chars[first..end]
                        .iter()
                        .collect::<String>()
                        .trim()
                        .to_string(),
                );
                first = end;
            }
        }
        let line_h = (84. / lines.len() as f64).min(39.);
        let top = viewport[1] - 60. - line_h * lines.len() as f64 / 2.;
        for (i, s) in lines.iter().enumerate() {
            let (key, dim) = self.shape(s, size, false)?;
            let scale = (line_h / dim[1].max(1.)).min(1.);
            let d = draw(
                "caption",
                &format!("hud/caption/{i}"),
                40,
                "caption",
                Shape::Asset {
                    key,
                    origin: [(viewport[0] - dim[0] * scale) / 2., top + i as f64 * line_h],
                    scale,
                },
                palette(scene, "text"),
                None,
            );
            out.insert(d.id.clone(), d);
        }
        Ok(())
    }
    pub fn finish(mut self, tracks: &[Track], captions: &[CaptionSpan]) -> BTreeMap<String, Asset> {
        let mut used = BTreeSet::new();
        for key in tracks.iter().flat_map(|track| &track.keys) {
            if let Shape::Asset { key: asset, .. } = &key.draw.shape {
                used.insert(asset.clone());
                if key.draw.semantic == "contour_key" {
                    used.extend(
                        CONTOUR_DIGITS
                            .chars()
                            .map(|c| format!("{CONTOUR_FONT}/{c}")),
                    );
                }
                if matches!(
                    key.draw.semantic.as_str(),
                    "parameter_readout" | "index_readout"
                ) {
                    used.extend(READOUT_CHARACTERS.chars().map(|c| format!("{asset}/{c}")));
                }
            }
        }
        for line in captions.iter().flat_map(|span| &span.lines) {
            if let Shape::Asset { key, .. } = &line.shape {
                used.insert(key.clone());
            }
        }
        self.pool.retain(|k, _| used.contains(k.as_str()));
        self.pool
    }
}
fn map_points(ops: &mut [PathOp], mut f: impl FnMut(&mut Point)) {
    for op in ops {
        match op {
            PathOp::Move(p) | PathOp::Line(p) => f(p),
            PathOp::Quad(p, q) => {
                f(p);
                f(q);
            }
            PathOp::Cubic(p, q, r) => {
                f(p);
                f(q);
                f(r);
            }
            PathOp::Close => {}
        }
    }
}
