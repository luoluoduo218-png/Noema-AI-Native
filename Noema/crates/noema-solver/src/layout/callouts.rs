//! Choose a readable box and both leader segments together, in logical panel units.
use super::{Layout, Previous};
use crate::{
    assets::Assets,
    draw,
    geometry::{capsule_sdf, centre, inside, intersects, Capsule},
    palette,
    panels::Panel,
    Frame,
};
use noema_ir::{
    callout::{anchor, distance, visible_edges, Edge},
    *,
};

pub(crate) struct Callout {
    pub base: String,
    pub binding: CalloutBinding,
    spec: CalloutSpec,
    cue: String,
}

fn error(code: &str, beat: &Beat, cue: &str, target: &str, view: &str, reason: &str) -> Diagnostic {
    let mut d = Diagnostic::error(
        code,
        "Pass4_SpatialLayout",
        format!("callout on '{target}' in view '{view}', cue '{cue}': {reason}"),
    );
    d.beat_id = Some(beat.id.clone());
    for (name, value) in [("cue", cue), ("target", target), ("view", view)] {
        d.metrics.insert(name.into(), value.into());
    }
    d
}

pub(crate) fn bind(
    scene: &SemanticScene,
    beat: &Beat,
    panels: &[Panel],
    times: &[CueTime],
    beat_end: f64,
) -> Result<Vec<Callout>> {
    let mut specs = Vec::new();
    for (cue, time) in beat.cues.iter().zip(times) {
        for (index, action) in cue
            .actions
            .iter()
            .enumerate()
            .filter(|(_, a)| a.kind == "callout")
        {
            let spec = action.callout.as_ref().ok_or_else(|| {
                Diagnostic::error(
                    "E_CALLOUT_TARGET",
                    "Pass4_SpatialLayout",
                    "callout requires a specification",
                )
            })?;
            let target = action.targets.first().map(String::as_str).unwrap_or("");
            let matches: Vec<_> = panels
                .iter()
                .filter(|p| spec.view.as_ref().is_none_or(|v| v == &p.name))
                .flat_map(|p| {
                    p.items
                        .iter()
                        .filter(move |id| *id == target)
                        .map(move |_| p)
                })
                .collect();
            let view = spec.view.as_deref().unwrap_or("auto");
            let [panel] = matches.as_slice() else {
                let reason = if matches.is_empty() {
                    "target has no instance here. Select a view containing the target."
                } else {
                    "target has multiple instances. Use view: <slot> and place it once in that slot."
                };
                return Err(error("E_CALLOUT_VIEW", beat, &cue.id, target, view, reason));
            };
            let supported = match scene.world.get(target).map(|e| &e.value) {
                Some(Value::SurfaceCurve(_)) => !panel.items.iter().any(|id| {
                    matches!(
                        scene.world.get(id).map(|e| &e.value),
                        Some(Value::Mesh { .. })
                    )
                }),
                Some(
                    Value::Vector(_)
                    | Value::Polyline(_)
                    | Value::Geometry(_)
                    | Value::Procedural { .. }
                    | Value::CurveBundle(_)
                    | Value::ContourView { .. }
                    | Value::Region { .. }
                    | Value::Field { .. },
                ) => true,
                _ => false,
            };
            if !supported {
                return Err(error("E_CALLOUT_TARGET",beat,&cue.id,target,&panel.name,"a visible 2D outline is required. Mesh surfaces and depth-occluded 3D curves have no supported attachment contour."));
            }
            let [x, y, w, h] = panel.rect;
            let instance = format!("view:{}/{target}/0", panel.name);
            specs.push(Callout {
                base: format!(
                    "{instance}/annotation/callout/{}/{}/{index}",
                    beat.id, cue.id
                ),
                binding: CalloutBinding {
                    target_instance: instance,
                    target: target.into(),
                    view: panel.name.clone(),
                    text: spec.text.clone(),
                    clip: [x + 9., y + 9., w - 18., h - 18.],
                    start: time.start,
                    end: time.end,
                    beat_end,
                },
                spec: spec.clone(),
                cue: cue.id.clone(),
            });
        }
    }
    specs.sort_by(|a, b| a.base.cmp(&b.base));
    Ok(specs)
}

struct TextBox {
    rows: Vec<(String, Point)>,
    size: Point,
}
fn wrap(text: &str, limit: f64, assets: &mut Assets) -> Result<Option<TextBox>> {
    let mut rows = Vec::new();
    let mut width = 0_f64;
    let mut height = 0.;
    for line in text.trim().lines() {
        let mut s = line.trim();
        while !s.is_empty() {
            let mut shaped = assets.shape(s, 26., false)?;
            let mut end = s.len();
            if shaped.1[0] > limit {
                let ends: Vec<_> = s.char_indices().map(|(i, c)| i + c.len_utf8()).collect();
                let (mut lo, mut hi) = (0, ends.len());
                while lo < hi {
                    let i = lo + (hi - lo) / 2;
                    if assets.shape(&s[..ends[i]], 26., false)?.1[0] <= limit {
                        lo = i + 1;
                    } else {
                        hi = i;
                    }
                }
                if lo == 0 {
                    return Ok(None);
                }
                end = ends[lo - 1];
                if let Some((space, _)) = s[..end]
                    .char_indices()
                    .rev()
                    .find(|&(i, c)| i > 0 && c.is_whitespace())
                {
                    end = space;
                }
                shaped = assets.shape(s[..end].trim_end(), 26., false)?;
            }
            width = width.max(shaped.1[0]);
            height += shaped.1[1] + 3.;
            rows.push(shaped);
            s = s[end..].trim_start();
        }
    }
    Ok((!rows.is_empty()).then_some(TextBox {
        rows,
        size: [width, height - 3.],
    }))
}

fn cross(a: Point, b: Point, c: Point) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn crosses(a: Point, b: Point, c: Point, d: Point) -> bool {
    // Leaders attached to the same point can meet at that endpoint.
    let (s, t, u, v) = (
        cross(a, b, c),
        cross(a, b, d),
        cross(c, d, a),
        cross(c, d, b),
    );
    if s.abs() < 1e-7 && t.abs() < 1e-7 {
        let axis = usize::from((b[1] - a[1]).abs() > (b[0] - a[0]).abs());
        return a[axis].max(b[axis]).min(c[axis].max(d[axis]))
            - a[axis].min(b[axis]).max(c[axis].min(d[axis]))
            > 1.;
    }
    s * t < -1e-7 && u * v < -1e-7
}
fn contains(poly: &[Point], p: Point) -> bool {
    let mut inside = false;
    for (&a, &b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
    }
    inside
}

#[derive(Default)]
struct Obstacles {
    rects: Vec<Rect>,
    strokes: Vec<Capsule>,
    leaders: Vec<[Point; 2]>,
    fills: Vec<Vec<Point>>,
}

impl Obstacles {
    fn add(&mut self, d: &Draw, assets: &Assets) {
        match &d.shape {
            Shape::Asset { key, origin, scale } => {
                if let Some(a) = assets.pool.get(key) {
                    self.rects
                        .push([origin[0], origin[1], a.width * scale, a.height * scale]);
                }
            }
            Shape::Line { a, b, .. } if d.semantic == "leader" => self.leaders.push([*a, *b]),
            Shape::Line { a, b, width }
                if matches!(d.semantic.as_str(), "vector" | "curve" | "graph_edge") =>
            {
                self.strokes.push((*a, *b, width / 2.))
            }
            Shape::Polyline {
                points, fill: true, ..
            } => self.fills.push(points.clone()),
            Shape::Polyline {
                points,
                width,
                closed,
                ..
            } if matches!(d.semantic.as_str(), "curve" | "field" | "trace") => {
                self.strokes
                    .extend(points.windows(2).map(|p| (p[0], p[1], width / 2.)));
                if *closed && points.len() > 2 {
                    self.strokes
                        .push((points[points.len() - 1], points[0], width / 2.));
                }
            }
            Shape::SurfaceCurve { points, width, .. } => self.strokes.extend(
                points
                    .windows(2)
                    .map(|p| ([p[0][0], p[0][1]], [p[1][0], p[1][1]], width / 2.)),
            ),
            Shape::Circle { center, radius } => self.strokes.push((*center, *center, *radius)),
            _ => {}
        }
    }
    fn score(&self, r: Rect, path: [Point; 3]) -> Option<f64> {
        let [a, b, c] = path;
        if capsule_sdf(r, a, b, 1.) < 1.
            || self.rects.iter().any(|&v| {
                intersects(r, v, 4.)
                    || capsule_sdf(v, a, b, 1.) < 2.
                    || capsule_sdf(v, b, c, 1.) < 2.
            })
            || self.leaders.iter().any(|&[s, t]| {
                capsule_sdf(r, s, t, 1.) < 4. || crosses(a, b, s, t) || crosses(b, c, s, t)
            })
            || self
                .strokes
                .iter()
                .any(|&(s, t, w)| capsule_sdf(r, s, t, w) < 4.)
            || self.fills.iter().any(|poly| {
                contains(poly, centre(r))
                    || poly
                        .iter()
                        .zip(poly.iter().cycle().skip(1))
                        .any(|(&s, &t)| capsule_sdf(r, s, t, 0.) < 2.)
            })
        {
            return None;
        }
        let crossings = self
            .strokes
            .iter()
            .filter(|&&(s, t, _)| crosses(a, b, s, t) || crosses(b, c, s, t))
            .count();
        Some(100. * crossings as f64)
    }
}

#[derive(Clone, Copy)]
struct Placement {
    rect: Rect,
    path: [Point; 3],
    side: usize,
    sign: f64,
}

fn place(
    spec: &Callout,
    edges: &[Edge],
    size: Point,
    blocked: &Obstacles,
    prev: &Previous,
) -> Option<Placement> {
    // Taking the nearest outline from outside the envelope also excludes interior
    // rings of a contour. An open branch can attach between sampled vertices.
    let mut lower = [f64::INFINITY; 2];
    let mut upper = [f64::NEG_INFINITY; 2];
    for e in edges {
        let r = e.bounds();
        for k in 0..2 {
            lower[k] = lower[k].min(r[k]);
            upper[k] = upper[k].max(r[k] + r[k + 2]);
        }
    }
    let clip = spec.binding.clip;
    let mid: Point = std::array::from_fn(|k| (lower[k] + upper[k]) / 2.);
    let previous = prev.get(&spec.base);
    let previous_side = prev.get(&format!("{}/side", spec.base));
    let mut best = None;
    let mut minimum = f64::INFINITY;
    for (side, direction) in [
        CalloutSide::Right,
        CalloutSide::Left,
        CalloutSide::Top,
        CalloutSide::Bottom,
    ]
    .into_iter()
    .enumerate()
    {
        if spec.spec.side != CalloutSide::Auto && spec.spec.side != direction {
            continue;
        }
        let axis = usize::from(side >= 2);
        let other = 1 - axis;
        let positive = side == 0 || side == 3;
        for gap in [38., 68., 114., 185., 285.] {
            for shift in [
                0., -32., 32., -70., 70., -124., 124., -208., 208., -320., 320., -500., 500.,
            ] {
                if size[other] > clip[other + 2] {
                    continue;
                }
                let mut pos = [0.; 2];
                pos[axis] = if positive {
                    upper[axis] + gap
                } else {
                    lower[axis] - gap - size[axis]
                };
                pos[other] = (mid[other] + shift - size[other] / 2.)
                    .clamp(clip[other], clip[other] + clip[other + 2] - size[other]);
                let r = [pos[0], pos[1], size[0], size[1]];
                if !inside(r, clip) {
                    continue;
                }
                let signs: &[f64] = match side {
                    0 => &[1.],
                    1 => &[-1.],
                    _ => &[1., -1.],
                };
                for &sign in signs {
                    let end = [
                        if sign > 0. {
                            r[0] - 6.
                        } else {
                            r[0] + r[2] + 6.
                        },
                        r[1] + r[3] / 2.,
                    ];
                    let bend = [end[0] - sign * 18., end[1]];
                    if !inside([bend[0], bend[1], 0., 0.], clip) {
                        continue;
                    }
                    let Some(start) = anchor(edges, bend, clip) else {
                        continue;
                    };
                    if distance(start, bend) < 6. {
                        continue;
                    }
                    // Keep a visible elbow even on horizontal alignments.
                    if (start[1] - bend[1]).abs() < 5. {
                        continue;
                    }
                    let path = [start, bend, end];
                    let movement = previous.map_or(0., |&p| 0.38 * distance(p, pos));
                    let switch = previous_side.map_or(0., |p| {
                        if p[0] != side as f64 || p[1] != sign {
                            48.
                        } else {
                            0.
                        }
                    });
                    let cost = distance(start, bend) + movement + switch;
                    if cost >= minimum {
                        continue;
                    }
                    if let Some(penalty) = blocked.score(r, path) {
                        if cost + penalty < minimum {
                            minimum = cost + penalty;
                            best = Some(Placement {
                                rect: r,
                                path,
                                side,
                                sign,
                            });
                        }
                    }
                }
            }
        }
    }
    best
}

pub(super) fn draw_panel(
    layout: &Layout<'_>,
    panel: &Panel,
    pose: [f64; 3],
    time: f64,
    assets: &mut Assets,
    prev: &mut Previous,
    occupied: Vec<Rect>,
    frame: &mut Frame,
) -> Result<()> {
    let active: Vec<_> = layout
        .callouts
        .iter()
        .filter(|s| s.binding.view == panel.name && time >= s.binding.start)
        .collect();
    if active.is_empty() {
        return Ok(());
    }
    let panel_prefix = format!("view:{}/", panel.name);
    let panel_id = format!("panel:{}", panel.name);
    let mut visible: Vec<_> = frame
        .values()
        .filter(|d| d.id.instance_path.starts_with(&panel_prefix) || d.id.instance_path == panel_id)
        .cloned()
        .collect();
    for d in &mut visible {
        project_draw(d, pose);
    }
    expand_contours(
        &mut visible,
        layout.contours,
        layout.parameters,
        time,
        &assets.pool,
    );
    let mut blocked = Obstacles {
        rects: occupied,
        ..Default::default()
    };
    for d in &visible {
        blocked.add(d, assets);
    }
    for spec in active {
        let prefix = format!("{}/", spec.binding.target_instance);
        let edges = visible_edges(
            visible
                .iter()
                .filter(|d| d.id.instance_path.starts_with(&prefix)),
            spec.binding.clip,
        );
        if edges.is_empty() {
            continue;
        }
        let width = (spec.binding.clip[2] - 16.).min(400.);
        let mut choice = None;
        for factor in [1., 0.7, 0.45, 0.28] {
            let Some(text) = wrap(&spec.spec.text, width * factor, assets)? else {
                continue;
            };
            if let Some(p) = place(spec, &edges, text.size, &blocked, prev) {
                choice = Some((p, text));
                break;
            }
        }
        let Some((p, text)) = choice else {
            let reason=format!("no clear {:?} placement at {time:.3}s after wrapping. Shorten the text, change side, or give the panel more space.",spec.spec.side);
            let mut d = error(
                "E_CALLOUT_LAYOUT",
                layout.beat,
                &spec.cue,
                &spec.binding.target,
                &spec.binding.view,
                &reason,
            );
            d.metrics.insert("time".into(), time.into());
            return Err(d);
        };
        prev.insert(spec.base.clone(), [p.rect[0], p.rect[1]]);
        prev.insert(format!("{}/side", spec.base), [p.side as f64, p.sign]);
        let side = ["right", "left", "top", "bottom"][p.side];
        let path = format!(
            "{}/{side}/{}/{}",
            spec.base,
            if p.sign > 0. { "l" } else { "r" },
            text.rows.len()
        );
        let leader = draw(
            &spec.binding.target,
            &format!("{path}/leader"),
            21,
            "callout_leader",
            Shape::Polyline {
                points: p.path.to_vec(),
                width: 2.2,
                closed: false,
                fill: false,
            },
            palette(layout.scene, &layout.scene.world[&spec.binding.target].role),
            None,
        );
        frame.insert(leader.id.clone(), leader);
        let align = match spec.spec.align {
            CalloutAlign::Auto => match p.side {
                0 => CalloutAlign::Left,
                1 => CalloutAlign::Right,
                _ => CalloutAlign::Center,
            },
            explicit => explicit,
        };
        let mut y = p.rect[1];
        for (i, (key, dim)) in text.rows.into_iter().enumerate() {
            let free = p.rect[2] - dim[0];
            let x = p.rect[0]
                + match align {
                    CalloutAlign::Right => free,
                    CalloutAlign::Center => free / 2.,
                    _ => 0.,
                };
            let d = draw(
                &spec.binding.target,
                &format!("{path}/text/{i}"),
                22,
                "callout_text",
                Shape::Asset {
                    key,
                    origin: [x, y],
                    scale: 1.,
                },
                palette(layout.scene, "text"),
                None,
            );
            frame.insert(d.id.clone(), d);
            y += dim[1] + 3.;
        }
        blocked.rects.push(p.rect);
        blocked
            .leaders
            .extend([[p.path[0], p.path[1]], [p.path[1], p.path[2]]]);
    }
    Ok(())
}
