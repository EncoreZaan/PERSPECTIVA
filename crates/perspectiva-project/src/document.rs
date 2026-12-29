use crate::{Model, ProjectError, Template, Volume, invalid, within};
use perspectiva_camera::{
    Camera, DEFAULT_EYE_HEIGHT, DEFAULT_FIELD_OF_VIEW, EYE_HEIGHT_RANGE, Lens, MIN_NEAR, Placement, Side,
    ViewPreset, compose,
};
use perspectiva_construction::{ConstructionOptions, Drawing, Layer, Level, Styles, build};
use perspectiva_export::{Fit, Format, Paper, SheetOptions, export};
use perspectiva_geometry::{Point2, Point3, Vector3};
use perspectiva_projection::{PerspectiveKind, Projector, VanishingPoint};
use perspectiva_scene::Scene;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Version of the project format.
pub const SCHEMA: u32 = 1;

/// The observer, in the units people use: metres, degrees and picture millimetres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Observer {
    /// Metres east of the volume's origin corner.
    pub x: f64,
    /// Metres north of the volume's origin corner.
    pub y: f64,
    /// Height of the eye above the finished floor, metres (1.00 to 1.90).
    pub eye_height: f64,
    /// Direction of sight in plan, degrees counter-clockwise from east (90 looks north).
    pub heading: f64,
    /// Inclination of the sight, degrees, positive upwards. 0 keeps verticals parallel.
    pub pitch: f64,
    /// Horizontal field of view, degrees. Independent of `heading`.
    pub field_of_view: f64,
    /// Width of the picture over its height.
    pub aspect: f64,
    /// Reframing without tilting, millimetres on a picture 36 mm wide.
    #[serde(default)]
    pub shift_x: f64,
    #[serde(default)]
    pub shift_y: f64,
    /// Distance of the cutting plane from the eye, metres: nothing nearer is drawn.
    pub cut: f64,
}

/// Kinds of view that can be composed automatically.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum View {
    /// One vanishing point, square to a wall.
    #[default]
    OnePoint,
    /// Two vanishing points, at an angle to the walls, verticals parallel.
    TwoPoint,
    /// Three vanishing points: at an angle and inclined.
    ThreePoint,
}

fn north() -> u8 {
    1
}

fn half_right_angle() -> f64 {
    45.0
}

/// What view to compose. Eye height and field of view are kept from the observer.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ViewRequest {
    pub view: View,
    /// Wall faced: 0 east, 1 north, 2 west, 3 south. For angled views, the wall the angle is
    /// counted from.
    #[serde(default = "north")]
    pub wall: u8,
    /// Degrees between the sight and the direction square to `wall`, counter-clockwise, for two- and
    /// three-point views (45 by default).
    #[serde(default = "half_right_angle")]
    pub angle: f64,
    /// For one-point views of a room: stand in the room instead of cutting away the wall behind.
    #[serde(default)]
    pub inside: bool,
}

impl ViewRequest {
    pub fn new(view: View, wall: u8) -> Self {
        Self {
            view,
            wall,
            angle: half_right_angle(),
            inside: false,
        }
    }
}

/// Paper used by exports.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SheetSetup {
    pub paper: Paper,
    /// Millimetres.
    pub margin: f64,
    pub fit: Fit,
}

/// A project: a model, an observer and how the drawing is made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Document {
    /// Version of the project format.
    pub schema: u32,
    pub name: String,
    pub model: Model,
    pub observer: Observer,
    /// Identifiers of the objects not shown.
    #[serde(default)]
    pub hidden: BTreeSet<String>,
    /// Spacing of the construction grids, metres.
    pub grid: f64,
    pub level: Level,
    /// Layers turned on or off whatever the level says.
    #[serde(default)]
    pub layers: BTreeMap<Layer, bool>,
    #[serde(default)]
    pub styles: Styles,
    pub sheet: SheetSetup,
}

/// A vanishing point as given in reports.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct VanishingReport {
    /// Direction of the volume it belongs to: `width` (x), `depth` (y) or `height` (z).
    pub direction: &'static str,
    /// PF1, PF2 or PF3; none when the images of these lines are parallel.
    pub label: Option<&'static str>,
    /// Picture millimetres from the principal point, on a picture 36 mm wide; y up.
    pub position: Option<[f64; 2]>,
    pub in_frame: bool,
}

/// What a drawing is made of, in numbers.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Report {
    /// Calculated from the vanishing points: 1, 2 or 3.
    pub finite_vanishing_points: u8,
    pub vanishing_points: Vec<VanishingReport>,
    /// Height of the horizon in the picture straight above or below the principal point, mm.
    pub horizon_y: Option<f64>,
    pub focal_length_mm: f64,
    /// Lower left and upper right corners of the frame, picture millimetres.
    pub frame: [[f64; 2]; 2],
    /// Distance from the eye to the plane where measurements are true, metres.
    pub picture_plane_distance: f64,
    /// Picture millimetres for a metre on that plane.
    pub scale_mm_per_metre: f64,
    /// Lines on each layer.
    pub lines: BTreeMap<Layer, usize>,
}

impl Document {
    pub fn new(template: Template) -> Self {
        let name = match template {
            Template::Cube => "Cube",
            Template::SimpleRoom => "Pièce simple",
            Template::FurnishedRoom => "Pièce meublée",
        };
        let mut d = Self {
            schema: SCHEMA,
            name: name.into(),
            model: Model::template(template),
            observer: Observer {
                x: 0.0,
                y: 0.0,
                eye_height: DEFAULT_EYE_HEIGHT,
                heading: 90.0,
                pitch: 0.0,
                field_of_view: DEFAULT_FIELD_OF_VIEW,
                aspect: 1.414,
                shift_x: 0.0,
                shift_y: 0.0,
                cut: 0.05,
            },
            hidden: BTreeSet::new(),
            grid: if template == Template::Cube { 0.25 } else { 0.5 },
            level: Level::default(),
            layers: BTreeMap::new(),
            styles: Styles::default(),
            sheet: SheetSetup {
                paper: Paper::default(),
                margin: 10.0,
                fit: Fit::default(),
            },
        };
        d.compose(match template {
            Template::Cube => ViewRequest::new(View::TwoPoint, 0),
            _ => ViewRequest::new(View::OnePoint, 1),
        });
        d
    }

    pub fn check(&self) -> Result<(), ProjectError> {
        self.model.check()?;
        let o = &self.observer;
        within(
            "the eye height",
            o.eye_height,
            *EYE_HEIGHT_RANGE.start(),
            *EYE_HEIGHT_RANGE.end(),
        )?;
        within("the field of view", o.field_of_view, 10.0, 120.0)?;
        within("the pitch", o.pitch, -80.0, 80.0)?;
        within("the picture's aspect", o.aspect, 0.2, 5.0)?;
        within("the cutting distance", o.cut, MIN_NEAR, 1000.0)?;
        for (name, v) in [
            ("x", o.x),
            ("y", o.y),
            ("shift_x", o.shift_x),
            ("shift_y", o.shift_y),
        ] {
            within(&format!("the observer's {name}"), v, -1000.0, 1000.0)?;
        }
        within("the heading", o.heading, -3600.0, 3600.0)?;
        within("the grid spacing", self.grid, 0.01, 100.0)?;
        for s in self.styles.0.values() {
            within("a line width", f64::from(s.width), 0.0, 10.0)?;
            for v in s.dash.into_iter().flatten() {
                within("a dash", f64::from(v), 0.05, 100.0)?;
            }
        }
        Ok(())
    }

    /// Places the observer for a view of the volume.
    pub fn compose(&mut self, request: ViewRequest) {
        let quarter = request.wall % 4;
        let angle = request.angle.to_radians();
        let preset = match request.view {
            View::OnePoint => {
                let placement = if request.inside {
                    Placement::Inside
                } else {
                    Placement::Cutaway
                };
                ViewPreset::Frontal { quarter, placement }
            }
            View::TwoPoint => ViewPreset::Oblique { quarter, angle },
            View::ThreePoint => ViewPreset::Inclined { quarter, angle },
        };
        let side = if self.model.volume == Volume::Room {
            Side::Interior
        } else {
            Side::Exterior
        };
        let o = self.observer;
        let lens = Lens::with_field_of_view(o.field_of_view, o.aspect);
        let c = compose(&self.model.volume_box(), side, preset, o.eye_height, lens);
        self.observer = Observer {
            x: c.eye.x,
            y: c.eye.y,
            heading: c.heading.to_degrees(),
            pitch: c.pitch.to_degrees(),
            shift_x: c.lens.shift.x,
            shift_y: c.lens.shift.y,
            cut: c.near,
            ..o
        };
    }

    /// The request the observer stands for, whoever placed it. `last` is kept as long as it still
    /// describes the view: a direction alone does not say from which wall its angle was counted.
    pub fn view_request(&self, last: ViewRequest) -> ViewRequest {
        let o = &self.observer;
        let turn = |a: f64, b: f64| (a - b + 180.0).rem_euclid(360.0) - 180.0;
        let nearest = (o.heading / 90.0).round();
        let square = turn(o.heading, nearest * 90.0).abs() < 1e-6;
        let view = match (o.pitch == 0.0, square) {
            (true, true) => View::OnePoint,
            (true, false) | (false, true) => View::TwoPoint,
            (false, false) => View::ThreePoint,
        };
        let eye = self.camera().eye;
        let volume = self.model.volume_box();
        let inside =
            view == View::OnePoint && self.model.volume == Volume::Room && volume.contains_in_plan(eye);
        let angle = if view == View::OnePoint { 0.0 } else { last.angle };
        if last.view == view && turn(o.heading, f64::from(last.wall % 4) * 90.0 + angle).abs() < 1e-6 {
            return ViewRequest { inside, ..last };
        }
        let quarter = if square {
            nearest
        } else {
            (o.heading / 90.0).floor()
        };
        let angle = if view == View::OnePoint {
            last.angle
        } else {
            (o.heading - quarter * 90.0).clamp(1.0, 89.0)
        };
        let wall = (0..4)
            .find(|w| f64::from(*w) == quarter.rem_euclid(4.0))
            .unwrap_or_default();
        ViewRequest {
            view,
            wall,
            angle,
            inside,
        }
    }

    pub fn camera(&self) -> Camera {
        let o = &self.observer;
        let mut lens = Lens::with_field_of_view(o.field_of_view, o.aspect);
        lens.shift = Point2::new(o.shift_x, o.shift_y);
        Camera {
            eye: Point3::new(o.x, o.y, self.model.volume_box().floor_z() + o.eye_height),
            heading: o.heading.to_radians(),
            pitch: o.pitch.to_radians(),
            lens,
            near: o.cut,
        }
    }

    pub fn scene(&self) -> Scene {
        self.model.scene(|id| self.hidden.contains(id))
    }

    pub fn drawing(&self) -> Result<Drawing, ProjectError> {
        Ok(build(
            &self.scene(),
            &self.camera(),
            ConstructionOptions { grid: self.grid },
        )?)
    }

    pub fn shows(&self, layer: Layer) -> bool {
        self.layers
            .get(&layer)
            .copied()
            .unwrap_or_else(|| layer.is_in(self.level))
    }

    pub fn sheet_options(&self, dpi: f64) -> SheetOptions {
        SheetOptions {
            paper: self.sheet.paper,
            margin: self.sheet.margin,
            fit: self.sheet.fit,
            layers: Layer::ALL.into_iter().filter(|l| self.shows(*l)).collect(),
            styles: self.styles.clone(),
            dpi,
        }
    }

    pub fn export(&self, format: Format, dpi: f64) -> Result<Vec<u8>, ProjectError> {
        Ok(export(&self.drawing()?, &self.sheet_options(dpi), format)?)
    }

    pub fn report(&self) -> Result<Report, ProjectError> {
        let d = self.drawing()?;
        let projector = Projector::new(&self.camera())?;
        let label = |p: Point2| {
            let marks = d.marks.iter().filter(|m| m.layer == Layer::VanishingPoints);
            marks
                .min_by(|a, b| a.at.distance(p).total_cmp(&b.at.distance(p)))
                .map(|m| m.label)
        };
        let vanishing_points = ["width", "depth", "height"]
            .into_iter()
            .zip(d.vanishing)
            .map(|(direction, v)| {
                let at = match v {
                    VanishingPoint::Finite(p) => Some(p),
                    VanishingPoint::Infinite(_) => None,
                };
                VanishingReport {
                    direction,
                    label: at.and_then(label),
                    position: at.map(|p| p.to_array()),
                    in_frame: at.is_some_and(|p| d.window.contains(p)),
                }
            })
            .collect();
        let mut lines = BTreeMap::new();
        for l in &d.lines {
            *lines.entry(l.layer).or_default() += 1;
        }
        Ok(Report {
            finite_vanishing_points: match d.kind {
                PerspectiveKind::OnePoint => 1,
                PerspectiveKind::TwoPoint => 2,
                PerspectiveKind::ThreePoint => 3,
            },
            vanishing_points,
            horizon_y: projector.horizon().map(|h| h.point.y),
            focal_length_mm: projector.focal(),
            frame: [d.window.min.to_array(), d.window.max.to_array()],
            picture_plane_distance: d.picture_plane,
            scale_mm_per_metre: d.scale,
            lines,
        })
    }

    /// Turns the observer to a point of the scene.
    pub fn look_at(&mut self, target: [f64; 3]) {
        let mut c = self.camera();
        c.look_at(Vector3::from_array(target));
        self.observer.heading = c.heading.to_degrees();
        self.observer.pitch = c.pitch.to_degrees();
    }

    pub fn to_json(&self) -> Result<String, ProjectError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Reads and checks a project.
    pub fn from_json(text: &str) -> Result<Self, ProjectError> {
        #[derive(Deserialize)]
        struct Header {
            schema: u32,
        }
        let Header { schema } = serde_json::from_str(text)?;
        if schema > SCHEMA {
            return Err(ProjectError::Newer {
                found: schema,
                supported: SCHEMA,
            });
        }
        if schema == 0 {
            return invalid("the project's format version is missing");
        }
        let d: Self = serde_json::from_str(text)?;
        d.check()?;
        Ok(d)
    }
}
