//! Optional, upright numeric labels anchored to the projected tick marks.
use super::*;
use crate::primitives::Axis;

pub(super) struct TickLabel {
    mark: [Point; 2],
    crossing_offset: Point,
    size: Point,
    draw: Draw,
}

fn tick_text(value: f64, step: f64) -> String {
    if value == 0. {
        return "0".into();
    }
    // Remove multiplication noise (e.g. 3 * 0.1) without rounding adjacent ticks together.
    let rounded = (0..=16)
        .find_map(|digits| {
            let v: f64 = format!("{value:.digits$e}").parse().ok()?;
            ((value - v).abs() <= step * 1e-10).then_some(v)
        })
        .unwrap_or(value);
    if !(0.0001..1e7).contains(&rounded.abs()) {
        format!("{rounded:e}")
    } else {
        rounded.to_string()
    }
}

impl TickLabel {
    pub(super) fn for_axis(
        axis: &Axis,
        step: f64,
        project_point: impl Fn(Point) -> Point,
        item: &str,
        base: &str,
        color: Color,
        assets: &mut Assets,
    ) -> Result<Vec<Self>> {
        let [a, b] = axis.range.map(|v| project_point(axis.point(v, 0.)));
        let length = libm::hypot(b[0] - a[0], b[1] - a[1]);
        if length < 1e-6 {
            return Ok(Vec::new());
        }
        let spacing = length * (step / (axis.range[1] - axis.range[0]));
        // Keep major ticks on multiples of the authored step as camera scale changes.
        let stride = [1., 2., 5., 10., 20., 50., 100., 200.]
            .into_iter()
            .find(|n| spacing * n >= 36.)
            .unwrap_or(200.);
        let name = if axis.vertical { "y" } else { "x" };
        axis.ticks(step)
            .filter(|(index, _)| index % stride == 0.)
            .filter(|&(_, value)| {
                !(axis.vertical
                    && axis.point(value, 0.) == [0., 0.]
                    && axis.intersection == Some(0.))
            })
            .map(|(_, value)| {
                let text = tick_text(value, step);
                let (key, size) = assets.shape(&text, 18., false)?;
                // Put the crossing label beside both axis lines, keeping a shared zero on x.
                let crossing_offset = if axis
                    .intersection
                    .is_some_and(|v| (v - value).abs() <= step * 1e-10)
                {
                    let dir = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
                    let span = (dir[0].abs() * size[0] + dir[1].abs() * size[1]) / 2. + 3.;
                    let shift = if axis.vertical { span } else { -span };
                    dir.map(|d| d * shift)
                } else {
                    [0.; 2]
                };
                let path = format!("{base}/tick/{name}/{text}");
                assets
                    .tick_bindings
                    .entry(path.clone())
                    .or_insert_with(|| TickValue {
                        axis: name.to_owned(),
                        value,
                        text,
                    });
                Ok(Self {
                    crossing_offset,
                    mark: axis.mark(value).map(&project_point),
                    size,
                    draw: draw(
                        item,
                        &path,
                        3,
                        "axis_tick_label",
                        Shape::Asset {
                            key,
                            origin: [0.; 2],
                            scale: 1.,
                        },
                        color,
                        None,
                    ),
                })
            })
            .collect()
    }

    pub(super) fn place(
        self,
        bounds: Rect,
        occupied: &mut Vec<Rect>,
        lines: &[Capsule],
        frame: &mut Frame,
    ) {
        let [a, b] = self.mark;
        let center = [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
        if !inside([center[0], center[1], 0., 0.], bounds) {
            return;
        }
        let len = libm::hypot(a[0] - b[0], a[1] - b[1]);
        if len < 1e-6 {
            return;
        }
        let dir = [(a[0] - b[0]) / len, (a[1] - b[1]) / len];
        let [w, h] = self.size;
        let gap = (dir[0].abs() * w + dir[1].abs() * h) / 2. + 4.;
        let rect_at = |tip: Point, sign: f64| {
            [
                tip[0] + dir[0] * gap * sign - w / 2. + self.crossing_offset[0],
                tip[1] + dir[1] * gap * sign - h / 2. + self.crossing_offset[1],
                w,
                h,
            ]
        };
        let mut rect = rect_at(a, 1.);
        if !inside(rect, bounds) {
            rect = rect_at(b, -1.);
        }
        if !inside(rect, bounds)
            || occupied.iter().any(|&r| intersects(rect, r, 5.))
            || lines
                .iter()
                .any(|&(a, b, w)| capsule_sdf(rect, a, b, w) < 2.)
        {
            return;
        }
        let mut draw = self.draw;
        if let Shape::Asset { origin, .. } = &mut draw.shape {
            *origin = [rect[0], rect[1]];
        }
        occupied.push(rect);
        frame.insert(draw.id.clone(), draw);
    }
}
