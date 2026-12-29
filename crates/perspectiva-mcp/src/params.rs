//! Parameters of the tools. Field comments become the descriptions AI clients read.

use perspectiva_construction::{Color, Layer, Level};
use perspectiva_export::{Fit, Format, Paper};
use perspectiva_project::{Opening, OpeningKind, Shape, Template, Volume};
use schemars::JsonSchema;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize, JsonSchema)]
pub struct NewProject {
    pub template: Template,
    /// Name of the project.
    pub name: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct LoadProject {
    /// The whole project as JSON text, as given by get_project.
    pub json: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct FilePath {
    /// Absolute path of a `.perspectiva.json` file.
    pub path: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct SaveProject {
    /// Absolute path ending in `.perspectiva.json`.
    pub path: String,
    /// Replace the file if there is one. False by default.
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct SetVolume {
    /// `room` is seen from within, `solid` from outside.
    pub volume: Option<Volume>,
    /// Width (x), metres.
    pub width: Option<f64>,
    /// Depth (y), metres.
    pub depth: Option<f64>,
    /// Height (z), metres.
    pub height: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
pub struct AddOpenings {
    pub openings: Vec<Opening>,
}

#[derive(Deserialize, JsonSchema)]
pub struct UpdateOpening {
    /// Position in the list of openings, from 0.
    pub index: usize,
    pub kind: Option<OpeningKind>,
    /// 0 east, 1 north, 2 west, 3 south.
    pub wall: Option<u8>,
    /// Metres from the wall's left end, seen from the room.
    pub offset: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub sill: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Index {
    /// Position in the list, from 0.
    pub index: usize,
}

#[derive(Deserialize, JsonSchema)]
pub struct NewItem {
    /// Unique identifier; made from the shape when left out.
    pub id: Option<String>,
    /// Name shown to people; the identifier when left out.
    pub name: Option<String>,
    #[serde(default)]
    pub shape: Shape,
    /// Centre of its base, metres from the volume's origin corner: x east, y north, z up.
    pub position: [f64; 3],
    /// Width, depth and height, metres, before rotation.
    pub size: [f64; 3],
    /// Degrees counter-clockwise seen from above. At 0 its back is to the north.
    #[serde(default)]
    pub rotation: f64,
}

#[derive(Deserialize, JsonSchema)]
pub struct AddObjects {
    pub objects: Vec<NewItem>,
}

#[derive(Deserialize, JsonSchema)]
pub struct UpdateObject {
    pub id: String,
    pub name: Option<String>,
    pub shape: Option<Shape>,
    pub position: Option<[f64; 3]>,
    pub size: Option<[f64; 3]>,
    pub rotation: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Ids {
    pub ids: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Duplicate {
    pub id: String,
    /// Displacement of the copy, metres.
    pub offset: [f64; 3],
    /// How many copies, each displaced from the one before. 1 by default.
    pub count: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SetVisibility {
    /// Identifiers from list_objects, building parts (`wall-1`, `ceiling`…) included.
    pub ids: Vec<String>,
    pub visible: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct SetObserver {
    /// Metres east of the volume's origin corner.
    pub x: Option<f64>,
    /// Metres north of the volume's origin corner.
    pub y: Option<f64>,
    /// Eye above the floor, 1.00 to 1.90 m.
    pub eye_height: Option<f64>,
    /// Direction of sight, degrees counter-clockwise from east (90 looks north).
    pub heading: Option<f64>,
    /// Degrees upwards; 0 keeps verticals parallel.
    pub pitch: Option<f64>,
    /// Horizontal field of view, degrees (10 to 120).
    pub field_of_view: Option<f64>,
    /// Width of the picture over its height.
    pub aspect: Option<f64>,
    /// Horizontal reframing, mm on a picture 36 mm wide.
    pub shift_x: Option<f64>,
    /// Vertical reframing, mm on a picture 36 mm wide.
    pub shift_y: Option<f64>,
    /// Cutting plane distance, metres.
    pub cut: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Walk {
    /// Metres along the sight, in plan.
    #[serde(default)]
    pub forward: f64,
    /// Metres to the right.
    #[serde(default)]
    pub right: f64,
    /// Degrees to turn, counter-clockwise.
    #[serde(default)]
    pub turn: f64,
}

#[derive(Deserialize, JsonSchema)]
pub struct Point {
    /// Metres from the volume's origin corner: x east, y north, z up.
    pub point: [f64; 3],
}

#[derive(Deserialize, JsonSchema)]
pub struct Points {
    /// Points in metres from the volume's origin corner: x east, y north, z up.
    pub points: Vec<[f64; 3]>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Direction {
    /// Any direction in space: x east, y north, z up.
    pub direction: [f64; 3],
}

#[derive(Deserialize, JsonSchema)]
pub struct SetConstruction {
    pub level: Option<Level>,
    /// Layers turned on or off whatever the level says.
    #[serde(default)]
    pub layers: BTreeMap<Layer, bool>,
    /// Forget the layers turned on or off before. False by default.
    #[serde(default)]
    pub reset_layers: bool,
    /// Grid spacing, metres.
    pub grid: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SetStyle {
    pub layer: Layer,
    /// Red, green, blue, 0 to 255.
    pub color: Option<Color>,
    /// Millimetres on paper.
    pub width: Option<f32>,
    /// Dash and gap lengths, mm on paper; an empty list makes the line solid.
    pub dash: Option<Vec<f32>>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SetSheet {
    pub paper: Option<Paper>,
    /// Millimetres.
    pub margin: Option<f64>,
    /// `frame` fills the sheet with the picture, `construction` shows it out to the vanishing points.
    pub fit: Option<Fit>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Render {
    /// Dots per inch: 100 by default, 300 at most here. Export a PNG for more.
    pub dpi: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ExportDrawing {
    /// Absolute path whose extension is that of the format.
    pub path: String,
    pub format: Format,
    /// Resolution of a PNG (300 by default).
    pub dpi: Option<f64>,
    /// Replace the file if there is one. False by default.
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct ExportViews {
    /// Absolute path of the folder to write to; made if missing.
    pub folder: String,
    pub formats: Vec<Format>,
    /// Replace files that exist. False by default.
    #[serde(default)]
    pub overwrite: bool,
}
