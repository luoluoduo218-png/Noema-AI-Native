mod claims;
pub use claims::*;
mod clock;
pub use clock::{FrameClock, EXPORT_FPS, PREVIEW_FPS};
mod captions;
pub use captions::CaptionSpan;
pub mod callout;
pub use callout::{CalloutAlign, CalloutBinding, CalloutSide, CalloutSpec};
mod frame_query;
pub use frame_query::*;
mod bounds;
pub use bounds::bounds as draw_bounds;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One allowlist for author-time labels and the typesetter's untrusted inputs.
pub fn alias_character(c: char) -> bool {
    c.is_alphanumeric() || c == ' ' || "_^()[]+-*/.,:|%′∇∞∂∆∑∏⋅×−‖√".contains(c)
}
pub type Point = [f64; 2];
pub type Rect = [f64; 4]; // x,y,width,height in vu
pub type Color = [u8; 4]; // unpremultiplied sRGB
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Diagnostic {
    pub code: String,
    pub severity: String,
    pub layer: String,
    pub message: String,
    pub beat_id: Option<String>,
    pub line: Option<usize>,
    pub col: Option<usize>,
    pub metrics: BTreeMap<String, serde_json::Value>,
    pub suggestions: Vec<String>,
}
impl Diagnostic {
    pub fn error(code: &str, layer: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            severity: "Error".into(),
            layer: layer.into(),
            message: message.into(),
            beat_id: None,
            line: None,
            col: None,
            metrics: BTreeMap::new(),
            suggestions: vec![],
        }
    }
}
pub type Result<T> = std::result::Result<T, Diagnostic>;
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SemanticScene {
    pub dsl_version: String,
    pub name: String,
    pub seed: u64,
    pub theme: String,
    pub aspect: [u32; 2],
    pub world: BTreeMap<String, Entity>,
    pub equations: BTreeMap<String, String>,
    pub beats: Vec<Beat>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entity {
    pub value: Value,
    pub role: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Value {
    Procedural {
        program: String,
        params: Vec<f64>,
        envelope: Rect,
        tier: String,
    },
    Scalar(f64),
    Vector(Vec<f64>),
    Matrix(Vec<Vec<f64>>),
    Expression(String),
    Polyline(Vec<Point>),
    Mesh {
        vertices: Vec<[f64; 3]>,
        faces: Vec<[usize; 3]>,
    },
    Field {
        variables: Vec<String>,
        expression: String,
        parameters: BTreeMap<String, f64>,
    },
    Tensor {
        rank: [usize; 2],
        symmetric: bool,
        components: Option<Vec<Vec<f64>>>,
        expression: Option<String>,
    },
    Connection {
        metric: String,
    },
    Symbolic {
        expression: String,
        rank: [usize; 2],
    },
    ContourView {
        field: String,
        levels: Option<Vec<f64>>,
        legend: bool,
    },
    CurveBundle(Vec<Vec<Point>>),
    Region {
        center: Point,
        extent: f64,
        field: String,
    },
    Assumption {
        statement: String,
    },
    Discrete(DiscreteRecipe),
    Parameter(f64),
    Readout(ScalarProgram),
    Geometry(GeometryRecipe),
    Distribution(DistributionSpec),
    DynamicDistribution(DistributionModel),
    SurfaceCurve(Vec<[f64; 3]>),
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(tag = "family", rename_all = "snake_case")]
pub enum DistributionSpec {
    Normal { mean: f64, stddev: f64 },
    Binomial { trials: u32, probability: f64 },
    Beta { alpha: f64, beta: f64 },
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DistributionModel {
    pub initial: DistributionSpec,
    pub inputs: [ScalarInput; 2],
}
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ArrowLength {
    #[default]
    Compressed,
    Direction,
    /// World units per unit of vector magnitude, constant across samples and time.
    Proportional {
        scale: f64,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DistributionView {
    Density {
        range: [f64; 2],
    },
    Samples {
        count: usize,
        seed: u64,
        #[serde(default)]
        layout: noema_math::SampleLayout,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ScalarInput {
    pub expression: String,
    pub constants: BTreeMap<String, f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DiscreteRecipe {
    Array {
        rows: Vec<Vec<f64>>,
    },
    Graph {
        nodes: Vec<String>,
        edges: Vec<[usize; 2]>,
    },
    Pointer {
        array: String,
        index: ScalarInput,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GeometryRecipe {
    Distribution {
        model: Box<DistributionModel>,
        view: DistributionView,
    },
    Parametric {
        components: [String; 2],
        range: [f64; 2],
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        breaks: Vec<f64>,
    },
    VectorField {
        components: [String; 2],
        x: [f64; 2],
        y: [f64; 2],
        samples: usize,
        #[serde(default)]
        length: ArrowLength,
    },
    InfiniteLine {
        from: Point,
        to: Point,
    },
    PointSet {
        points: Vec<Point>,
    },
    PolygonSet {
        paths: Vec<Vec<Point>>,
        fill: bool,
    },
    Axes {
        x: [f64; 2],
        y: Option<[f64; 2]>,
        step: f64,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        labels: bool,
    },
    Plot {
        function: String,
        range: [f64; 2],
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        breaks: Vec<f64>,
    },
    Secant {
        function: String,
        at: ScalarInput,
        step: ScalarInput,
    },
    Tangent {
        function: String,
        at: ScalarInput,
    },
    Area {
        function: String,
        range: [f64; 2],
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        breaks: Vec<f64>,
    },
    Riemann {
        function: String,
        range: [f64; 2],
        count: ScalarInput,
    },
    Stroke {
        points: Vec<Point>,
        closed: bool,
        fill: bool,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Beat {
    pub id: String,
    pub template: String,
    pub weights: Vec<f64>,
    pub phrasing: String,
    pub caption: String,
    pub slots: BTreeMap<String, Vec<String>>,
    pub cues: Vec<Cue>,
    pub transition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas_carryover: Option<CanvasCarryover>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<ReadSubject>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReadSubject {
    pub entity: String,
    pub axis: ReadAxis,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ReadAxis {
    X,
    Y,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CanvasCarryover {
    Exit,
    BackdropDim,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Cue {
    pub id: String,
    pub min: f64,
    pub pref: f64,
    pub max: f64,
    pub after: Vec<String>,
    pub narration_span: Option<String>,
    pub actions: Vec<Action>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Action {
    pub kind: String,
    pub targets: Vec<String>,
    pub by: Option<String>,
    pub stagger: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callout: Option<CalloutSpec>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AudioAnchor {
    pub start: f64,
    pub end: f64,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct VisualInstanceId {
    pub math_id: String,
    pub instance_path: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", content = "points", rename_all = "snake_case")]
pub enum PathOp {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Close,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Asset {
    pub width: f64,
    pub height: f64,
    pub parts: Vec<AssetPart>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AssetPart {
    pub node: String,
    pub source: Option<[usize; 2]>,
    pub structural: bool,
    pub path: Vec<PathOp>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Shape {
    Mesh {
        vertices: Vec<[f64; 3]>,
        faces: Vec<[usize; 3]>,
    },
    Line {
        a: Point,
        b: Point,
        width: f64,
    },
    Polyline {
        points: Vec<Point>,
        width: f64,
        closed: bool,
        fill: bool,
    },
    Rect {
        rect: Rect,
        radius: f64,
    },
    Circle {
        center: Point,
        radius: f64,
    },
    Asset {
        key: String,
        origin: Point,
        scale: f64,
    },
    /// Orthographic mesh with view-space normals and optional sRGB vertex albedo.
    LitMesh {
        vertices: Vec<[f64; 3]>,
        faces: Vec<[usize; 3]>,
        normals: Vec<[f64; 3]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        vertex_colors: Vec<[u8; 3]>,
    },
    /// A screen-width stroke tested against the same depth buffer as meshes.
    SurfaceCurve {
        points: Vec<[f64; 3]>,
        width: f64,
        /// A small offset towards the viewer, in the units of vertex depth.
        depth_bias: f64,
    },
    /// Lit rectangular grid, row major. Each cell uses the diagonal from
    /// its upper-right to its lower-left vertex. No face buffer is stored.
    Grid {
        size: [usize; 2],
        vertices: Vec<[f64; 3]>,
        normals: Vec<[f64; 3]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        vertex_colors: Vec<[u8; 3]>,
    },
}

fn valid_grid([nx, ny]: [usize; 2], vertices: usize, normals: usize, colors: usize) -> bool {
    nx >= 2
        && ny >= 2
        && nx.checked_mul(ny) == Some(vertices)
        && normals == vertices
        && (colors == 0 || colors == vertices)
}
impl Shape {
    /// Build a row-major surface from projected [x, y, depth] coordinates.
    /// Derive view-space unit normals by central differences, with one-sided
    /// differences at boundaries. A collapsed tangent uses a camera-facing
    /// normal. Supply Grid directly when analytic normals are available.
    pub fn lit_grid(
        size: [usize; 2],
        vertices: Vec<[f64; 3]>,
        vertex_colors: Vec<[u8; 3]>,
    ) -> std::result::Result<Self, String> {
        let [nx, ny] = size;
        if !valid_grid(size, vertices.len(), vertices.len(), vertex_colors.len())
            || !vertices.iter().flatten().all(|x| x.is_finite())
        {
            return Err("invalid grid dimensions, vertices or colors".into());
        }
        let diff = |a: usize, b: usize| -> [f64; 3] {
            std::array::from_fn(|j| vertices[b][j] - vertices[a][j])
        };
        let mut normals = Vec::with_capacity(vertices.len());
        for y in 0..ny {
            for x in 0..nx {
                let k = y * nx + x;
                let u = diff(
                    k - usize::from(y > 0) * nx,
                    k + usize::from(y + 1 < ny) * nx,
                );
                let v = diff(k - usize::from(x > 0), k + usize::from(x + 1 < nx));
                let cross: [f64; 3] = std::array::from_fn(|j| {
                    u[(j + 1) % 3] * v[(j + 2) % 3] - u[(j + 2) % 3] * v[(j + 1) % 3]
                });
                let len = cross[0].hypot(cross[1]).hypot(cross[2]);
                if !len.is_finite() {
                    return Err("nonfinite grid normal".into());
                }
                normals.push(if len == 0. {
                    [0., 0., -1.]
                } else {
                    cross.map(|v| v / len)
                });
            }
        }
        Ok(Self::Grid {
            size,
            vertices,
            normals,
            vertex_colors,
        })
    }
    pub fn is_depth_tested(&self) -> bool {
        matches!(
            self,
            Self::Mesh { .. }
                | Self::Grid { .. }
                | Self::LitMesh { .. }
                | Self::SurfaceCurve { .. }
        )
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Draw {
    #[serde(default)]
    pub camera_origin: Option<Point>,
    #[serde(default)]
    pub screen_offset: Point,
    pub id: VisualInstanceId,
    pub layer: i32,
    pub shape: Shape,
    pub color: Color,
    pub opacity: f64,
    pub semantic: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Key {
    pub time: f64,
    pub draw: Draw,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Track {
    pub keys: Vec<Key>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BeatTime {
    pub id: String,
    pub start: f64,
    pub end: f64,
    pub template: String,
    pub phrasing: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CueTime {
    pub id: String,
    pub beat_id: String,
    pub start: f64,
    pub end: f64,
    pub reading_floor: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CameraKey {
    pub time: f64,
    pub pose: [f64; 3],
    pub velocity: [f64; 3],
    pub acceleration: [f64; 3],
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Barrier {
    pub beat_id: String,
    pub time: f64,
    pub cache_key: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ResolvedScene {
    pub ir_schema_version: u32,
    pub dsl_version: String,
    pub name: String,
    pub seed: u64,
    pub content_hash: String,
    pub font_manifest_sha256: String,
    pub viewport: Point,
    pub background: Color,
    pub duration: f64,
    pub beats: Vec<BeatTime>,
    pub cues: Vec<CueTime>,
    pub phrase_barriers: Vec<Barrier>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub captions: Vec<CaptionSpan>,
    pub camera_track: Vec<CameraKey>,
    pub assets: BTreeMap<String, Asset>,
    pub tracks: Vec<Track>,
    pub diagnostics: Vec<Diagnostic>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parameters: BTreeMap<String, ParameterTrack>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_semantics: Option<FrameSemantics>,
    #[serde(default, skip_serializing_if = "MotionPlan::is_empty")]
    pub motion: MotionPlan,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ParameterTrack {
    pub initial: f64,
    pub spans: Vec<ParameterSpan>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ParameterSpan {
    pub start: f64,
    pub end: f64,
    pub from: f64,
    pub to: f64,
    #[serde(default, skip_serializing_if = "SweepScale::is_linear")]
    pub scale: SweepScale,
}
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SweepScale {
    #[default]
    Linear,
    Log,
}
impl SweepScale {
    fn is_linear(&self) -> bool {
        *self == Self::Linear
    }
}
impl ParameterTrack {
    pub fn at(&self, t: f64) -> f64 {
        let i = self.spans.partition_point(|span| span.start <= t);
        if i == 0 {
            return self.initial;
        }
        let span = &self.spans[i - 1];
        if t >= span.end {
            return span.to;
        }
        if t <= span.start {
            return span.from;
        }
        let progress = cue_progress(t, span.start, span.end);
        match span.scale {
            SweepScale::Linear => span.from * (1. - progress) + span.to * progress,
            SweepScale::Log => {
                libm::exp(libm::log(span.from) * (1. - progress) + libm::log(span.to) * progress)
            }
        }
    }
}
#[derive(Debug, Clone)]
pub struct FrameScene {
    pub viewport: Point,
    pub background: Color,
    pub draws: Vec<Draw>,
    pub camera: [f64; 3],
}

mod readout;
pub use readout::{arrange_pointers, PointerBinding, READOUT_CHARACTERS};
mod evaluate;
pub mod raster3d;
pub use evaluate::*;
mod contours;
pub use contours::*;
mod plot;
pub use plot::*;
mod motion;
pub use motion::*;
mod samples;
pub use samples::SampleSpan;
mod integrity;
pub use integrity::*;
#[cfg(target_arch = "wasm32")]
mod wasm;
