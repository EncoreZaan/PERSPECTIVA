use crate::params::*;
use base64::Engine;
use perspectiva_construction::Layer;
use perspectiva_export::Format;
use perspectiva_geometry::Vector3;
use perspectiva_project::{
    Document, Item, Opening, ProjectError, SCHEMA, Session, SharedSession, Template, View, ViewRequest, lock,
};
use perspectiva_projection::{Projector, VanishingPoint};
use rmcp::handler::server::router::{prompt::PromptRouter, tool::ToolRouter};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, Implementation, ListResourcesResult, PaginatedRequestParams, PromptMessage,
    ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult, Resource, ResourceContents, Role,
    ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{
    ErrorData, RoleServer, ServerHandler, prompt, prompt_handler, prompt_router, tool, tool_handler,
    tool_router,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};

const PROJECT_EXTENSION: &str = ".perspectiva.json";
/// Largest project file read, bytes.
const MAX_PROJECT: u64 = 32 * 1024 * 1024;

const INSTRUCTIONS: &str = "PERSPECTIVA turns a 3D interior or volume into exact one-, two- and three-point \
perspective drawings with their construction (horizon LH, vanishing points PF1 PF2 PF3, ground line LT, grids). \
All geometry is computed; never estimate positions in the picture yourself, ask project_points, \
vanishing_point or drawing_report. \
Units: metres and degrees; x east, y north, z up, origin at the volume's south-west floor corner. Walls: 0 east, \
1 north, 2 west, 3 south. An observer's eye is 1.60 m above the floor unless told otherwise (1.00 to 1.90). \
The 45° of a two-point view is its heading, not its field of view. \
Typical use: new_project, set_volume, add_openings, add_objects, compose_view, render_drawing to look at the \
result, set_construction, export_drawing. Every change can be undone. When the window of the application is \
connected, the person sees each change live.";

/// A connection of one client. All of them share the session.
#[derive(Clone)]
pub struct Server {
    session: SharedSession,
    tool_router: ToolRouter<Self>,
    prompt_router: PromptRouter<Self>,
}

type Outcome = Result<CallToolResult, ErrorData>;

/// What went wrong, for the model to read and correct.
struct Failure(String);

impl<E: std::error::Error> From<E> for Failure {
    fn from(e: E) -> Self {
        Self(e.to_string())
    }
}

fn answer(result: Result<Value, Failure>) -> Outcome {
    Ok(match result {
        Ok(v) => CallToolResult::structured(v),
        Err(Failure(message)) => CallToolResult::error(vec![ContentBlock::text(message)]),
    })
}

fn fail<T>(message: impl Into<String>) -> Result<T, Failure> {
    Err(Failure(message.into()))
}

/// Accepts only absolute paths with the extension expected, so that a tool never writes elsewhere
/// or over another kind of file.
fn checked_path(path: &str, ending: &str) -> Result<PathBuf, Failure> {
    let p = PathBuf::from(path);
    if !p.is_absolute() {
        return fail(format!("the path must be absolute: {path}"));
    }
    if !path.to_lowercase().ends_with(ending) {
        return fail(format!("the path must end in {ending}: {path}"));
    }
    Ok(p)
}

fn write_file(path: &Path, bytes: &[u8], overwrite: bool) -> Result<(), Failure> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true);
    if overwrite {
        options.create(true).truncate(true)
    } else {
        options.create_new(true)
    };
    let mut file = options.open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => Failure(format!(
            "{} exists already; pass overwrite to replace it",
            path.display()
        )),
        _ => Failure(format!("{} could not be written: {e}", path.display())),
    })?;
    file.write_all(bytes)?;
    Ok(())
}

fn find<'a>(d: &'a mut Document, id: &str) -> Result<&'a mut Item, ProjectError> {
    let item = d.model.items.iter_mut().find(|i| i.id == id);
    item.ok_or_else(|| ProjectError::UnknownObject(id.into()))
}

/// `wanted` if it is free, or the first of `wanted-2`, `wanted-3`… that is.
fn free_id(d: &Document, wanted: &str) -> String {
    let taken = |id: &str| d.model.items.iter().any(|i| i.id == id);
    let numbered = (2..).map(|n| format!("{wanted}-{n}"));
    std::iter::once(wanted.to_owned())
        .chain(numbered)
        .find(|id| !taken(id))
        .unwrap_or_default()
}

/// Identifiers of the objects added last.
fn last_ids(d: &Document, count: usize) -> Vec<&str> {
    let from = d.model.items.len().saturating_sub(count);
    d.model.items.iter().skip(from).map(|i| i.id.as_str()).collect()
}

fn set<T>(target: &mut T, value: Option<T>) {
    if let Some(v) = value {
        *target = v;
    }
}

fn picture(d: &Document, dpi: f64) -> Result<ContentBlock, Failure> {
    let png = d.export(Format::Png, dpi)?;
    Ok(ContentBlock::image(
        base64::prelude::BASE64_STANDARD.encode(png),
        Format::Png.mime(),
    ))
}

impl Server {
    pub fn new(session: SharedSession) -> Self {
        Self {
            session,
            tool_router: Self::tool_router(),
            prompt_router: Self::prompt_router(),
        }
    }

    fn document(&self) -> Document {
        lock(&self.session).document().clone()
    }

    /// One undoable change, answered by `reply` on the document it gives.
    fn change(
        &self,
        change: impl FnOnce(&mut Document) -> Result<(), ProjectError>,
        reply: impl FnOnce(&Document) -> Result<Value, Failure>,
    ) -> Outcome {
        let changed = {
            let mut session = lock(&self.session);
            session.edit(change).map(|()| session.document().clone())
        };
        answer(changed.map_err(Failure::from).and_then(|d| reply(&d)))
    }

    fn step(&self, go: fn(&mut Session) -> bool, nothing: &str) -> Outcome {
        let mut session = lock(&self.session);
        if !go(&mut session) {
            return answer(fail(nothing));
        }
        answer(Ok(summary(session.document())))
    }
}

fn summary(d: &Document) -> Value {
    json!({
        "name": d.name,
        "volume": d.model.volume,
        "size": d.model.size,
        "openings": d.model.openings.len(),
        "objects": d.model.items.iter().map(|i| &i.id).collect::<Vec<_>>(),
        "observer": d.observer,
    })
}

fn view(d: &Document) -> Result<Value, Failure> {
    let r = d.report()?;
    Ok(json!({
        "observer": d.observer,
        "finite_vanishing_points": r.finite_vanishing_points,
        "vanishing_points": r.vanishing_points,
    }))
}

fn construction(d: &Document) -> Value {
    let layers: serde_json::Map<String, Value> = Layer::ALL
        .into_iter()
        .map(|l| {
            (
                l.key().into(),
                json!({ "shown": d.shows(l), "style": d.styles.of(l) }),
            )
        })
        .collect();
    json!({ "level": d.level, "grid": d.grid, "layers": layers })
}

#[tool_router]
impl Server {
    // ---- Project

    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    /// The whole project as JSON: model, observer, construction settings and sheet.
    async fn get_project(&self) -> Outcome {
        answer(serde_json::to_value(self.document()).map_err(Failure::from))
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Start from a template: `cube`, `simple_room` (5 × 4 × 2.50 m, a door and a window) or
    /// `furnished_room`. Replaces the current project; undo brings it back.
    async fn new_project(&self, Parameters(p): Parameters<NewProject>) -> Outcome {
        self.change(
            |d| {
                *d = Document::new(p.template);
                set(&mut d.name, p.name);
                Ok(())
            },
            |d| Ok(summary(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Replace the project by one given as JSON text, in the form get_project returns.
    async fn load_project(&self, Parameters(p): Parameters<LoadProject>) -> Outcome {
        self.change(
            |d| {
                *d = Document::from_json(&p.json)?;
                Ok(())
            },
            |d| Ok(summary(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Open a `.perspectiva.json` file of this computer.
    async fn open_project(&self, Parameters(p): Parameters<FilePath>) -> Outcome {
        let read = || {
            let path = checked_path(&p.path, PROJECT_EXTENSION)?;
            if std::fs::metadata(&path)?.len() > MAX_PROJECT {
                return fail("this file is too large to be a project");
            }
            Ok(Document::from_json(&std::fs::read_to_string(path)?)?)
        };
        match read() {
            Err(e) => answer(Err(e)),
            Ok(next) => self.change(
                |d| {
                    *d = next;
                    Ok(())
                },
                |d| Ok(summary(d)),
            ),
        }
    }

    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    /// Save the project to a `.perspectiva.json` file of this computer.
    async fn save_project(&self, Parameters(p): Parameters<SaveProject>) -> Outcome {
        let save = || {
            let path = checked_path(&p.path, PROJECT_EXTENSION)?;
            write_file(&path, self.document().to_json()?.as_bytes(), p.overwrite)?;
            Ok(json!({ "saved": path }))
        };
        answer(save())
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Undo the last change, whoever made it.
    async fn undo(&self) -> Outcome {
        self.step(Session::undo, "there is nothing to undo")
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Redo the change undone last.
    async fn redo(&self) -> Outcome {
        self.step(Session::redo, "there is nothing to redo")
    }

    // ---- Model

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Set the size of the room or volume, or switch between a room seen from within and a solid
    /// seen from outside. The observer stays where it is: call compose_view after it.
    async fn set_volume(&self, Parameters(p): Parameters<SetVolume>) -> Outcome {
        self.change(
            |d| {
                set(&mut d.model.volume, p.volume);
                for (side, v) in d.model.size.iter_mut().zip([p.width, p.depth, p.height]) {
                    set(side, v);
                }
                Ok(())
            },
            |d| Ok(summary(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Add doors and windows to walls of the room.
    async fn add_openings(&self, Parameters(p): Parameters<AddOpenings>) -> Outcome {
        self.change(
            |d| {
                d.model.openings.extend(p.openings);
                Ok(())
            },
            |d| Ok(json!({ "openings": d.model.openings })),
        )
    }

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Move, resize or change a door or window. Only the fields given change.
    async fn update_opening(&self, Parameters(p): Parameters<UpdateOpening>) -> Outcome {
        self.change(
            |d| {
                let Some(o) = d.model.openings.get_mut(p.index) else {
                    return Err(ProjectError::Invalid(format!("there is no opening {}", p.index)));
                };
                let Opening {
                    kind,
                    wall,
                    offset,
                    width,
                    height,
                    sill,
                } = o;
                set(kind, p.kind);
                set(wall, p.wall);
                for (target, value) in [
                    (offset, p.offset),
                    (width, p.width),
                    (height, p.height),
                    (sill, p.sill),
                ] {
                    set(target, value);
                }
                Ok(())
            },
            |d| Ok(json!({ "openings": d.model.openings })),
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Remove a door or window. The ones after it move up by one.
    async fn remove_opening(&self, Parameters(p): Parameters<Index>) -> Outcome {
        self.change(
            |d| {
                if p.index >= d.model.openings.len() {
                    return Err(ProjectError::Invalid(format!("there is no opening {}", p.index)));
                }
                d.model.openings.remove(p.index);
                Ok(())
            },
            |d| Ok(json!({ "openings": d.model.openings })),
        )
    }

    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    /// Everything in the scene, building parts included: identifier, category, bounds in metres and
    /// whether it is shown.
    async fn list_objects(&self) -> Outcome {
        let scene = self.document().scene();
        let list: Vec<Value> = scene
            .objects
            .iter()
            .map(|o| {
                let mut points = o.mesh.positions.iter().copied();
                let bounds = points
                    .next()
                    .map(|p| points.fold([p; 2], |[a, b], q| [a.min(q), b.max(q)]));
                json!({
                    "id": o.id,
                    "name": o.name,
                    "category": format!("{:?}", o.category).to_lowercase(),
                    "shown": o.visible,
                    "bounds": bounds.map(|b| b.map(|p| p.to_array())),
                })
            })
            .collect();
        answer(Ok(json!({ "objects": list })))
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Add furniture or plain bodies. Shapes: block, cylinder, table, chair, sofa, bed, shelf; each
    /// fills the size given.
    async fn add_objects(&self, Parameters(p): Parameters<AddObjects>) -> Outcome {
        let count = p.objects.len();
        self.change(
            |d| {
                for o in p.objects {
                    let id = match o.id {
                        // An identifier the caller chose is kept: if it is taken, the check says so.
                        Some(id) => id,
                        None => free_id(d, &format!("{:?}", o.shape).to_lowercase()),
                    };
                    d.model.items.push(Item {
                        name: o.name.unwrap_or_else(|| id.clone()),
                        id,
                        shape: o.shape,
                        position: o.position,
                        size: o.size,
                        rotation: o.rotation,
                    });
                }
                Ok(())
            },
            |d| Ok(json!({ "added": last_ids(d, count) })),
        )
    }

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Move, resize, turn, rename or reshape an object. Only the fields given change.
    async fn update_object(&self, Parameters(p): Parameters<UpdateObject>) -> Outcome {
        let id = p.id.clone();
        self.change(
            |d| {
                let i = find(d, &p.id)?;
                set(&mut i.name, p.name);
                set(&mut i.shape, p.shape);
                set(&mut i.position, p.position);
                set(&mut i.size, p.size);
                set(&mut i.rotation, p.rotation);
                Ok(())
            },
            |d| Ok(json!({ "object": d.model.items.iter().find(|i| i.id == id) })),
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Copy an object one or more times, each copy displaced from the one before: a row of chairs,
    /// for instance.
    async fn duplicate_object(&self, Parameters(p): Parameters<Duplicate>) -> Outcome {
        let count = p.count.unwrap_or(1).min(perspectiva_project::MAX_ITEMS + 1);
        self.change(
            |d| {
                let mut copy = find(d, &p.id)?.clone();
                for _ in 0..count {
                    copy.id = free_id(d, &p.id);
                    for (x, by) in copy.position.iter_mut().zip(p.offset) {
                        *x += by;
                    }
                    d.model.items.push(copy.clone());
                }
                Ok(())
            },
            |d| Ok(json!({ "added": last_ids(d, count) })),
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Remove objects from the project. To leave something out of the drawing, hide it instead.
    async fn remove_objects(&self, Parameters(p): Parameters<Ids>) -> Outcome {
        self.change(
            |d| {
                for id in &p.ids {
                    find(d, id)?;
                    d.model.items.retain(|i| i.id != *id);
                    d.hidden.remove(id);
                }
                Ok(())
            },
            |d| Ok(summary(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Show or hide objects, building parts included: hiding a wall or the ceiling uncovers what is
    /// behind it.
    async fn set_visibility(&self, Parameters(p): Parameters<SetVisibility>) -> Outcome {
        self.change(
            |d| {
                let known: Vec<String> = d.scene().objects.into_iter().map(|o| o.id).collect();
                for id in p.ids {
                    if !known.contains(&id) {
                        return Err(ProjectError::UnknownObject(id));
                    }
                    if p.visible {
                        d.hidden.remove(&id);
                    } else {
                        d.hidden.insert(id);
                    }
                }
                Ok(())
            },
            |d| Ok(json!({ "hidden": d.hidden })),
        )
    }

    // ---- Observer

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Place the observer for a one-, two- or three-point view facing a wall. Keeps the eye height and
    /// the field of view. This is the usual way to get a view; set_observer then adjusts it.
    async fn compose_view(&self, Parameters(p): Parameters<ViewRequest>) -> Outcome {
        self.change(
            |d| {
                if p.wall > 3 || !p.angle.is_finite() {
                    return Err(ProjectError::Invalid(
                        "walls are 0 east, 1 north, 2 west, 3 south".into(),
                    ));
                }
                d.compose(p);
                Ok(())
            },
            view,
        )
    }

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Set the observer's position, eye height, direction, inclination, field of view, framing or
    /// cutting plane. Only the fields given change.
    async fn set_observer(&self, Parameters(p): Parameters<SetObserver>) -> Outcome {
        self.change(
            |d| {
                let o = &mut d.observer;
                for (target, value) in [
                    (&mut o.x, p.x),
                    (&mut o.y, p.y),
                    (&mut o.eye_height, p.eye_height),
                    (&mut o.heading, p.heading),
                    (&mut o.pitch, p.pitch),
                    (&mut o.field_of_view, p.field_of_view),
                    (&mut o.aspect, p.aspect),
                    (&mut o.shift_x, p.shift_x),
                    (&mut o.shift_y, p.shift_y),
                    (&mut o.cut, p.cut),
                ] {
                    set(target, value);
                }
                Ok(())
            },
            view,
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Walk: move the observer forward and to the right from where they stand, and turn them.
    async fn move_observer(&self, Parameters(p): Parameters<Walk>) -> Outcome {
        self.change(
            |d| {
                let (s, c) = perspectiva_geometry::trig::sin_cos(d.observer.heading.to_radians());
                d.observer.x += c * p.forward + s * p.right;
                d.observer.y += s * p.forward - c * p.right;
                d.observer.heading += p.turn;
                Ok(())
            },
            view,
        )
    }

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Turn the observer to look straight at a point. Looking up or down makes a three-point view.
    async fn look_at(&self, Parameters(p): Parameters<Point>) -> Outcome {
        self.change(
            |d| {
                d.look_at(p.point);
                Ok(())
            },
            view,
        )
    }

    // ---- Construction and sheet

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Choose how much construction shows: a level (simplified, intermediate, complete), single
    /// layers on or off, and the grid spacing. Without any field, tells the current settings.
    async fn set_construction(&self, Parameters(p): Parameters<SetConstruction>) -> Outcome {
        self.change(
            |d| {
                set(&mut d.level, p.level);
                if p.reset_layers {
                    d.layers.clear();
                }
                d.layers.extend(p.layers);
                set(&mut d.grid, p.grid);
                Ok(())
            },
            |d| Ok(construction(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Change the colour, width or dashes of a layer's lines. With only the layer, gives it back its
    /// default style.
    async fn set_line_style(&self, Parameters(p): Parameters<SetStyle>) -> Outcome {
        self.change(
            |d| {
                if p.color.is_none() && p.width.is_none() && p.dash.is_none() {
                    d.styles.0.remove(&p.layer);
                    return Ok(());
                }
                let mut style = d.styles.of(p.layer);
                set(&mut style.color, p.color);
                set(&mut style.width, p.width);
                if let Some(dash) = p.dash {
                    style.dash = match dash[..] {
                        [] => None,
                        [on, off] => Some([on, off]),
                        _ => return Err(ProjectError::Invalid("dash takes a dash and a gap length".into())),
                    };
                }
                d.styles.0.insert(p.layer, style);
                Ok(())
            },
            |d| Ok(construction(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Choose the paper (A4 or A3, portrait or landscape, or a custom size), its margin and whether the
    /// drawing is framed on the picture or on the whole construction, vanishing points included.
    async fn set_sheet(&self, Parameters(p): Parameters<SetSheet>) -> Outcome {
        self.change(
            |d| {
                set(&mut d.sheet.paper, p.paper);
                set(&mut d.sheet.margin, p.margin);
                set(&mut d.sheet.fit, p.fit);
                // A sheet without room for a drawing is refused now, not at the next export.
                perspectiva_export::Sheet::lay_out(&d.drawing()?, &d.sheet_options(100.0))?;
                Ok(())
            },
            |d| Ok(json!({ "sheet": d.sheet })),
        )
    }

    // ---- Results

    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    /// See the drawing: returns it as a picture, with the layers and styles set. Use it to check your
    /// work after changes.
    async fn render_drawing(&self, Parameters(p): Parameters<Render>) -> Outcome {
        let dpi = p.dpi.unwrap_or(100.0);
        if !(20.0..=300.0).contains(&dpi) {
            return answer(fail("dpi must be between 20 and 300"));
        }
        Ok(match picture(&self.document(), dpi) {
            Ok(image) => CallToolResult::success(vec![image]),
            Err(Failure(message)) => CallToolResult::error(vec![ContentBlock::text(message)]),
        })
    }

    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    /// The drawing in numbers: how many vanishing points are finite, where they are, the horizon, the
    /// focal length, the scale on the picture plane and the lines on each layer.
    async fn drawing_report(&self) -> Outcome {
        let report = || Ok(serde_json::to_value(self.document().report()?)?);
        answer(report())
    }

    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    /// How to redraw the view by hand, step by step, with the measurements to carry over in
    /// millimetres on the chosen paper. In French, for students.
    async fn hand_drawing_guide(&self) -> Outcome {
        let steps = || Ok(json!({ "steps": self.document().steps()? }));
        answer(steps())
    }

    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    /// Where points of space are drawn, in millimetres from the principal point on a picture 36 mm
    /// wide, y up. Null when a point is behind the eye or cut off.
    async fn project_points(&self, Parameters(p): Parameters<Points>) -> Outcome {
        let project = || {
            let d = self.document();
            let projector = Projector::new(&d.camera())?;
            let window = projector.window();
            let images: Vec<Value> = p
                .points
                .iter()
                .map(|q| {
                    let q = Vector3::from_array(*q);
                    let image = projector.project(q);
                    json!({
                        "image": image.map(|i| i.to_array()),
                        "in_frame": image.is_some_and(|i| window.contains(i)),
                        "distance": projector.depth(q),
                    })
                })
                .collect();
            Ok(json!({ "points": images }))
        };
        answer(project())
    }

    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    /// The vanishing point of any direction, a sloping roof or a turned piece of furniture for
    /// instance, in millimetres from the principal point on a picture 36 mm wide.
    async fn vanishing_point(&self, Parameters(p): Parameters<Direction>) -> Outcome {
        let find = || {
            let projector = Projector::new(&self.document().camera())?;
            match projector.vanishing_point(Vector3::from_array(p.direction)) {
                None => fail("the direction must not be zero"),
                Some(VanishingPoint::Finite(v)) => {
                    Ok(json!({ "position": v.to_array(), "in_frame": projector.window().contains(v) }))
                }
                Some(VanishingPoint::Infinite(d)) => {
                    Ok(json!({ "position": null, "parallel_to": d.to_array() }))
                }
            }
        };
        answer(find())
    }

    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    /// Write the drawing to a file of this computer: svg and dxf keep the layers, pdf is at true size,
    /// png is a picture.
    async fn export_drawing(&self, Parameters(p): Parameters<ExportDrawing>) -> Outcome {
        let write = || {
            let path = checked_path(&p.path, &format!(".{}", p.format.extension()))?;
            let bytes = self.document().export(p.format, p.dpi.unwrap_or(300.0))?;
            write_file(&path, &bytes, p.overwrite)?;
            Ok(json!({ "written": path, "bytes": bytes.len() }))
        };
        answer(write())
    }

    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    /// Write a full set of views to a folder: facing each of the four walls and at 45° to each. The
    /// project's own view does not change.
    async fn export_all_views(&self, Parameters(p): Parameters<ExportViews>) -> Outcome {
        let write = || {
            let folder = checked_path(&p.folder, "")?;
            std::fs::create_dir_all(&folder)?;
            let mut d = self.document();
            let mut files = Vec::new();
            for (view, name) in [(View::OnePoint, "frontal"), (View::TwoPoint, "45deg")] {
                for (wall, side) in (0..).zip(["east", "north", "west", "south"]) {
                    d.compose(ViewRequest::new(view, wall));
                    for f in &p.formats {
                        let path = folder.join(format!("{name}-{side}.{}", f.extension()));
                        write_file(&path, &d.export(*f, 200.0)?, p.overwrite)?;
                        files.push(path);
                    }
                }
            }
            Ok(json!({ "written": files }))
        };
        answer(write())
    }
}

#[derive(Deserialize, JsonSchema)]
struct RoomPrompt {
    /// The room, in plain words: size, openings, furniture.
    description: String,
}

#[prompt_router]
impl Server {
    #[prompt(
        name = "room_from_description",
        description = "Build a room from words and draw it in perspective"
    )]
    async fn room_from_description(&self, Parameters(p): Parameters<RoomPrompt>) -> Vec<PromptMessage> {
        vec![PromptMessage::new_text(
            Role::User,
            format!(
                "Build this room in PERSPECTIVA, then draw it: {}\n\nStart with new_project simple_room, set its \
                 size, replace the openings, add the furniture against the right walls without overlaps, compose \
                 a one-point view and look at it with render_drawing. Correct what is wrong, then show a 45° \
                 view too. Say which dimensions you had to assume.",
                p.description
            ),
        )]
    }

    #[prompt(
        name = "learn_perspective",
        description = "Learn to draw the current view by hand"
    )]
    async fn learn_perspective(&self) -> Vec<PromptMessage> {
        vec![PromptMessage::new_text(
            Role::User,
            "Teach me to draw the current PERSPECTIVA view by hand. Take the measurements from \
             hand_drawing_guide and drawing_report, never from the picture. Go one step at a time: for each, \
             show the matching layers with set_construction and render_drawing, explain why it works, and wait \
             until I am done.",
        )]
    }
}

const PROJECT_URI: &str = "perspectiva://project";
const DRAWING_URI: &str = "perspectiva://drawing.svg";
const TEMPLATES_URI: &str = "perspectiva://templates";

#[tool_handler(router = self.tool_router)]
#[prompt_handler(router = self.prompt_router)]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        let capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_prompts()
            .enable_resources()
            .build();
        ServerConfig::new(capabilities)
            .with_server_info(Implementation::new("perspectiva", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_resources(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let resource = |uri: &str, name: &str, about: &str, mime: &str| {
            Resource::new(uri, name)
                .with_description(about)
                .with_mime_type(mime)
        };
        Ok(ListResourcesResult::with_all_items(vec![
            resource(PROJECT_URI, "project", "The current project", "application/json"),
            resource(
                DRAWING_URI,
                "drawing",
                "The current drawing, one group for each layer",
                Format::Svg.mime(),
            ),
            resource(
                TEMPLATES_URI,
                "templates",
                "The projects to start from",
                "application/json",
            ),
        ]))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let internal = |e: &dyn std::error::Error| ErrorData::internal_error(e.to_string(), None);
        let (text, mime) = match request.uri.as_str() {
            PROJECT_URI => (
                self.document().to_json().map_err(|e| internal(&e))?,
                "application/json",
            ),
            DRAWING_URI => {
                let svg = self
                    .document()
                    .export(Format::Svg, 100.0)
                    .map_err(|e| internal(&e))?;
                (String::from_utf8_lossy(&svg).into_owned(), Format::Svg.mime())
            }
            TEMPLATES_URI => {
                let all: Vec<Document> = Template::ALL.into_iter().map(Document::new).collect();
                (
                    json!({ "schema": SCHEMA, "templates": all }).to_string(),
                    "application/json",
                )
            }
            other => {
                return Err(ErrorData::resource_not_found(
                    format!("there is no resource {other}"),
                    None,
                ));
            }
        };
        Ok(ReadResourceResult::new(vec![
            ResourceContents::text(text, request.uri).with_mime_type(mime),
        ])
        .into())
    }
}
