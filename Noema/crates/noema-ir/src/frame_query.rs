//! Entity-level measurements at an exact scene time. Prepared selections retain
//! only the tracks needed by their consumer and can be reused for a whole film.
use crate::*;
use serde_json::{json, Value as Json};
use std::collections::{BTreeMap, BTreeSet};

pub const FRAME_PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeasurementKind {
    Parameter,
    Pointer,
    Axes,
    Curve,
    Entity,
    Readout,
    Vector,
    Chord,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameEntity {
    pub kind: MeasurementKind,
    pub views: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TickValue {
    pub axis: String,
    pub value: f64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameSemantics {
    pub entities: BTreeMap<String, FrameEntity>,
    pub ticks: BTreeMap<String, TickValue>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub readouts: BTreeMap<String, ScalarProgram>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub measures: Vec<RatioBinding>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CoordinateSpace {
    #[default]
    World,
    Panel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RatioBinding {
    pub beat: String,
    pub cue: String,
    pub view: String,
    pub vector: String,
    pub scalar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matrix: Option<[[f64; 2]; 2]>,
    pub value: f64,
    pub text: String,
    pub verified: bool,
}
impl ResolvedScene {
    pub fn read_value(&self, id: &str, t: f64) -> Option<f64> {
        if let Some(track) = self.parameters.get(id) {
            return Some(track.at(t));
        }
        let program = self.frame_semantics.as_ref()?.readouts.get(id)?;
        program
            .value(
                &self
                    .parameters
                    .iter()
                    .map(|(name, track)| (name.clone(), track.at(t)))
                    .collect(),
            )
            .ok()
    }
}
struct Selection<'a> {
    kind: Option<MeasurementKind>,
    views: BTreeMap<String, Vec<&'a Track>>,
    known: bool,
}

pub struct FrameQuery<'a> {
    ir: &'a ResolvedScene,
    clock: FrameClock,
    selected: BTreeMap<String, Selection<'a>>,
    panels: BTreeMap<&'a str, &'a Track>,
    space: CoordinateSpace,
    callouts: Vec<(&'a String, &'a callout::CalloutBinding)>,
}

impl<'a> FrameQuery<'a> {
    pub fn new(
        ir: &'a ResolvedScene,
        clock: FrameClock,
        ids: &[String],
        view: Option<&str>,
        space: CoordinateSpace,
    ) -> Self {
        let mut selected = BTreeMap::new();
        let matches_view = |name: &str| view.is_none_or(|v| v == name);
        for id in ids {
            let entity = ir.frame_semantics.as_ref().and_then(|s| s.entities.get(id));
            let kind = if ir.parameters.contains_key(id) {
                Some(MeasurementKind::Parameter)
            } else if ir.motion.pointers.contains_key(id) {
                Some(MeasurementKind::Pointer)
            } else {
                entity.map(|e| e.kind)
            };
            let mut views = BTreeMap::new();
            if let Some(entity) = entity {
                for name in entity.views.iter().filter(|v| matches_view(v)) {
                    views.insert(name.clone(), Vec::new());
                }
            }
            selected.insert(
                id.clone(),
                Selection {
                    kind,
                    views,
                    known: kind.is_some(),
                },
            );
        }
        let mut panels = BTreeMap::new();
        for track in &ir.tracks {
            let Some(d) = track.keys.first().map(|key| &key.draw) else {
                continue;
            };
            if space == CoordinateSpace::Panel && d.semantic == "panel" {
                if let Some(view) = d.id.instance_path.strip_prefix("panel:") {
                    panels.insert(view, track);
                }
            }
            let Some(s) = selected.get_mut(&d.id.math_id) else {
                continue;
            };
            s.known = true;
            let needed = match s.kind {
                Some(MeasurementKind::Parameter | MeasurementKind::Readout) => {
                    d.semantic == "parameter_readout"
                }
                Some(MeasurementKind::Vector) => {
                    d.semantic == "vector" || d.id.instance_path.ends_with("/annotation/measure")
                }
                Some(MeasurementKind::Chord) => matches!(d.semantic.as_str(), "point" | "curve"),
                Some(MeasurementKind::Pointer) => {
                    matches!(d.semantic.as_str(), "index_readout" | "index_pointer")
                }
                Some(MeasurementKind::Axes) => {
                    matches!(d.semantic.as_str(), "axis" | "axis_tick_label")
                }
                Some(MeasurementKind::Curve) => {
                    matches!(d.semantic.as_str(), "point" | "curve" | "region_fill")
                }
                Some(MeasurementKind::Entity) => {
                    !matches!(d.semantic.as_str(), "callout_text" | "callout_leader")
                }
                None => false,
            };
            if !needed {
                continue;
            }
            if let Some((name, _)) =
                d.id.instance_path
                    .strip_prefix("view:")
                    .and_then(|s| s.split_once('/'))
            {
                if matches_view(name) {
                    s.views.entry(name.to_owned()).or_default().push(track);
                }
            }
        }
        let callouts = ir
            .motion
            .callouts
            .iter()
            .filter(|(_, b)| {
                space == CoordinateSpace::Panel
                    && selected.contains_key(&b.target)
                    && matches_view(&b.view)
            })
            .collect();
        Self {
            ir,
            clock,
            selected,
            panels,
            space,
            callouts,
        }
    }

    pub fn header(&self) -> Json {
        json!({"type":"header", "version":FRAME_PROTOCOL_VERSION, "scene_hash":self.ir.content_hash,
            "fps":self.clock.fps, "frames":self.clock.frames, "duration":self.ir.duration,
            "encoded_duration":self.clock.frames as f64 / f64::from(self.clock.fps),
            "width":self.ir.viewport[0], "height":self.ir.viewport[1]})
    }

    /// The last instant of the scene is a mathematical endpoint with no encoded frame.
    pub fn at(&self, time: f64) -> std::result::Result<Json, String> {
        if !time.is_finite() || !(0. ..=self.ir.duration).contains(&time) {
            return Err(format!("time must be within [0, {}]", self.ir.duration));
        }
        let terminal = time == self.ir.duration;
        let contains = |start, end| start <= time && (time < end || terminal && time == end);
        let beat = self.ir.beats.iter().find(|b| contains(b.start, b.end));
        let cues: Vec<_> = self
            .ir
            .cues
            .iter()
            .filter(|c| beat.is_some_and(|b| b.id == c.beat_id) && contains(c.start, c.end))
            .map(|c| &c.id)
            .collect();
        let mut readings: BTreeMap<_, _> = self
            .selected
            .iter()
            .map(|(id, s)| (id, self.reading(id, s, time)))
            .collect();
        if !self.callouts.is_empty() {
            let frame = eval(self.ir, time);
            for &(id, binding) in &self.callouts {
                let measurement = self.callout_at(id, binding, &frame, time);
                let result = readings
                    .get_mut(&binding.target)
                    .expect("selected callout target");
                result
                    .as_object_mut()
                    .unwrap()
                    .entry("callouts")
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .unwrap()
                    .push(measurement);
            }
        }
        Ok(
            json!({"type":"frame", "version":FRAME_PROTOCOL_VERSION, "scene_hash":self.ir.content_hash,
            "fps":self.clock.fps, "frame":self.clock.frame_at(time), "time":time, "terminal":terminal,
            "beat":beat.map(|b| &b.id), "cues":cues, "caption":self.ir.caption_at(time), "readings":readings}),
        )
    }

    fn reading(&self, id: &str, selected: &Selection<'_>, time: f64) -> Json {
        let Some(kind) = selected.kind else {
            if selected.known || self.ir.frame_semantics.is_none() {
                return json!({"entity":id,"status":"missing_semantics","message":"Recompile the source DSL to identify and measure this entity."});
            }
            return json!({"entity":id,"status":"unknown_entity"});
        };
        let mut result = json!({"entity":id,"kind":kind});
        if matches!(
            kind,
            MeasurementKind::Parameter | MeasurementKind::Readout | MeasurementKind::Pointer
        ) {
            let mut displays = vec![];
            let mut pointers = vec![];
            for (view, tracks) in &selected.views {
                for track in tracks {
                    let d = &track.keys[0].draw;
                    let mut opacity = 0_f64;
                    evaluate::eval_track(self.ir, track, time, |draw| {
                        opacity = opacity.max(draw.opacity * f64::from(draw.color[3]) / 255.);
                    });
                    if let Some(text) = readout::readout_text(self.ir, d, time) {
                        displays.push(
                            json!({"view":view,"text":text,"visible":opacity>0.,"opacity":opacity}),
                        );
                    } else if d.semantic == "index_pointer" {
                        pointers.push(json!({"view":view,"visible":opacity>0.,"opacity":opacity}));
                    }
                }
            }
            result["displays"] = json!(displays);
            if kind != MeasurementKind::Pointer {
                result["value"] = json!(self.ir.read_value(id, time));
                if result["value"].is_null() {
                    result["status"] = json!("undefined");
                }
                result["unit"] = json!("unspecified");
            } else {
                result["index"] = json!(self
                    .ir
                    .motion
                    .pointers
                    .get(id)
                    .and_then(|p| p.index_at(&self.ir.parameters, time)));
                result["views"] = json!(pointers);
                result["unit"] = json!("index");
            }
            return result;
        }
        let camera = camera_at(&self.ir.camera_track, time);
        let mut views = vec![];
        for (view, tracks) in &selected.views {
            let mut draws = vec![];
            for track in tracks {
                evaluate::eval_track(self.ir, track, time, |draw| {
                    if draw.opacity > 0. && draw.color[3] > 0 {
                        draws.push(draw);
                    }
                });
            }
            if kind == MeasurementKind::Curve {
                self.ir
                    .motion
                    .resample_plots(&mut draws, &self.ir.parameters, time, camera, false);
            }
            let opacity = draws
                .iter()
                .map(|d| d.opacity * f64::from(d.color[3]) / 255.)
                .fold(0., f64::max);
            let mut v = json!({"view":view,"visible":opacity>0.,"opacity":opacity});
            if kind == MeasurementKind::Vector {
                let panel = self.panel_origin(view, time);
                let in_panel = self.space == CoordinateSpace::Panel;
                let mut ratios = Vec::new();
                for mut d in draws {
                    if d.id.instance_path.ends_with("/annotation/measure") {
                        for m in &self.ir.frame_semantics.as_ref().unwrap().measures {
                            if m.vector == id
                                && m.view == *view
                                && self.ir.cues.iter().any(|c| {
                                    c.id == m.cue
                                        && c.beat_id == m.beat
                                        && c.start <= time
                                        && (time < c.end
                                            || time == self.ir.duration && c.end == time)
                                })
                            {
                                ratios.push(m);
                            }
                        }
                    } else if d.semantic == "vector" {
                        if in_panel {
                            project_draw(&mut d, camera);
                        }
                        if let Shape::Line { a, b, .. } = d.shape {
                            let local = |p: Point| {
                                if in_panel {
                                    [p[0] - panel[0], p[1] - panel[1]]
                                } else {
                                    p
                                }
                            };
                            v["shaft"] = json!([local(a), local(b)]);
                            v["coordinates"] = if in_panel {
                                panel_coordinates()
                            } else {
                                json!({"space":"world","unit":"world_unit","y_direction":"up"})
                            };
                        }
                    }
                }
                v["ratios"] = json!(ratios);
            } else if kind == MeasurementKind::Chord {
                let vars = self
                    .ir
                    .parameters
                    .iter()
                    .map(|(key, tr)| (key.clone(), tr.at(time)))
                    .collect();
                if let Some(chord) = draws.iter().find_map(|d| {
                    self.ir
                        .motion
                        .chord(&d.id.instance_path, time)
                        .and_then(|(s, _)| s.program.evaluate(&vars).ok())
                }) {
                    let [a, b] = chord.line;
                    v["definition"] = json!({"space":"world","first":chord.first,"second":chord.second,
                         "slope":(b[1]-a[1])/(b[0]-a[0])});
                }
                v["visible_points"] = json!(draws.iter().filter(|d| d.semantic == "point").count());
            } else if kind == MeasurementKind::Axes {
                let metadata = &self.ir.frame_semantics.as_ref().unwrap().ticks;
                let mut ticks: Vec<_> = draws
                    .iter()
                    .filter_map(|d| {
                        let tick = metadata.get(&d.id.instance_path)?;
                        let mut data = json!(tick);
                        data["opacity"] = json!(d.opacity * f64::from(d.color[3]) / 255.);
                        if self.space == CoordinateSpace::Panel {
                            let panel = self.panel_origin(view, time);
                            let mut label = d.clone();
                            project_draw(&mut label, camera);
                            if let Shape::Asset { origin, .. } = label.shape {
                                data["label_origin"] =
                                    json!([origin[0] - panel[0], origin[1] - panel[1]]);
                            }
                        }
                        Some((tick, data))
                    })
                    .collect();
                ticks.sort_by(|(a, _), (b, _)| {
                    a.axis
                        .cmp(&b.axis)
                        .then_with(|| a.value.total_cmp(&b.value))
                });
                if self.space == CoordinateSpace::Panel {
                    v["coordinates"] = panel_coordinates();
                }
                v["ticks"] = json!(ticks.into_iter().map(|(_, v)| v).collect::<Vec<_>>());
            } else if kind == MeasurementKind::Curve {
                let panel_origin = self.panel_origin(view, time);
                let mut segments = vec![];
                let mut unavailable = false;
                for mut d in draws {
                    if d.semantic == "region_fill" {
                        continue;
                    }
                    if self.space == CoordinateSpace::Panel {
                        project_draw(&mut d, camera);
                    } else if d.camera_origin.is_none() {
                        unavailable = true;
                        continue;
                    }
                    let mut points = match d.shape {
                        Shape::Polyline { points, .. } => points,
                        Shape::Line { a, b, .. } => vec![a, b],
                        Shape::Circle { center, .. } => vec![center],
                        _ => continue,
                    };
                    if self.space == CoordinateSpace::Panel {
                        for p in &mut points {
                            p[0] -= panel_origin[0];
                            p[1] -= panel_origin[1];
                        }
                    }
                    segments.push(points);
                }
                v["coordinates"] = if self.space == CoordinateSpace::Panel {
                    panel_coordinates()
                } else {
                    json!({"space":"world","unit":"world_unit","origin":"world_origin","y_direction":"up"})
                };
                if unavailable {
                    v["status"] = json!("missing_world_coordinates");
                }
                v["segments"] = json!(segments);
            }
            views.push(v);
        }
        result["views"] = json!(views);
        result
    }

    fn panel_origin(&self, view: &str, time: f64) -> Point {
        let mut origin = [0.; 2];
        if let Some(track) = self.panels.get(view) {
            evaluate::eval_track(self.ir, track, time, |d| {
                if let Shape::Rect { rect, .. } = d.shape {
                    origin = [rect[0], rect[1]];
                }
            });
        }
        origin
    }

    fn callout_at(
        &self,
        id: &str,
        binding: &callout::CalloutBinding,
        frame: &FrameScene,
        time: f64,
    ) -> Json {
        let panel = self.panel_origin(&binding.view, time);
        let local = |p: Point| [p[0] - panel[0], p[1] - panel[1]];
        let mut leader = vec![];
        let mut lines = vec![];
        let prefix = format!("{id}/");
        for d in frame
            .draws
            .iter()
            .filter(|d| d.id.instance_path.starts_with(&prefix))
        {
            match (&d.shape, d.semantic.as_str()) {
                (Shape::Polyline { points, .. }, "callout_leader") => {
                    leader.push(json!({"points":points.iter().copied().map(local).collect::<Vec<_>>(), "opacity":d.opacity}));
                }
                (Shape::Asset { key, scale, .. }, "callout_text") => {
                    let [x, y, w, h] = draw_bounds(self.ir, d);
                    let [left, top] = local([x, y]);
                    lines.push(json!({"bounds":[left,top,w,h],"asset":key,"scale":scale,"opacity":d.opacity}));
                }
                _ => {}
            }
        }
        json!({"id":id,"view":binding.view,"target":binding.target,"text":binding.text,
            "visible":!leader.is_empty() || !lines.is_empty(),"coordinates":panel_coordinates(),
            "leader":leader,"lines":lines})
    }
}

fn panel_coordinates() -> Json {
    json!({"space":"panel","unit":"vu","origin":"panel_top_left","y_direction":"down"})
}
