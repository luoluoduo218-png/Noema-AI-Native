pub(crate) mod callouts;
mod ticks;
use crate::{assets::Assets, draw, fields, geometry::*, palette, panels::Panel, world, Frame};
use noema_ir::*;
use serde_json::json;
use std::collections::BTreeMap;
struct Label {
    id: String,
    path: String,
    at: Point,
    size: Point,
    asset: String,
    color: Color,
    priority: bool,
}
pub struct Layout<'a> {
    pub measures: &'a [RatioBinding],
    pub scene: &'a SemanticScene,
    pub callouts: &'a [callouts::Callout],
    pub contours: &'a BTreeMap<String, ContourProgram>,
    pub beat: &'a Beat,
    pub times: &'a [CueTime],
    pub window: &'a BeatTime,
    pub panels: &'a [Panel],
    pub domain: &'a world::Domain,
    pub plots: &'a BTreeMap<String, fields::Plot>,
    pub sampler: &'a crate::primitives::Sampler,
    pub parameters: &'a crate::parameters::Tracks,
}
pub type Previous = BTreeMap<String, Point>;
pub fn diagnostic(beat: &Beat, level: u8, id: &str) -> Diagnostic {
    let mut d = Diagnostic::error(
        if level == 4 {
            "E_PEDAGOGICAL_OVERLOAD"
        } else {
            "DEGRADED"
        },
        "Pass4_SpatialLayout",
        match level {
            1 => "Staggered secondary labels within the available cue.",
            2 => "Moved an attached label to a clear external position with a leader.",
            3 => "Hid a secondary label after separation and leader placement failed.",
            _ => "The active mathematical content cannot fit with readable labels.",
        },
    );
    if level < 4 {
        d.severity = "Warning".into();
    }
    d.beat_id = Some(beat.id.clone());
    d.metrics.insert("level".into(), json!(level));
    d.metrics.insert(
        "active_math_symbols".into(),
        json!(beat.slots.values().map(Vec::len).sum::<usize>()),
    );
    d.metrics.insert("degraded_labels".into(), json!([id]));
    d.suggestions = vec!["Split this beat before the next reveal or use proof_ladder.".into()];
    d
}
impl Layout<'_> {
    pub fn frame(
        &self,
        t: f64,
        pose: [f64; 3],
        assets: &mut Assets,
        prev: &mut Previous,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Result<Frame> {
        let mut frame = Frame::new();
        let mut row_anchors = BTreeMap::new();
        let beat = self.beat;
        let scene = self.scene;
        let normalized = (t - self.window.start) / (self.window.end - self.window.start);
        let parameter_values = self
            .parameters
            .iter()
            .map(|(id, track)| (id.clone(), track.at(t)))
            .collect();
        for panel in self.panels {
            let id = &panel.name;
            let r = panel.rect;
            let origin = centre(r);
            let d = draw(
                "layout",
                &format!("panel:{id}"),
                -5,
                "panel",
                Shape::Rect {
                    rect: r,
                    radius: 14.,
                },
                palette(scene, "panel"),
                None,
            );
            frame.insert(d.id.clone(), d);
            crate::discrete::draw_panel(scene, panel, assets, &mut frame)?;
            let bounds = [r[0] + 9., r[1] + 9., r[2] - 18., r[3] - 18.];
            let world_bounds = noema_ir::world_clip(bounds, origin, pose);
            let mut lines = Vec::new();
            let mut labels = Vec::new();
            let mut tick_labels = Vec::new();
            let mut hud_obstacles = Vec::new();
            let mut text = Vec::new();
            let mut hud_top = bounds[1] + 10.;
            let mut occurrences = BTreeMap::new();
            for item in &panel.items {
                if matches!(
                    scene.world.get(item).map(|entity| &entity.value),
                    Some(Value::Discrete(_))
                ) {
                    continue;
                }
                let count = occurrences.entry(item).or_insert(0_usize);
                let base = format!("view:{id}/{item}/{}", *count);
                *count += 1;
                if !world::geometry(scene, item) {
                    text.push(item.as_str());
                    continue;
                }
                let m = world::panel_transform(scene, beat, self.times, t, item, panel)?;
                if world::grid(item) {
                    let scale = libm::exp(pose[2]);
                    let half = std::array::from_fn(|axis| (r[axis + 2] / 2. - 12.) / scale);
                    if half.iter().any(|&h| !h.is_finite() || h <= 0.) {
                        continue;
                    }
                    let warp = fields::warp(item);
                    for (name, a, b, axis, _) in world::lattice([pose[0], pose[1]], half, m) {
                        if let Some(warp) = &warp {
                            let plot = self.plots.get(warp.field).ok_or_else(|| {
                                Diagnostic::error(
                                    "E_FIELD_VIEW",
                                    "Pass4_SpatialLayout",
                                    format!("missing 2D grid field '{}'", warp.field),
                                )
                            })?;
                            for (index, path) in plot
                                .warped_line(a, b, warp.strength, &parameter_values)
                                .iter()
                                .flat_map(|path| fields::screen_paths(path, origin, pose, bounds))
                                .enumerate()
                            {
                                let semantic = if axis { "axis" } else { "grid" };
                                let d = draw(
                                    warp.field,
                                    &format!("view:{id}/grid/warped/{name}/{index}"),
                                    if axis { 2 } else { 1 },
                                    semantic,
                                    Shape::Polyline {
                                        points: path,
                                        width: if axis { 2.4 } else { 1.5 },
                                        closed: false,
                                        fill: false,
                                    },
                                    palette(scene, semantic),
                                    None,
                                );
                                frame.insert(d.id.clone(), d);
                            }
                            if !warp.ghost {
                                continue;
                            }
                        }
                        let semantic = if axis && warp.is_none() {
                            "axis"
                        } else {
                            "grid"
                        };
                        let mut color = palette(scene, semantic);
                        if warp.is_some() {
                            color[3] = 62;
                        }
                        let d = draw(
                            "grid_2d",
                            &format!("view:{id}/grid/{name}"),
                            if semantic == "axis" { 2 } else { 1 },
                            semantic,
                            Shape::Line {
                                a: project(a, origin, pose),
                                b: project(b, origin, pose),
                                width: if semantic == "axis" { 2.4 } else { 1.25 },
                            },
                            color,
                            None,
                        );
                        frame.insert(d.id.clone(), d);
                    }
                    continue;
                }
                let e = &scene.world[item];
                let color = palette(scene, &e.role);
                let mut add = |semantic: &str, suffix: &str, shape: Shape, layer: i32| {
                    let d = draw(
                        item,
                        &format!("{base}/{suffix}"),
                        layer,
                        semantic,
                        shape,
                        color,
                        Some(origin),
                    );
                    frame.insert(d.id.clone(), d);
                };
                match &e.value {
                    Value::Vector(v) => {
                        let at = m.apply(world::project3(v));
                        let len = libm::hypot(at[0], at[1]);
                        let tip = project(at, origin, pose);
                        let tail = project([0.; 2], origin, pose);
                        let Some((visible_tail, visible_tip)) = clip(tail, tip, bounds) else {
                            continue;
                        };
                        add(
                            "vector",
                            "shaft",
                            Shape::Line {
                                a: if inside([tail[0], tail[1], 0., 0.], bounds) {
                                    [0.; 2]
                                } else {
                                    unproject(visible_tail, origin, pose)
                                },
                                b: if inside([tip[0], tip[1], 0., 0.], bounds) {
                                    at
                                } else {
                                    unproject(visible_tip, origin, pose)
                                },
                                width: 4.8,
                            },
                            8,
                        );
                        lines.push((visible_tail, visible_tip, 3.));
                        // An intentionally cropped context vector retains its shaft.
                        // Only a visible tip can carry its arrowhead and label.
                        if !inside([tip[0] - 2., tip[1] - 2., 4., 4.], bounds) {
                            continue;
                        }
                        if len > 0. {
                            let scale = libm::exp(pose[2]);
                            let h = (18. / scale).min(len * 0.32);
                            let w = h * 0.40;
                            let u = [at[0] / len, at[1] / len];
                            let base_pt = [at[0] - h * u[0], at[1] - h * u[1]];
                            add(
                                "arrowhead",
                                "head",
                                Shape::Polyline {
                                    points: vec![
                                        at,
                                        [base_pt[0] - w * u[1], base_pt[1] + w * u[0]],
                                        [base_pt[0] + w * u[1], base_pt[1] - w * u[0]],
                                    ],
                                    width: 1.,
                                    closed: true,
                                    fill: true,
                                },
                                9,
                            );
                        }
                        let (asset, size) = assets.shape(item, 30., true)?;
                        labels.push(Label {
                            id: item.clone(),
                            path: format!("{base}/label"),
                            at,
                            size,
                            asset,
                            color,
                            priority: !world::ambient(e)
                                && !matches!(e.role.as_str(), "auxiliary" | "secondary"),
                        });
                    }
                    Value::Polyline(points) => {
                        let ps: Vec<_> = points.iter().map(|&p| m.apply(p)).collect();
                        if item.starts_with("span_line(") && ps.len() == 2 {
                            let a = project(ps[0], origin, pose);
                            let b = project(ps[1], origin, pose);
                            let bounds = [r[0] + 12., r[1] + 12., r[2] - 24., r[3] - 24.];
                            if let Some((a, b)) = clip(a, b, bounds) {
                                lines.push((a, b, 1.5));
                                let d = draw(
                                    item,
                                    &format!("{base}/curve"),
                                    3,
                                    "curve",
                                    Shape::Line { a, b, width: 1.6 },
                                    palette(scene, "axis"),
                                    None,
                                );
                                frame.insert(d.id.clone(), d);
                            }
                            continue;
                        }
                        for s in ps.windows(2) {
                            lines.push((
                                project(s[0], origin, pose),
                                project(s[1], origin, pose),
                                2.2,
                            ));
                        }
                        if ps.len() == 1 {
                            add(
                                "point",
                                "point",
                                Shape::Circle {
                                    center: ps[0],
                                    radius: 5.,
                                },
                                9,
                            );
                        } else {
                            add(
                                "curve",
                                "curve",
                                Shape::Polyline {
                                    points: ps,
                                    width: 4.,
                                    closed: false,
                                    fill: false,
                                },
                                8,
                            );
                        }
                    }
                    Value::Geometry(recipe) => {
                        let axes = matches!(recipe, GeometryRecipe::Axes { .. });
                        let paint = if axes { palette(scene, "axis") } else { color };
                        if let GeometryRecipe::Axes {
                            x,
                            y,
                            step,
                            labels: true,
                        } = recipe
                        {
                            for axis in crate::primitives::axes(*x, *y) {
                                tick_labels.extend(ticks::TickLabel::for_axis(
                                    &axis,
                                    *step,
                                    |p| project(m.apply(p), origin, pose),
                                    item,
                                    &base,
                                    palette(scene, "text"),
                                    assets,
                                )?);
                            }
                        }
                        let (strokes, omitted) =
                            self.sampler
                                .sample_with_report(recipe, self.parameters, t)?;
                        if omitted > 0
                            && !diagnostics.iter().any(|d| {
                                d.code == "W_PLOT_DOMAIN"
                                    && d.beat_id.as_ref() == Some(&beat.id)
                                    && d.metrics.get("geometry") == Some(&json!(item))
                            })
                        {
                            let mut warning = Diagnostic::error("W_PLOT_DOMAIN", "Pass1_Math",
                                format!("'{item}' omits {omitted} sample intervals at {t:.3}s where a finite, continuous branch could not be established."));
                            warning.severity = "Warning".into();
                            warning.beat_id = Some(beat.id.clone());
                            warning.metrics.insert("geometry".into(), json!(item));
                            warning
                                .metrics
                                .insert("omitted_intervals".into(), json!(omitted));
                            warning.metrics.insert("sample_time".into(), json!(t));
                            diagnostics.push(warning);
                        }
                        for (i, stroke) in strokes.into_iter().enumerate() {
                            let mut world: Vec<_> =
                                stroke.points.into_iter().map(|p| m.apply(p)).collect();
                            if matches!(recipe, GeometryRecipe::InfiniteLine { .. }) {
                                if let [a, b] = world.as_slice() {
                                    let dir = [b[0] - a[0], b[1] - a[1]];
                                    let length = libm::hypot(dir[0], dir[1]);
                                    if length > 0. {
                                        let reach =
                                            libm::hypot(self.domain.half[0], self.domain.half[1])
                                                * 4.
                                                / length;
                                        world = vec![
                                            [a[0] - dir[0] * reach, a[1] - dir[1] * reach],
                                            [b[0] + dir[0] * reach, b[1] + dir[1] * reach],
                                        ];
                                    }
                                }
                            }
                            if let [point] = world.as_slice() {
                                let point = project(*point, origin, pose);
                                if inside([point[0] - 6., point[1] - 6., 12., 12.], bounds) {
                                    let d = draw(
                                        item,
                                        &format!("{base}/point/{i}"),
                                        9,
                                        "point",
                                        Shape::Circle {
                                            center: point,
                                            radius: 6.,
                                        },
                                        paint,
                                        None,
                                    );
                                    frame.insert(d.id.clone(), d);
                                }
                                continue;
                            }
                            if stroke.fill {
                                let screen: Vec<_> = world
                                    .iter()
                                    .map(|&point| project(point, origin, pose))
                                    .collect();
                                let points = fields::clip_polygon(screen, bounds);
                                if points.len() >= 3 {
                                    let mut fill = paint;
                                    fill[3] = 70;
                                    let d = draw(
                                        item,
                                        &format!("{base}/fill/{i}"),
                                        4,
                                        "region_fill",
                                        Shape::Polyline {
                                            points,
                                            width: 0.,
                                            closed: true,
                                            fill: true,
                                        },
                                        fill,
                                        None,
                                    );
                                    frame.insert(d.id.clone(), d);
                                }
                            }
                            let mut outline = world;
                            if stroke.closed && !outline.is_empty() {
                                outline.push(outline[0]);
                            }
                            for (j, points) in noema_ir::clip_polyline(&outline, world_bounds)
                                .into_iter()
                                .enumerate()
                            {
                                let semantic = if axes { "axis" } else { "curve" };
                                let width = if axes { 1.7 } else { 3.2 };
                                for pair in points.windows(2) {
                                    if !axes {
                                        lines.push((
                                            project(pair[0], origin, pose),
                                            project(pair[1], origin, pose),
                                            width / 2.,
                                        ));
                                    }
                                }
                                let d = draw(
                                    item,
                                    &format!("{base}/stroke/{i}/{j}"),
                                    if axes { 2 } else { 8 },
                                    semantic,
                                    Shape::Polyline {
                                        points,
                                        width,
                                        closed: false,
                                        fill: false,
                                    },
                                    paint,
                                    Some(origin),
                                );
                                frame.insert(d.id.clone(), d);
                            }
                        }
                    }
                    Value::ContourView { levels, legend, .. } => {
                        let count = levels.as_ref().map_or(RELATIVE_LEVELS.len(), Vec::len);
                        let digits = if *legend {
                            Some(assets.contour_digits()?)
                        } else {
                            None
                        };
                        // One stable affine basis per level survives topology changes.
                        // Playback evaluates it against the current field and panel clip.
                        let basis: Vec<_> =
                            [[0., 0.], [1., 0.], [0., 1.]].map(|p| m.apply(p)).to_vec();
                        let row_scale = digits.as_ref().map_or(1., |(_, size)| {
                            ((bounds[1] + bounds[3] - hud_top - 8.)
                                / ((size[1] + 4.) * count as f64))
                                .min((bounds[2] - 20.) / (size[0] * 23. + 28.))
                                .min(1.)
                        });
                        if row_scale <= 0. {
                            return Err(diagnostic(beat, 4, item));
                        }
                        for i in 0..count {
                            let paint = if *legend {
                                fields::level_color(scene, i)
                            } else {
                                color
                            };
                            let d = draw(
                                item,
                                &format!("{base}/contour/{i}"),
                                4,
                                "contour_basis",
                                Shape::Polyline {
                                    points: basis.clone(),
                                    width: 2.2,
                                    closed: false,
                                    fill: false,
                                },
                                paint,
                                Some(origin),
                            );
                            frame.insert(d.id.clone(), d);
                            if let Some((key, size)) = &digits {
                                let label = [bounds[0] + 10. + 28. * row_scale, hud_top];
                                let d = draw(
                                    item,
                                    &format!("{base}/legend/{i}"),
                                    18,
                                    "contour_key",
                                    Shape::Asset {
                                        key: key.clone(),
                                        origin: label,
                                        scale: row_scale,
                                    },
                                    palette(scene, "text"),
                                    None,
                                );
                                frame.insert(d.id.clone(), d);
                                hud_obstacles.push([
                                    label[0] - 28. * row_scale,
                                    hud_top,
                                    (28. + 8. * size[0]) * row_scale,
                                    size[1] * row_scale,
                                ]);
                                hud_top += (size[1] + 4.) * row_scale;
                            }
                        }
                    }
                    Value::Field { variables, .. } => {
                        if variables.len() != 2 {
                            return Err(Diagnostic::error(
                                "E_FIELD_VIEW",
                                "Pass4_SpatialLayout",
                                format!(
                                    "'{item}' needs two coordinates for an automatic field plot"
                                ),
                            ));
                        }
                        for (i, contour) in self.plots[item]
                            .contours(&parameter_values)
                            .iter()
                            .flat_map(|level| &level.paths)
                            .enumerate()
                        {
                            for (j, points) in fields::screen_paths(contour, origin, pose, bounds)
                                .into_iter()
                                .enumerate()
                            {
                                let d = draw(
                                    item,
                                    &format!("{base}/contour/{i}/{j}"),
                                    4,
                                    "field",
                                    Shape::Polyline {
                                        points,
                                        width: 2.2,
                                        closed: false,
                                        fill: false,
                                    },
                                    color,
                                    None,
                                );
                                frame.insert(d.id.clone(), d);
                            }
                        }
                    }
                    Value::CurveBundle(paths) => {
                        for (i, path) in paths.iter().enumerate() {
                            for (j, points) in noema_ir::clip_polyline(path, world_bounds)
                                .into_iter()
                                .enumerate()
                            {
                                for stroke in points.windows(2) {
                                    lines.push((
                                        project(stroke[0], origin, pose),
                                        project(stroke[1], origin, pose),
                                        2.2,
                                    ));
                                }
                                let d = draw(
                                    item,
                                    &format!("{base}/path/{i}/{j}"),
                                    8,
                                    "curve",
                                    Shape::Polyline {
                                        points,
                                        width: 3.5,
                                        closed: false,
                                        fill: false,
                                    },
                                    color,
                                    Some(origin),
                                );
                                frame.insert(d.id.clone(), d);
                            }
                        }
                    }
                    Value::Region { center, extent, .. } => {
                        let points = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(|corner| {
                            let world = std::array::from_fn(|k| center[k] + extent * corner[k]);
                            let p = project(world, origin, pose);
                            std::array::from_fn(|k| {
                                p[k].clamp(bounds[k], bounds[k] + bounds[k + 2])
                            })
                        });
                        for i in 0..points.len() {
                            lines.push((points[i], points[(i + 1) % points.len()], 2.));
                        }
                        let shape = |fill, width| Shape::Polyline {
                            points: points.to_vec(),
                            width,
                            closed: true,
                            fill,
                        };
                        let mut fill = color;
                        fill[3] = 46;
                        let d = draw(
                            item,
                            &format!("{base}/fill"),
                            3,
                            "region_fill",
                            shape(true, 0.),
                            fill,
                            None,
                        );
                        frame.insert(d.id.clone(), d);
                        let d = draw(
                            item,
                            &format!("{base}/outline"),
                            7,
                            "curve",
                            shape(false, 3.),
                            color,
                            None,
                        );
                        frame.insert(d.id.clone(), d);
                    }
                    Value::Symbolic {
                        expression,
                        rank: [0, 1],
                    } => {
                        // An abstract covector has neither a chart position nor a
                        // magnitude. Present its notation in the panel's HUD.
                        let (key, size) = assets.shape(expression, 30., true)?;
                        let scale = ((bounds[2] - 20.) / size[0].max(1.)).min(1.);
                        let d = draw(
                            item,
                            &format!("{base}/symbolic"),
                            18,
                            "overlay_with_halo",
                            Shape::Asset {
                                key,
                                origin: [bounds[0] + 10., hud_top],
                                scale,
                            },
                            color,
                            None,
                        );
                        frame.insert(d.id.clone(), d);
                        hud_top += size[1] * scale + 10.;
                    }
                    Value::Mesh { vertices, .. } | Value::SurfaceCurve(vertices) => {
                        let projected = vertices
                            .iter()
                            .map(|v| {
                                let p = m.apply(world::project3(v));
                                [p[0], p[1], -(v[0] + v[2] - 0.7 * v[1])]
                            })
                            .collect();
                        if let Value::Mesh { faces, .. } = &e.value {
                            add(
                                "mesh",
                                "mesh",
                                Shape::Mesh {
                                    vertices: projected,
                                    faces: faces.clone(),
                                },
                                6,
                            );
                        } else {
                            add(
                                "curve",
                                "surface",
                                Shape::SurfaceCurve {
                                    points: projected,
                                    width: 3.2,
                                    depth_bias: 1e-4,
                                },
                                6,
                            );
                        }
                    }
                    Value::Procedural {
                        program,
                        params,
                        envelope,
                        ..
                    } => {
                        let (pts, closed) =
                            crate::sandbox::eval(program, params, *envelope, normalized)?;
                        let ps: Vec<_> = pts.into_iter().map(|p| m.apply(p)).collect();
                        if ps.len() == 1 {
                            add(
                                "point",
                                "point",
                                Shape::Circle {
                                    center: ps[0],
                                    radius: 7.,
                                },
                                9,
                            );
                        } else {
                            add(
                                "curve",
                                "curve",
                                Shape::Polyline {
                                    points: ps,
                                    width: 4.,
                                    closed,
                                    fill: false,
                                },
                                8,
                            );
                        }
                    }
                    _ => {}
                }
                for (cue, window) in beat.cues.iter().zip(self.times) {
                    if !cue
                        .actions
                        .iter()
                        .any(|a| a.kind == "trace" && world::matches(a, item))
                        || t <= window.start
                    {
                        continue;
                    }
                    let reference = match &e.value {
                        Value::Vector(v) => world::project3(v),
                        Value::Geometry(GeometryRecipe::Stroke { points, .. })
                            if points.len() == 1 =>
                        {
                            points[0]
                        }
                        _ => continue,
                    };
                    let end = t.min(window.end);
                    let path: Vec<_> = (0..=24)
                        .map(|i| {
                            let time = window.start + (end - window.start) * i as f64 / 24.;
                            world::panel_transform(scene, beat, self.times, time, item, panel)
                                .map(|m| m.apply(reference))
                        })
                        .collect::<Result<_>>()?;
                    if path.windows(2).all(|w| w[0] == w[1]) {
                        continue;
                    }
                    for (j, points) in fields::screen_paths(&path, origin, pose, bounds)
                        .into_iter()
                        .enumerate()
                    {
                        let mut ink = color;
                        ink[3] = 140;
                        let d = draw(
                            item,
                            &format!("{base}/trace/{}/{j}", cue.id),
                            5,
                            "trace",
                            Shape::Polyline {
                                points,
                                width: 2.8,
                                closed: false,
                                fill: false,
                            },
                            ink,
                            None,
                        );
                        frame.insert(d.id.clone(), d);
                    }
                }
                let at = match &e.value {
                    Value::Vector(v) => m.apply(world::project3(v)),
                    Value::Polyline(points) => points
                        .last()
                        .copied()
                        .map(|p| m.apply(p))
                        .unwrap_or(self.domain.center),
                    Value::CurveBundle(paths) => paths
                        .first()
                        .and_then(|path| path.get(path.len() / 2))
                        .copied()
                        .unwrap_or(self.domain.center),
                    Value::Region { center, .. } => *center,
                    _ => self.domain.center,
                };
                for (cue, window) in beat.cues.iter().zip(self.times) {
                    let active = (window.start..=window.end).contains(&t);
                    for action in &cue.actions {
                        if !matches!(
                            action.kind.as_str(),
                            "annotate" | "annotate_angle" | "measure"
                        ) || !active && action.kind != "annotate_angle"
                            || !world::matches(action, item)
                            || action.kind == "annotate_angle"
                                && action.targets.last() != Some(item)
                        {
                            continue;
                        }
                        let mut text = action.by.clone().unwrap_or_default();
                        let math = action.kind == "measure";
                        if math {
                            let binding = self
                                .measures
                                .iter()
                                .find(|m| {
                                    m.cue == cue.id && m.view == panel.name && &m.vector == item
                                })
                                .ok_or_else(|| {
                                    Diagnostic::error(
                                        "E_MEASURE",
                                        "Pass4_SpatialLayout",
                                        "Missing resolved ratio.",
                                    )
                                })?;
                            text = format!("times {}", binding.text.trim_start_matches('×'));
                        }
                        if action.kind == "annotate_angle" {
                            let snapshot = |name: &str, time: f64| -> Result<Point> {
                                let Value::Vector(v) = &scene.world[name].value else {
                                    return Err(Diagnostic::error(
                                        "E_SNAPSHOT",
                                        "Pass3_Camera",
                                        "angle snapshot requires vector",
                                    ));
                                };
                                let mapping = world::panel_transform(
                                    scene, beat, self.times, time, name, panel,
                                )?;
                                Ok(mapping.apply(world::project3(v)))
                            };
                            let before = snapshot(&action.targets[0], self.window.start)?;
                            let after = snapshot(&action.targets[1], self.window.end)?;
                            let angle = noema_math::angle_degrees(&before, &after)
                                .map_err(|e| Diagnostic::error("E_SNAPSHOT", "Pass3_Camera", e))?;
                            text.push_str(&format!(" · {angle:.1}°"));
                            let (key, size) = assets.shape(&text, 25., false)?;
                            let scale = ((bounds[2] - 20.) / size[0].max(1.)).min(1.);
                            let origin = [bounds[0] + 10., hud_top];
                            // Reserve the callout throughout the beat to keep the moving
                            // labels clear at cue boundaries and between sampled frames.
                            hud_obstacles.push([
                                origin[0],
                                origin[1],
                                size[0] * scale,
                                size[1] * scale,
                            ]);
                            hud_top += size[1] * scale + 10.;
                            if active {
                                let d = draw(
                                    item,
                                    &format!("{base}/annotation/annotate_angle/{}", cue.id),
                                    20,
                                    "overlay_with_halo",
                                    Shape::Asset { key, origin, scale },
                                    color,
                                    None,
                                );
                                frame.insert(d.id.clone(), d);
                            }
                            continue;
                        }
                        let (asset, size) = assets.shape(&text, 25., math)?;
                        labels.push(Label {
                            id: item.clone(),
                            path: format!("{base}/annotation/{}", action.kind),
                            at,
                            size,
                            asset,
                            color,
                            priority: true,
                        });
                    }
                }
            }
            let rect_for = |l: &Label| {
                let anchor = project(l.at, origin, pose);
                if let Some(off) = prev.get(&format!("{}/offset", l.path)) {
                    let rect = [anchor[0] + off[0], anchor[1] + off[1], l.size[0], l.size[1]];
                    if inside(rect, bounds)
                        && lines
                            .iter()
                            .all(|&(a, b, w)| capsule_sdf(rect, a, b, w) > 5.)
                    {
                        return rect;
                    }
                }
                candidate(
                    project(l.at, origin, pose),
                    l.size,
                    &lines,
                    bounds,
                    prev.get(&l.path).copied(),
                )
            };
            let mut rects: Vec<_> = labels.iter().map(rect_for).collect();
            separate(&mut rects, bounds, 5.);
            let mut occupied = hud_obstacles;
            let mut ordered: Vec<_> = labels.into_iter().zip(rects).collect();
            ordered.sort_by_key(|(l, _)| !l.priority);
            for (label, mut pos) in ordered {
                let anchor = project(label.at, origin, pose);
                let clear = |p: Rect| {
                    inside(p, bounds)
                        && !occupied.iter().any(|&r| intersects(r, p, 4.))
                        && lines.iter().all(|&(a, b, w)| capsule_sdf(p, a, b, w) > 2.)
                };
                let leash = if prev.get(&format!("{}/external", label.path)).is_some() {
                    48.
                } else {
                    65.
                };
                let mut external = false;
                if !clear(pos)
                    || libm::hypot(centre(pos)[0] - anchor[0], centre(pos)[1] - anchor[1]) > leash
                {
                    let mut proposals = Vec::new();
                    for radius in [12., 24., 42., 68., 96., 140., 200., 300.] {
                        for k in 0..16 {
                            let a = k as f64 * std::f64::consts::TAU / 16.;
                            let test = [
                                anchor[0] + (radius + label.size[0] / 2.) * libm::cos(a)
                                    - label.size[0] / 2.,
                                anchor[1] + (radius + label.size[1] / 2.) * libm::sin(a)
                                    - label.size[1] / 2.,
                                label.size[0],
                                label.size[1],
                            ];
                            if clear(test) {
                                proposals.push(test);
                            }
                        }
                        if !proposals.is_empty() {
                            break;
                        }
                    }
                    if let Some(candidate) = proposals.into_iter().min_by(|a, b| {
                        let distance = |p: &Rect| {
                            let old = prev.get(&label.path).copied().unwrap_or(anchor);
                            libm::hypot(p[0] - old[0], p[1] - old[1])
                        };
                        distance(a).total_cmp(&distance(b))
                    }) {
                        pos = candidate;
                        external =
                            libm::hypot(centre(pos)[0] - anchor[0], centre(pos)[1] - anchor[1])
                                > leash;
                    } else if !label.priority {
                        diagnostics.push(diagnostic(beat, 3, &label.id));
                        continue;
                    } else {
                        return Err(diagnostic(beat, 4, &label.id));
                    }
                }
                if external {
                    let p = [
                        anchor[0].clamp(pos[0], pos[0] + pos[2]),
                        anchor[1].clamp(pos[1], pos[1] + pos[3]),
                    ];
                    let d = draw(
                        &label.id,
                        &format!("{}/leader", label.path),
                        15,
                        "leader",
                        Shape::Line {
                            a: anchor,
                            b: p,
                            width: 1.6,
                        },
                        label.color,
                        None,
                    );
                    frame.insert(d.id.clone(), d);
                    diagnostics.push(diagnostic(beat, 2, &label.id));
                    prev.insert(format!("{}/external", label.path), p);
                } else {
                    prev.remove(&format!("{}/external", label.path));
                }
                let mut d = draw(
                    &label.id,
                    &label.path,
                    20,
                    if label.path.contains("/annotation/annotate") {
                        "overlay_with_halo"
                    } else {
                        "label"
                    },
                    Shape::Asset {
                        key: label.asset,
                        origin: label.at,
                        scale: 1.,
                    },
                    label.color,
                    Some(origin),
                );
                d.screen_offset = [pos[0] - anchor[0], pos[1] - anchor[1]];
                frame.insert(d.id.clone(), d);
                prev.insert(
                    format!("{}/offset", label.path),
                    [pos[0] - anchor[0], pos[1] - anchor[1]],
                );
                prev.insert(label.path, [pos[0], pos[1]]);
                occupied.push(pos);
            }
            for tick in tick_labels {
                tick.place(bounds, &mut occupied, &lines, &mut frame);
            }
            assets.hud(
                scene,
                panel,
                &text,
                &mut frame,
                &mut row_anchors,
                &mut occupied,
                self.parameters,
            )?;
            callouts::draw_panel(self, panel, pose, t, assets, prev, occupied, &mut frame)?;
        }
        Ok(frame)
    }
}

// Resolve a measurement against the same view and transformation used to draw its vector.
pub fn ratios(
    scene: &SemanticScene,
    b: &Beat,
    panels: &[Panel],
    times: &[CueTime],
) -> Result<Vec<RatioBinding>> {
    let mut result = vec![];
    for (cue, window) in b.cues.iter().zip(times) {
        for action in cue.actions.iter().filter(|a| a.kind == "measure") {
            let id = &action.targets[0];
            let Value::Vector(v) = &scene.world[id].value else {
                continue;
            };
            let scalar = action
                .by
                .as_ref()
                .and_then(|s| match scene.world.get(s)?.value {
                    Value::Scalar(n) => Some(n),
                    _ => None,
                });
            let error = |msg: &str| {
                let mut d = Diagnostic::error(
                    "E_MEASURE",
                    "Pass1_Math",
                    format!("{id} in {}: {msg}", cue.id),
                );
                d.beat_id = Some(b.id.clone());
                d
            };
            let mut found = false;
            for panel in panels.iter().filter(|panel| panel.items.contains(id)) {
                found = true;
                let grid = panel.items.iter().find(|s| world::grid(s));
                let has_direct = b
                    .cues
                    .iter()
                    .flat_map(|c| &c.actions)
                    .any(|a| a.kind == "transform" && world::matches(a, id));
                let has_map = has_direct
                    || grid.is_some_and(|g| {
                        g.contains("transformed:")
                            || b.cues
                                .iter()
                                .flat_map(|c| &c.actions)
                                .any(|a| a.kind == "transform" && world::matches(a, g))
                    });
                let mut matrix = None;
                let value = if has_map {
                    let m = world::panel_transform(scene, b, times, window.start, id, panel)?;
                    for (other, t) in b.cues.iter().zip(times) {
                        if t.start < window.end
                            && t.end > window.start
                            && other.actions.iter().any(|a| {
                                a.kind == "transform"
                                    && (world::matches(a, id)
                                        || !has_direct
                                            && grid.is_some_and(|g| world::matches(a, g)))
                            })
                        {
                            return Err(error("measure the result after the transform finishes"));
                        }
                    }
                    matrix = Some(m.0);
                    let witness = check_pair(&m.0.map(|r| r.to_vec()), v, scalar)?;
                    witness.require("E_MEASURE_RATIO", id).map_err(|mut d| {
                        d.beat_id = Some(b.id.clone());
                        d
                    })?;
                    witness.eigenvalue
                } else {
                    scalar.ok_or_else(|| error("automatic ratio needs a matrix transform"))?
                };
                let raw = if value != 0. && value.abs() < 1e-9 {
                    value.to_string()
                } else {
                    format!("{value:.9}")
                };
                let text = raw.trim_end_matches('0').trim_end_matches('.');
                let text = if text == "-0" { "0" } else { text };
                result.push(RatioBinding {
                    beat: b.id.clone(),
                    cue: cue.id.clone(),
                    view: panel.name.clone(),
                    vector: id.clone(),
                    scalar: action.by.clone(),
                    matrix,
                    value,
                    text: format!("×{text}"),
                    verified: has_map,
                });
            }
            if !found {
                return Err(error("vector missing from the view"));
            }
        }
    }
    Ok(result)
}
