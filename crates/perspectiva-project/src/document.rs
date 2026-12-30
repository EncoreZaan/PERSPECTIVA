use crate::maquette::{pack, unpack};
use crate::{Maquette, Model, ProjectError, Template, invalid, within};
use perspectiva_camera::{
    Camera, DEFAULT_EYE_HEIGHT, DEFAULT_FIELD_OF_VIEW, EYE_HEIGHT_RANGE, Lens, MIN_NEAR, Placement, Side,
    ViewPreset, compose, frame,
};
use perspectiva_construction::{ConstructionOptions, Drawing, Layer, Level, Styles, build};
use perspectiva_export::{Fit, Format, Paper, SheetOptions, export};
use perspectiva_geometry::{Point2, Point3, UprightBox, Vector3, trig};
use perspectiva_projection::{PerspectiveKind, Projector, VanishingPoint};
use perspectiva_scene::{Category, Room, Scene};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Version of the project format.
pub const SCHEMA: u32 = 2;

/// Most views a project keeps.
const MAX_VIEWS: usize = 500;

/// The observer, in the units people use: metres, degrees and picture millimetres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Observer {
    /// Metres east: of the volume's origin corner, or of an imported model's own origin.
    pub x: f64,
    /// Metres north.
    pub y: f64,
    /// Height of the floor stood on, metres.
    #[serde(default)]
    pub floor: f64,
    /// Height of the eye above that floor, metres. 1.60 is a person standing.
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
    /// The point looked towards, in plan. It tells which room is drawn; three metres ahead when it
    /// was never chosen.
    #[serde(default)]
    pub target: Option<[f64; 2]>,
    /// Open the room of the target when the eye is outside it, cutting away the walls between.
    #[serde(default)]
    pub open_room: bool,
    /// The view was framed automatically, and stays framed when the eye height or the lens changes.
    #[serde(default)]
    pub framed: bool,
}

impl Observer {
    pub fn eye(&self) -> Point2 {
        Point2::new(self.x, self.y)
    }

    /// The point looked towards, in plan.
    pub fn target(&self) -> Point2 {
        self.target.map_or_else(|| self.ahead(3.0), Point2::from_array)
    }

    /// Stands at `eye` and looks level towards `target`.
    pub fn aim(&mut self, eye: Point2, target: Point2) {
        let d = target - eye;
        (self.x, self.y) = (eye.x, eye.y);
        if d.length() > 0.01 {
            self.heading = trig::atan2(d.y, d.x).to_degrees();
            self.target = Some(target.to_array());
        }
        (self.pitch, self.shift_x, self.shift_y) = (0.0, 0.0, 0.0);
        (self.cut, self.framed) = (0.05, false);
    }

    /// The directions the picture is held between, in plan: its left and right edges.
    pub fn field(&self) -> [Point2; 2] {
        let lens = Lens::with_field_of_view(self.field_of_view, self.aspect);
        let half = lens.picture_size().x / 2.0;
        [-half, half].map(|x| {
            let turn = trig::atan((x + self.shift_x) / lens.focal);
            let (s, c) = trig::sin_cos(self.heading.to_radians() - turn);
            Point2::new(c, s)
        })
    }

    /// The point `reach` metres along the sight, in plan.
    fn ahead(&self, reach: f64) -> Point2 {
        let (s, c) = trig::sin_cos(self.heading.to_radians());
        self.eye() + Point2::new(c, s) * reach
    }
}

/// How a view is turned to the walls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    /// Square to a wall: one vanishing point.
    Frontal,
    /// At 45° to the walls: two vanishing points.
    Diagonal,
}

/// A view kept in the project, as the views of a building model are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SavedView {
    pub id: String,
    pub name: String,
    pub observer: Observer,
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
    /// Stand in the room, instead of behind the walls that are then cut away to show it whole.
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
    /// The room or volume made here. Not used when a model was imported.
    pub model: Model,
    /// A model made in another program. In a `.perspectiva` archive it is a file of its own.
    #[serde(skip)]
    pub maquette: Option<Maquette>,
    /// Whether the project has such a model, for a file read without it to be refused.
    #[serde(default)]
    pub imported: bool,
    /// The view being drawn.
    pub observer: Observer,
    /// Every view, the one being drawn included.
    #[serde(default)]
    pub views: Vec<SavedView>,
    /// Identifier of the view being drawn.
    #[serde(default)]
    pub view: String,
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
            maquette: None,
            imported: false,
            views: Vec::new(),
            view: String::new(),
            observer: Observer {
                x: 0.0,
                y: 0.0,
                floor: 0.0,
                eye_height: DEFAULT_EYE_HEIGHT,
                heading: 90.0,
                pitch: 0.0,
                field_of_view: DEFAULT_FIELD_OF_VIEW,
                aspect: 1.414,
                shift_x: 0.0,
                shift_y: 0.0,
                cut: 0.05,
                target: None,
                open_room: true,
                framed: false,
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
        d.keep_view();
        d
    }

    /// A project around a model made in another program, seen at once: the largest room of its first
    /// floor facing a wall, or the whole of it from outside when it has no room.
    pub fn from_maquette(name: &str, maquette: Maquette) -> Self {
        let mut d = Self::new(Template::SimpleRoom);
        d.name = name.into();
        d.views.clear();
        d.view.clear();
        let survey = maquette.survey().clone();
        d.maquette = Some(maquette);
        d.imported = true;
        let scene = d.world();
        // The ground floor is the one at height zero, or nearest to it.
        let mut floors = survey.floors;
        floors.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
        let ground = floors.first().copied().unwrap_or(0.0);
        let rooms = |f: &f64| Some((*f, scene.rooms(*f, survey.yaw).first()?.0));
        let framed = floors
            .iter()
            .find_map(rooms)
            .is_some_and(|(floor, at)| d.frame_room(at.truncate(), floor));
        if !framed {
            let o = &mut d.observer;
            (o.floor, o.open_room) = (ground, false);
            o.target = Some(scene.volume.center().truncate().to_array());
            d.compose(ViewRequest::new(View::TwoPoint, 2));
        }
        d.keep_view();
        d
    }

    /// Takes a newer state of the model, keeping the views.
    pub fn update_maquette(&mut self, maquette: Maquette) {
        // What is no longer there needs not stay hidden.
        self.hidden
            .retain(|id| maquette.objects().iter().any(|o| o.id == *id));
        self.maquette = Some(maquette);
        self.imported = true;
    }

    /// Writes the observer into the view it belongs to; the first time, makes that view.
    pub fn keep_view(&mut self) {
        match self.views.iter_mut().find(|v| v.id == self.view) {
            Some(v) => v.observer = self.observer,
            None => {
                self.add_view(None);
            }
        }
    }

    /// Adds a view of what the observer sees, and draws it. The view drawn until now keeps its own.
    pub fn add_view(&mut self, name: Option<String>) -> String {
        let id = (1..)
            .map(|i| format!("view-{i}"))
            .find(|id| self.views.iter().all(|v| v.id != *id))
            .unwrap_or_default();
        let name = name.unwrap_or_else(|| {
            (1..)
                .map(|i| format!("Vue {i}"))
                .find(|n| self.views.iter().all(|v| v.name != *n))
                .unwrap_or_default()
        });
        self.views.push(SavedView {
            id: id.clone(),
            name,
            observer: self.observer,
        });
        self.view.clone_from(&id);
        id
    }

    /// Draws another of the views.
    pub fn open_view(&mut self, id: &str) -> Result<(), ProjectError> {
        self.keep_view();
        let Some(v) = self.views.iter().find(|v| v.id == id) else {
            return invalid(format!("there is no view `{id}`"));
        };
        self.observer = v.observer;
        self.view = id.into();
        Ok(())
    }

    /// Removes a view. A project always keeps one.
    pub fn remove_view(&mut self, id: &str) -> Result<(), ProjectError> {
        let Some(i) = self.views.iter().position(|v| v.id == id) else {
            return invalid(format!("there is no view `{id}`"));
        };
        if self.views.len() == 1 {
            return invalid("a project keeps at least one view");
        }
        self.views.remove(i);
        if self.view == id
            && let Some(v) = self.views.get(i.min(self.views.len() - 1))
        {
            self.observer = v.observer;
            self.view = v.id.clone();
        }
        Ok(())
    }

    /// Makes what follows from a change follow it: a framed view stays framed, and one moved by hand
    /// is left as it was put.
    pub(crate) fn settle(&mut self, before: &Self) {
        let (old, o) = (before.observer, self.observer);
        if o.framed && self.view == before.view && old.framed {
            let moved = (
                o.x,
                o.y,
                o.floor,
                o.heading,
                o.pitch,
                o.shift_x,
                o.shift_y,
                o.cut,
                o.open_room,
            ) != (
                old.x,
                old.y,
                old.floor,
                old.heading,
                old.pitch,
                old.shift_x,
                old.shift_y,
                old.cut,
                old.open_room,
            );
            let lens =
                (o.eye_height, o.field_of_view, o.aspect) != (old.eye_height, old.field_of_view, old.aspect);
            if moved {
                // Composing again moves the observer too, but to where it says it is.
                let mut again = self.clone();
                again.frame_again();
                let a = again.observer;
                let near = |u: f64, v: f64| (u - v).abs() < 1e-6;
                self.observer.framed = near(a.x, o.x)
                    && near(a.y, o.y)
                    && near(a.heading, o.heading)
                    && near(a.pitch, o.pitch)
                    && near(a.shift_x, o.shift_x)
                    && near(a.shift_y, o.shift_y);
            } else if lens || self.model != before.model {
                self.frame_again();
            }
        }
        let o = &mut self.observer;
        let turned = (o.x, o.y, o.heading) != (old.x, old.y, old.heading);
        if !o.framed && turned && o.target == old.target && self.view == before.view {
            // Moved or turned by hand: the target stays ahead, unless the eye went round it.
            let target = o.target();
            if (o.ahead((target - o.eye()).length()) - target).length() > 1e-6 {
                let reach = (old.target() - old.eye()).length();
                o.target = Some(o.ahead(reach.clamp(0.5, 50.0)).to_array());
            }
        }
        self.keep_view();
    }

    /// `target` brought square or at 45° to the walls seen from `eye`, when it nearly is.
    pub fn aligned(&self, eye: Point2, target: Point2) -> Point2 {
        const NEAR: f64 = 4.0;
        let d = target - eye;
        let yaw = self.yaw().to_degrees();
        let heading = trig::atan2(d.y, d.x).to_degrees() - yaw;
        let straight = (heading / 45.0).round() * 45.0;
        if (heading - straight).abs() > NEAR {
            return target;
        }
        let (s, c) = trig::sin_cos((straight + yaw).to_radians());
        eye + Point2::new(c, s) * d.length()
    }

    /// Frames the room around `at`, facing one of its longest walls. Whether there is a room there.
    pub fn frame_room(&mut self, at: Point2, floor: f64) -> bool {
        let world = self.world();
        let size = match &self.maquette {
            None => world.interior.then_some(world.volume.size),
            Some(m) => world
                .room_around(at.extend(0.0), floor, m.survey().yaw)
                .map(|r| r.volume.size),
        };
        let Some(size) = size else { return false };
        let o = &mut self.observer;
        (o.floor, o.target, o.open_room) = (floor, Some(at.to_array()), true);
        self.compose(ViewRequest::new(View::OnePoint, u8::from(size.x >= size.y)));
        true
    }

    /// Stands at `eye` on the storey whose floor is at `floor`, and looks towards `target`: the two
    /// clicks that place a camera on a plan. The sight is level. From outside a building, the room
    /// aimed at is opened; from a room, one sees what one would see there.
    pub fn place_camera(&mut self, eye: Point2, target: Point2, floor: f64) {
        let world = self.world();
        let within = match &self.maquette {
            None => world.volume.contains_in_plan(eye.extend(0.0)),
            Some(m) => world
                .room_around(eye.extend(0.0), floor, m.survey().yaw)
                .is_some_and(|r| r.covered),
        };
        let o = &mut self.observer;
        o.aim(eye, target);
        (o.floor, o.open_room) = (floor, !within);
    }

    /// Frames the view again, for the eye height and the lens it has now.
    pub fn frame_again(&mut self) {
        self.compose(self.view_request(ViewRequest::new(View::OnePoint, 1)));
    }

    /// Turns the observer where they stand to face a wall, as `request` says. Three points take an
    /// inclined eye: one already inclined stays so.
    pub fn turn(&mut self, request: ViewRequest) {
        const PITCH: f64 = -15.0;
        let angle = if request.view == View::OnePoint {
            0.0
        } else {
            request.angle
        };
        let heading = self.yaw().to_degrees() + f64::from(request.wall % 4) * 90.0 + angle;
        let o = &mut self.observer;
        o.heading = heading;
        o.pitch = match request.view {
            View::ThreePoint if o.pitch != 0.0 => o.pitch,
            View::ThreePoint => PITCH,
            _ => 0.0,
        };
    }

    /// Turns the observer where they stand, to the nearest direction square or at 45° to the walls.
    /// A view framed automatically is framed again that way instead.
    pub fn orient(&mut self, to: Orientation) {
        if self.observer.framed {
            let r = self.view_request(ViewRequest::new(View::OnePoint, 1));
            let view = match to {
                Orientation::Frontal => View::OnePoint,
                Orientation::Diagonal => View::TwoPoint,
            };
            return self.compose(ViewRequest {
                view,
                angle: half_right_angle(),
                ..r
            });
        }
        let from = self.yaw().to_degrees()
            + match to {
                Orientation::Frontal => 0.0,
                Orientation::Diagonal => 45.0,
            };
        let o = &mut self.observer;
        o.heading = from + ((o.heading - from) / 90.0).round() * 90.0;
        o.pitch = 0.0;
    }

    /// The room or volume made here, to change it. An imported model is changed where it was made.
    pub fn own_model(&mut self) -> Result<&mut Model, ProjectError> {
        if self.maquette.is_some() {
            return invalid(
                "the model was imported: change it in the program it comes from, then import it again",
            );
        }
        Ok(&mut self.model)
    }

    /// Direction of the walls, radians from world X.
    pub fn yaw(&self) -> f64 {
        self.maquette.as_ref().map_or(0.0, |m| m.survey().yaw)
    }

    pub fn check(&self) -> Result<(), ProjectError> {
        self.model.check()?;
        if self.imported != self.maquette.is_some() {
            return invalid("the imported model is not in this file: open the project's .perspectiva file");
        }
        if self.views.len() > MAX_VIEWS {
            return invalid(format!("a project holds at most {MAX_VIEWS} views"));
        }
        for (i, v) in self.views.iter().enumerate() {
            if v.id.is_empty() || self.views[..i].iter().any(|w| w.id == v.id) {
                return invalid(format!("the view identifier `{}` is empty or used twice", v.id));
            }
            Self::check_observer(&v.observer)?;
        }
        Self::check_observer(&self.observer)?;
        within("the grid spacing", self.grid, 0.01, 100.0)?;
        for s in self.styles.0.values() {
            within("a line width", f64::from(s.width), 0.0, 10.0)?;
            for v in s.dash.into_iter().flatten() {
                within("a dash", f64::from(v), 0.05, 100.0)?;
            }
        }
        Ok(())
    }

    fn check_observer(o: &Observer) -> Result<(), ProjectError> {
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
        for (name, v, most) in [
            ("x", o.x, 60_000.0),
            ("y", o.y, 60_000.0),
            ("floor", o.floor, 60_000.0),
            ("shift_x", o.shift_x, 1000.0),
            ("shift_y", o.shift_y, 1000.0),
        ] {
            within(&format!("the observer's {name}"), v, -most, most)?;
        }
        for v in o.target.into_iter().flatten() {
            within("the target", v, -60_000.0, 60_000.0)?;
        }
        within("the heading", o.heading, -3600.0, 3600.0)
    }

    /// Places the observer for a view of the room, or of the whole volume from outside.
    pub fn compose(&mut self, request: ViewRequest) {
        let world = self.world();
        if self.observer.target.is_none() {
            self.observer.target = Some(world.volume.center().truncate().to_array());
        }
        let (volume, room) = self.subject(&world);
        if let (Some(m), Some(r)) = (&self.maquette, &room) {
            // The middle of the room says better which it is than the place touched, unless the room
            // is not a rectangle and its middle is elsewhere.
            let middle = volume.center();
            let there = world.room_around(middle, self.observer.floor, m.survey().yaw);
            if there.is_some_and(|t| (t.volume.center() - r.volume.center()).length() < 0.01) {
                self.observer.target = Some(middle.truncate().to_array());
            }
        }
        let quarter = request.wall % 4;
        let angle = request.angle.to_radians();
        let o = self.observer;
        let lens = Lens::with_field_of_view(o.field_of_view, o.aspect);
        let side = if room.is_some() {
            Side::Interior
        } else {
            Side::Exterior
        };
        let placement = if request.inside {
            Placement::Inside
        } else {
            Placement::Cutaway
        };
        let preset = match request.view {
            View::OnePoint => ViewPreset::Frontal { quarter, placement },
            View::TwoPoint => ViewPreset::Oblique { quarter, angle },
            View::ThreePoint => ViewPreset::Inclined { quarter, angle },
        };
        // Three points take an eye that looks down or up: in the room from standing height, over its
        // walls from higher.
        let whole = match request.view {
            View::OnePoint => false,
            View::TwoPoint => !request.inside,
            View::ThreePoint => o.eye_height > volume.size.z,
        };
        // An imported building stands on ground of its own, at another height than the box around it.
        let floor = if room.is_some() || self.maquette.is_none() {
            volume.floor_z()
        } else {
            o.floor
        };
        let eye_height = o.eye_height + floor - volume.floor_z();
        let c = if (room.is_some() && whole) || (room.is_none() && self.maquette.is_some()) {
            let angle = if request.view == View::OnePoint {
                0.0
            } else {
                angle
            };
            let heading = volume.yaw + (f64::from(quarter) * 90.0).to_radians() + angle;
            let level = frame(&volume, heading, 0.0, eye_height, lens);
            if request.view == View::ThreePoint {
                let d = volume.center() - level.eye;
                let pitch = trig::atan2(d.z, d.truncate().length());
                frame(&volume, heading, pitch, eye_height, lens)
            } else {
                level
            }
        } else {
            let mut c = compose(&volume, side, preset, eye_height, lens);
            if room.is_some() && self.maquette.is_some() && volume.contains_in_plan(c.eye) {
                c.eye = world.clear_place(c.eye, volume.center());
            }
            c
        };
        self.observer = Observer {
            x: c.eye.x,
            y: c.eye.y,
            floor,
            heading: c.heading.to_degrees(),
            pitch: c.pitch.to_degrees(),
            shift_x: c.lens.shift.x,
            shift_y: c.lens.shift.y,
            // The planes that open the room do the cutting.
            cut: 0.05,
            open_room: room.is_some(),
            framed: true,
            ..o
        };
    }

    /// The request the observer stands for, whoever placed it. `last` is kept as long as it still
    /// describes the view: a direction alone does not say from which wall its angle was counted.
    pub fn view_request(&self, last: ViewRequest) -> ViewRequest {
        let o = &self.observer;
        let heading = o.heading - self.yaw().to_degrees();
        let turn = |a: f64, b: f64| (a - b + 180.0).rem_euclid(360.0) - 180.0;
        let nearest = (heading / 90.0).round();
        let square = turn(heading, nearest * 90.0).abs() < 1e-6;
        let view = match (o.pitch == 0.0, square) {
            (true, true) => View::OnePoint,
            (true, false) | (false, true) => View::TwoPoint,
            (false, false) => View::ThreePoint,
        };
        let inside = self
            .subject(&self.world())
            .1
            .is_some_and(|r| r.volume.contains_in_plan(self.camera().eye) && o.eye_height <= r.volume.size.z);
        let angle = if view == View::OnePoint { 0.0 } else { last.angle };
        if last.view == view && turn(heading, f64::from(last.wall % 4) * 90.0 + angle).abs() < 1e-6 {
            return ViewRequest { inside, ..last };
        }
        let quarter = if square { nearest } else { (heading / 90.0).floor() };
        let angle = if view == View::OnePoint {
            last.angle
        } else {
            (heading - quarter * 90.0).clamp(1.0, 89.0)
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
            eye: Point3::new(o.x, o.y, o.floor + o.eye_height),
            heading: o.heading.to_radians(),
            pitch: o.pitch.to_radians(),
            lens,
            near: o.cut,
        }
    }

    /// Everything there is, whole, whatever the observer looks at.
    pub fn world(&self) -> Scene {
        let Some(m) = &self.maquette else {
            return self.model.scene(|id| self.hidden.contains(id));
        };
        let mut scene = Scene::empty(self.model.volume_box());
        scene.objects = m.objects().to_vec();
        for o in &mut scene.objects {
            o.visible = !self.hidden.contains(&o.id);
        }
        if let Some(b) = scene.box_around(m.survey().yaw) {
            scene.volume = b;
        }
        scene
    }

    /// What the observer draws of `world`: the room looked at, or the whole seen from outside.
    pub fn subject(&self, world: &Scene) -> (UprightBox, Option<Room>) {
        let Some(m) = &self.maquette else {
            let room = Room {
                volume: world.volume,
                walls: [0.25; 4],
                covered: true,
                flat: true,
                open: 1.0,
                floored: 1.0,
            };
            return (world.volume, world.interior.then_some(room));
        };
        let o = &self.observer;
        let around = |p: Point2| world.room_around(p.extend(0.0), o.floor, m.survey().yaw);
        let own = |r: &Room| r.volume.contains_in_plan(Point3::new(o.x, o.y, 0.0));
        let eye = || around(Point2::new(o.x, o.y));
        let room = if o.open_room {
            around(o.target()).or_else(eye)
        } else {
            eye().filter(own)
        };
        (room.map_or(world.volume, |r| r.volume), room)
    }

    /// The scene as the observer draws it: around the room looked at, opened if they are out of it.
    pub fn scene(&self) -> Scene {
        self.scene_of(self.world())
    }

    /// [`Document::scene`], from what [`Document::world`] gave.
    pub fn scene_of(&self, world: Scene) -> Scene {
        let (volume, room) = self.subject(&world);
        let planes = match &room {
            Some(r) if self.observer.open_room => r.opened_to(self.camera().eye),
            _ => Vec::new(),
        };
        let opened = !planes.is_empty();
        let mut scene = if opened { world.cut(&planes) } else { world };
        if room.is_some() && opened {
            // The ground outside would run through a room below it.
            for o in scene.objects.iter_mut().filter(|o| o.category == Category::Site) {
                o.visible = false;
            }
        }
        scene.volume = volume;
        scene.interior = room.is_some();
        scene
    }

    pub fn drawing(&self) -> Result<Drawing, ProjectError> {
        self.drawing_of(&self.scene())
    }

    /// [`Document::drawing`], from what [`Document::scene`] gave.
    pub fn drawing_of(&self, scene: &Scene) -> Result<Drawing, ProjectError> {
        Ok(build(
            scene,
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

    /// The project as a `.perspectiva` archive, its model included.
    pub fn to_bytes(&self) -> Result<Vec<u8>, ProjectError> {
        pack(&self.to_json()?, self.maquette.as_ref())
    }

    /// Reads a project, in an archive or as plain JSON.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ProjectError> {
        if !bytes.starts_with(b"PK") {
            let text = std::str::from_utf8(bytes)
                .map_err(|_| ProjectError::Invalid("this is not a PERSPECTIVA project".into()))?;
            return Self::from_json(text);
        }
        let (json, maquette) = unpack(bytes)?;
        Self::read(&json, maquette)
    }

    pub fn to_json(&self) -> Result<String, ProjectError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Reads and checks a project.
    /// Reads a project written by [`Document::to_json`], around the model it was made with.
    pub fn from_json_with(text: &str, maquette: Option<Maquette>) -> Result<Self, ProjectError> {
        Self::read(text, maquette)
    }

    pub fn from_json(text: &str) -> Result<Self, ProjectError> {
        Self::read(text, None)
    }

    fn read(text: &str, maquette: Option<Maquette>) -> Result<Self, ProjectError> {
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
        let mut d: Self = serde_json::from_str(text)?;
        // Format 1 had a single view, kept in `observer` alone.
        d.schema = SCHEMA;
        d.maquette = maquette;
        d.keep_view();
        d.check()?;
        Ok(d)
    }
}
