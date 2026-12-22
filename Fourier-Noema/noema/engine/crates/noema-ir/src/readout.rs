//! Runtime selection and numeric readouts share the exact parameter clock.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PointerBinding {
    pub index: String,
    pub columns: usize,
    pub cells: usize,
}

impl PointerBinding {
    pub fn valid(&self, parameters: &BTreeMap<String, ParameterTrack>) -> bool {
        if self.columns == 0
            || self.cells == 0
            || self.columns > self.cells
            || !self.cells.is_multiple_of(self.columns)
        {
            return false;
        }
        let allowed = |value: f64| (0. ..=(self.cells - 1) as f64).contains(&value);
        if let Some(track) = parameters.get(&self.index) {
            allowed(track.initial) && track.spans.iter().all(|span| allowed(span.to))
        } else {
            self.index
                .parse::<f64>()
                .is_ok_and(|v| allowed(v) && v.fract() == 0.)
        }
    }
    pub fn index_at(&self, parameters: &BTreeMap<String, ParameterTrack>, t: f64) -> Option<usize> {
        let value = if let Some(track) = parameters.get(&self.index) {
            track.at(t)
        } else {
            self.index.parse().ok()?
        };
        let index = value.round();
        (index >= 0. && index < self.cells as f64).then_some(index as usize)
    }
}

/// The layout track interpolates the first cell's origin and size during panel transitions.
/// Group pointers sharing a cell before placing their arrowheads so each remains visible.
pub fn arrange_pointers(
    draws: &mut [Draw],
    bindings: &BTreeMap<String, PointerBinding>,
    parameters: &BTreeMap<String, ParameterTrack>,
    t: f64,
) {
    if bindings.is_empty() {
        return;
    }
    let mut groups = BTreeMap::<(String, usize), Vec<usize>>::new();
    for (i, d) in draws.iter().enumerate() {
        if d.semantic != "index_pointer" || !matches!(d.shape, Shape::Rect { .. }) {
            continue;
        }
        let Some(binding) = bindings.get(&d.id.math_id) else {
            continue;
        };
        let Some(index) = binding.index_at(parameters, t) else {
            continue;
        };
        let Some((array, _)) = d.id.instance_path.rsplit_once("/pointer:") else {
            continue;
        };
        groups.entry((array.to_owned(), index)).or_default().push(i);
    }
    for ((_, index), members) in groups {
        let count = members.len();
        for (ordinal, i) in members.into_iter().enumerate() {
            let d = &mut draws[i];
            let Shape::Rect {
                rect: [x, y, w, h], ..
            } = d.shape
            else {
                continue;
            };
            let columns = bindings[&d.id.math_id].columns;
            let step = ((w - 4.) / (count + 1) as f64).min(30.);
            let cx = x
                + ((index % columns) as f64 + 0.5) * w
                + (ordinal as f64 - (count - 1) as f64 / 2.) * step;
            let top = y + ((index / columns) as f64 + 0.08) * h;
            let radius = (step * 0.38).min(9.);
            d.shape = Shape::Polyline {
                points: vec![[cx - radius, top], [cx + radius, top], [cx, top + radius]],
                width: 0.,
                closed: true,
                fill: true,
            };
        }
    }
}

pub const READOUT_CHARACTERS: &str = "0123456789.-";

pub(crate) fn readout_text(ir: &ResolvedScene, draw: &Draw, time: f64) -> Option<String> {
    match draw.semantic.as_str() {
        "parameter_readout" => ir
            .read_value(&draw.id.math_id, time)
            .map(|value| format!("{value:.2}")),
        "index_readout" => ir
            .motion
            .pointers
            .get(&draw.id.math_id)
            .and_then(|p| p.index_at(&ir.parameters, time))
            .map(|index| index.to_string()),
        _ => None,
    }
}

pub(crate) fn readout_digits(
    ir: &ResolvedScene,
    draw: &Draw,
    time: f64,
    out: &mut Vec<Draw>,
) -> bool {
    if !matches!(
        draw.semantic.as_str(),
        "parameter_readout" | "index_readout"
    ) {
        return false;
    }
    let text = readout_text(ir, draw, time);
    let Shape::Asset { key, origin, scale } = &draw.shape else {
        return false;
    };
    let Some(text) = text else { return true };
    let mut x = origin[0];
    for (i, c) in text.chars().enumerate() {
        let digit_key = format!("{key}/{c}");
        let Some(asset) = ir.assets.get(&digit_key) else {
            return true;
        };
        let mut digit = draw.clone();
        digit.id.instance_path.push_str(&format!("/{i}"));
        digit.semantic = "readout_digit".into();
        digit.shape = Shape::Asset {
            key: digit_key,
            origin: [x, origin[1]],
            scale: *scale,
        };
        x += asset.width * scale;
        out.push(digit);
    }
    true
}
