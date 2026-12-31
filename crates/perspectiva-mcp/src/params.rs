//! Parameters of the tools. Field comments become the descriptions AI clients read.

use perspectiva_construction::{Color, Group, Layer, Level, Palette};
use perspectiva_export::{Fit, Format, Paper};
use perspectiva_project::{
    ExerciseKind, LightSource, Opening, OpeningKind, Orientation, PlacedCircle, Program, Shape, Template,
    View, Volume,
};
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
    /// Absolute path of a `.perspectiva` or `.perspectiva.json` file.
    pub path: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct SaveProject {
    /// Absolute path ending in `.perspectiva`, or in `.perspectiva.json` for a project without an
    /// imported model.
    pub path: String,
    /// Replace the file if there is one. False by default.
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct ImportModel {
    /// Absolute path of a `.bimcraft`, `.bimc`, `.skp`, `.sketchcraft`, `.obj`, `.glb`, `.ifc` or `.rvt`
    /// file.
    pub path: String,
    /// Take a newer state of the model already imported and keep the project's views. False by
    /// default: a new project is made around the model.
    #[serde(default)]
    pub keep_views: bool,
    /// Take the model again by itself each time its file is saved. True by default.
    pub follow: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ShowOnTablet {
    pub on: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
pub struct FollowModel {
    /// Take each new state of the file as it is saved, or no more.
    pub follow: Option<bool>,
    /// Keep the drawings already on the sheets of the BIMCraft or SketchCraft model up to date, while it is
    /// open there: they are drawn again when they change, after ten seconds without a change. Each
    /// time is a step to undo there. Remembered for that model.
    pub keep_sheets: Option<bool>,
    /// Read the file again now.
    #[serde(default)]
    pub refresh: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct OpenLive {
    /// `bimcraft` or `sketchcraft`.
    pub program: Program,
}

#[derive(Deserialize, JsonSchema)]
pub struct SendViews {
    /// Identifiers of the views, as list_views gives them; the one drawn when left out.
    #[serde(default)]
    pub views: Vec<String>,
}

#[derive(Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ButtonsWanted {
    /// Only tell whether they are there.
    #[default]
    Tell,
    Install,
    Remove,
}

#[derive(Deserialize, JsonSchema)]
pub struct ProgramButtons {
    /// One program only: `bimcraft` or `sketchcraft`. Both when left out.
    pub program: Option<Program>,
    #[serde(default)]
    pub action: ButtonsWanted,
    /// Have PERSPECTIVA open by itself when one of these buttons asks for a drawing, or no more: a part of
    /// it then starts with Windows, without a window. Only when the person wants it.
    pub open_when_asked: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
pub struct AdjustModel {
    /// Metres one unit of the file stands for: 1 metres, 0.01 centimetres, 0.001 millimetres, 0.0254
    /// inches, 0.3048 feet.
    pub scale: Option<f64>,
    /// Quarter turns about the x axis from the file as it is: 1 stands up a model lying on its back.
    pub quarters: Option<u8>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Storey {
    /// Height of the storey's floor, metres, as survey_model lists them. The one of the current view
    /// by default.
    pub floor: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
pub struct FrameRoom {
    /// Any point in the room, x and y in metres.
    pub point: [f64; 2],
    /// Height of the storey's floor, metres. The one of the current view by default.
    pub floor: Option<f64>,
    /// `one_point` faces one of the longest walls, `two_point` sees the room at 45°.
    pub view: Option<View>,
    pub eye_height: Option<f64>,
    /// Name of the new view; `Vue 2`, `Vue 3`… by default.
    pub name: Option<String>,
    /// Change the current view instead of adding one. False by default.
    #[serde(default)]
    pub replace: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct PlaceCamera {
    /// Where the observer stands, x and y in metres.
    pub eye: [f64; 2],
    /// What they look at, x and y in metres.
    pub target: [f64; 2],
    /// Height of the floor they stand on, metres. The one of the current view by default.
    pub floor: Option<f64>,
    /// Eye above that floor, metres: 1.60 standing, 1.20 seated.
    pub eye_height: Option<f64>,
    /// Horizontal field of view, degrees.
    pub field_of_view: Option<f64>,
    /// Bring the sight square or at 45° to the walls when it is within 4° of it. True by default.
    pub align: Option<bool>,
    /// Name of the new view.
    pub name: Option<String>,
    /// Move the camera of the current view instead of adding a view. False by default.
    #[serde(default)]
    pub replace: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct ViewId {
    /// Identifier from list_views.
    pub id: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct RenameView {
    /// Identifier from list_views.
    pub id: String,
    pub name: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct AddView {
    /// Name of the new view.
    pub name: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Orient {
    /// `frontal` faces a wall squarely, `diagonal` is at 45° to the walls.
    pub to: Orientation,
}

#[derive(Deserialize, JsonSchema)]
pub struct ListObjects {
    /// Only this kind: wall, floor, ceiling, roof, column, stairs, site, door, window, furniture,
    /// fixture or unclassified.
    pub category: Option<String>,
    /// First object listed, from 0.
    #[serde(default)]
    pub from: usize,
    /// How many are listed, 200 by default.
    pub count: Option<usize>,
}

/// Which views to export.
#[derive(Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Which {
    /// Facing each of the four walls of the room, and at 45° to each.
    #[default]
    Walls,
    /// The views kept in the project.
    Saved,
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
    #[serde(default)]
    pub ids: Vec<String>,
    /// Every object of a kind, as list_objects names them (`roof`, `furniture`…).
    pub category: Option<String>,
    pub visible: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct SetObserver {
    /// Metres east: of the volume's origin corner, or of an imported model's own origin.
    pub x: Option<f64>,
    /// Metres north.
    pub y: Option<f64>,
    /// Eye above the floor, metres.
    pub eye_height: Option<f64>,
    /// Height of the floor stood on, metres.
    pub floor: Option<f64>,
    /// Open the room looked at when the eye is outside it.
    pub open_room: Option<bool>,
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
    /// Lay the construction plan over the drawing, with the eye and the sight lines that come down from
    /// it, on the screen and in exports; or take it away. No level does it.
    pub plan: Option<bool>,
    /// True: absolutely every line of every object, out to the vanishing points, with the plan and the
    /// sketch. The other fields then apply over it.
    #[serde(default)]
    pub everything: bool,
    /// Put the sketch in the corner of the sheet (small plan in squares with the observer, names and
    /// heights, and the wall faced beside it), or take it away. No level does it. Lines then go across
    /// the whole sheet.
    pub sketch: Option<bool>,
    /// Side of the squares the sketch and the perspective are cut in, metres; 0 lets the program choose.
    pub side: Option<f64>,
    /// Whole groups of layers turned on or off.
    #[serde(default)]
    pub groups: BTreeMap<Group, bool>,
    /// Layers turned on or off whatever the level and the groups say.
    #[serde(default)]
    pub layers: BTreeMap<Layer, bool>,
    /// Show this one kind of construction alone with the drawing itself: to explain it, for instance.
    pub only: Option<Layer>,
    /// Draw how these objects alone are set up (box, plan on the floor, heights, vanishing lines), by
    /// their ids from list_objects. An empty list: every object again.
    pub objects: Option<Vec<String>>,
    /// Forget the layers turned on or off before. False by default.
    #[serde(default)]
    pub reset_layers: bool,
    /// Grid spacing, metres.
    pub grid: Option<f64>,
    /// `colour`, or `graphite`: black alone, told apart by strength as with a pencil.
    pub palette: Option<Palette>,
    /// Strength of all construction lines together, 0 to 2, over the opacity of each: 1 as they are,
    /// 0.5 half as strong.
    pub strength: Option<f32>,
    /// The same for each group, over the other two; the drawing itself is the group `drawing`.
    #[serde(default)]
    pub group_strengths: BTreeMap<Group, f32>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SetLight {
    /// Draw shadows or not. True by default.
    pub on: Option<bool>,
    /// The sun or a lamp. A lamp in the middle of the room, or the sun over the observer's shoulder,
    /// when there was no light yet.
    pub source: Option<LightSource>,
    /// Between two lines of hatching, millimetres on a picture 36 mm wide (0.35 to begin with).
    pub hatch: Option<f64>,
    /// In a room, let the sun in from above and through the walls cut away. Otherwise it only enters
    /// by the windows.
    pub open: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
pub struct CutView {
    /// Two points of the plan, metres: the building is cut along their line, from floor to roof, and
    /// what is on the observer's side of it goes.
    pub along: Option<[[f64; 2]; 2]>,
    /// Or a height, metres: what is above goes, as in a plan.
    pub height: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
pub struct UpdateCut {
    /// As cut_view gives it.
    pub index: usize,
    /// Moves it by this much towards the part it keeps, metres.
    pub slide: Option<f64>,
    /// Keeps the other part.
    #[serde(default)]
    pub turn: bool,
    /// Takes it away.
    #[serde(default)]
    pub remove: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct AddCircles {
    pub circles: Vec<PlacedCircle>,
}

/// A length to measure.
#[derive(Deserialize, JsonSchema)]
pub struct NewDimension {
    /// Ends of what is measured, metres in space: take them from list_corners or list_objects.
    pub from: [f64; 3],
    pub to: [f64; 3],
    /// From what is measured to the line of the dimension, metres in space. Chosen clear of the model
    /// when left out.
    pub offset: Option<[f64; 3]>,
    /// Written instead of the length.
    pub text: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct AddDimensions {
    pub dimensions: Vec<NewDimension>,
}

#[derive(Deserialize, JsonSchema)]
pub struct NewNote {
    pub text: String,
    /// Where the text starts, picture millimetres from the principal point, as project_points gives.
    pub at: Option<[f64; 2]>,
    /// A point of space the text is joined to by a line, and stands beside when `at` is left out.
    pub about: Option<[f64; 3]>,
    /// Height of the letters, millimetres on paper: 3 by default.
    pub height: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
pub struct AddNotes {
    pub notes: Vec<NewNote>,
}

#[derive(Deserialize, JsonSchema)]
pub struct DrawStroke {
    /// Picture millimetres from the principal point, y up: project_points turns points of space into
    /// them.
    pub points: Vec<[f64; 2]>,
    /// Red, green, blue, 0 to 255. Black by default.
    pub color: Option<Color>,
    /// Millimetres on paper: 0.35 by default.
    pub width: Option<f32>,
    /// Width at each point, millimetres on paper, for a line that swells as one drawn by a pen: as many
    /// as points. Nothing for the same width everywhere. Only seen on a line that is not see-through.
    #[serde(default)]
    pub widths: Vec<f32>,
    /// 0 to 1.
    pub opacity: Option<f32>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Erase {
    /// Where the eraser goes, picture millimetres from the principal point, y up.
    pub points: Vec<[f64; 2]>,
    /// Half its width, picture millimetres.
    pub radius: f64,
    /// Leave the model, its shadows and what was written. False by default.
    #[serde(default)]
    pub construction_only: bool,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Added {
    Circles,
    Dimensions,
    Notes,
    /// Strokes made by hand and the marks of the eraser, in one list.
    Retouches,
}

#[derive(Deserialize, JsonSchema)]
pub struct RemoveAdded {
    pub kind: Added,
    /// Position in its list, from 0, as list_annotations gives them.
    pub index: usize,
}

#[derive(Deserialize, JsonSchema)]
pub struct Corners {
    /// Only corners within 5 mm of this point of the picture, the nearest first.
    pub near: Option<[f64; 2]>,
    /// How many are listed, 60 by default.
    pub count: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SetStyle {
    pub layer: Layer,
    /// Red, green, blue, 0 to 255.
    pub color: Option<Color>,
    /// Millimetres on paper.
    pub width: Option<f32>,
    /// From 0, which cannot be seen, to 1.
    pub opacity: Option<f32>,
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
pub struct Board {
    /// Which one, from 1 (the default).
    pub board: Option<usize>,
    /// 110 by default.
    pub dpi: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ExportBoards {
    /// Absolute path ending in .pdf.
    pub path: String,
    /// Those of every view, and not only of the one drawn. False by default.
    #[serde(default)]
    pub all_views: bool,
    /// Replace the file if there is one. False by default.
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct ExportExercise {
    /// Absolute path ending in .pdf.
    pub path: String,
    pub exercise: ExerciseKind,
    /// The object to set up, for `placing`; the first one of the view by default.
    pub object: Option<String>,
    /// Replace the file if there is one. False by default.
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct ExportViews {
    /// Absolute path of the folder to write to; made if missing.
    pub folder: String,
    pub formats: Vec<Format>,
    #[serde(default)]
    pub which: Which,
    /// For the saved views: one PDF with a page for each, and one archive for each other format. False
    /// by default.
    #[serde(default)]
    pub one_file: bool,
    /// Replace files that exist. False by default.
    #[serde(default)]
    pub overwrite: bool,
}
