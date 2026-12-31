use crate::params::*;
use base64::Engine;
use perspectiva_construction::{Layer, LineStyle, Note, Palette, Retouch, RetouchKind, TEXT_HEIGHT};
use perspectiva_export::{Format, export_sheets};
use perspectiva_geometry::{Point2, Point3, Vector3};
use perspectiva_project::{
    Adjustment, Annotation, Document, Folders, Item, Opening, Origin, Program, ProjectError, Reading, SCHEMA,
    Session, SharedSession, Startup, Template, View, ViewRequest, file_name, lock, open_models, read_model,
    read_open, recent_models, remember_link, remembered_link, send_camera, send_sheet,
};
use perspectiva_projection::{Projector, VanishingPoint};
use perspectiva_scene::Object;
use perspectiva_share::Share;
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

const PROJECT_EXTENSIONS: [&str; 2] = [".perspectiva", ".perspectiva.json"];
const MODEL_EXTENSIONS: [&str; 8] = [
    ".bimcraft",
    ".bimc",
    ".skp",
    ".sketchcraft",
    ".obj",
    ".glb",
    ".ifc",
    ".rvt",
];
/// Largest file read, bytes.
const MAX_FILE: u64 = 1 << 30;

const INSTRUCTIONS: &str = "PERSPECTIVA turns a building model, a room or a volume into exact one-, two- and three-point \
perspective drawings with their construction (horizon LH, vanishing points PF1 PF2 PF3, ground line LT, grids). \
All geometry is computed; never estimate positions in the picture yourself, ask project_points, \
vanishing_point or drawing_report. \
Units: metres and degrees; x east, y north, z up. Walls: 0 east, 1 north, 2 west, 3 south, counted from the \
direction of the building's walls. An observer's eye is 1.60 m above the floor unless told otherwise. \
The 45° of a two-point view is its heading, not its field of view. \
With a model made elsewhere (BIMCraft, SketchUp, SketchCraft, OBJ, GLB): recent_models finds it, import_model opens \
it, frames its main room at once and then follows its file: what is saved there changes here; \
open_live opens what is open in BIMCraft or SketchCraft and follows it without saving, its cameras as views; \
send_to_sheet draws views on that model's sheets, send_camera places cameras in it; \
survey_model lists storeys and rooms; frame_room or place_camera (where one stands, then what one looks at, as \
the camera of a building modeller) add views, orient_view turns them square or at 45° to the walls. \
With a room made here: new_project, set_volume, add_openings, add_objects, compose_view, render_drawing to look at the \
result, set_construction, export_drawing. construction_stages and export_construction_boards tell how each object is drawn. \
Every kind of construction line is a layer with its own style: set_construction shows them by level, by group or \
one by one, set_line_style sets colour, width, dashes and opacity. cut_view cuts the building open; set_light draws shadows; add_dimensions, \
add_notes, add_circles, draw_stroke and erase work over the drawing. Every change can be undone. When the window of the application is \
connected, the person sees each change live.";

/// A connection of one client. All of them share the session.
#[derive(Clone)]
pub struct Server {
    session: SharedSession,
    share: Share,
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
fn checked_path(path: &str, endings: &[&str]) -> Result<PathBuf, Failure> {
    let p = PathBuf::from(path);
    if !p.is_absolute() {
        return fail(format!("the path must be absolute: {path}"));
    }
    let lower = path.to_lowercase();
    if !endings.is_empty() && !endings.iter().any(|e| lower.ends_with(e)) {
        return fail(format!("the path must end in {}: {path}", endings.join(" or ")));
    }
    Ok(p)
}

fn read_file(path: &Path) -> Result<Vec<u8>, Failure> {
    if std::fs::metadata(path)?.len() > MAX_FILE {
        return fail("this file is too large");
    }
    Ok(std::fs::read(path)?)
}

fn category_name(o: &Object) -> String {
    format!("{:?}", o.category).to_lowercase()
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
    let item = d.own_model()?.items.iter_mut().find(|i| i.id == id);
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
    Ok(image_of(&png))
}

fn image_of(png: &[u8]) -> ContentBlock {
    ContentBlock::image(base64::prelude::BASE64_STANDARD.encode(png), Format::Png.mime())
}

impl Server {
    pub fn new(session: SharedSession, share: Share) -> Self {
        Self {
            session,
            share,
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

    /// Does something with views in another program, away from the clients' own thread.
    async fn send(
        &self,
        views: Vec<String>,
        each: fn(&SharedSession, &str) -> Result<Value, ProjectError>,
    ) -> Outcome {
        let session = self.session.clone();
        let sent = tokio::task::spawn_blocking(move || {
            let views = if views.is_empty() {
                vec![lock(&session).document().view.clone()]
            } else {
                views
            };
            views
                .iter()
                .map(|v| each(&session, v))
                .collect::<Result<Vec<_>, _>>()
        })
        .await;
        answer(
            sent.map_err(Failure::from)
                .and_then(|r| Ok(json!({ "sent": r? }))),
        )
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
    if let Some(m) = &d.maquette {
        return json!({
            "name": d.name,
            "imported_model": { "objects": m.objects().len(), "triangles": m.triangles() },
            "storeys": m.survey().floors,
            "view": d.view,
            "views": d.views.len(),
            "observer": d.observer,
        });
    }
    json!({
        "name": d.name,
        "volume": d.model.volume,
        "size": d.model.size,
        "openings": d.model.openings.len(),
        "objects": d.model.items.iter().map(|i| &i.id).collect::<Vec<_>>(),
        "observer": d.observer,
    })
}

fn views(d: &Document) -> Value {
    let list: Vec<Value> = d
        .views
        .iter()
        .map(|v| {
            let from = v.camera.as_ref().map(|c| c.program.name());
            json!({ "id": v.id, "name": v.name, "drawn": v.id == d.view, "camera_of": from })
        })
        .collect();
    json!({ "views": list })
}

fn view(d: &Document) -> Result<Value, Failure> {
    let r = d.report()?;
    Ok(json!({
        "view": d.view,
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
                json!({ "group": l.group(), "shown": d.shows(l), "style": d.styles.of(l, d.palette) }),
            )
        })
        .collect();
    json!({
        "level": d.level,
        "plan": d.plan,
        "sketch": d.sketch,
        "side": d.side,
        "everything": d.shows_everything(),
        "palette": d.palette,
        "strength": d.strength,
        "group_strengths": d.strengths,
        "only_objects": d.constructed,
        "grid": d.grid,
        "layers": layers,
    })
}

/// What was added by hand on the view drawn, each with its place in its list.
fn cuts(d: &Document) -> Value {
    let list: Vec<Value> = d
        .cuts()
        .map(|(index, c)| json!({ "index": index, "through": c.through, "kept": c.kept }))
        .collect();
    json!({ "cuts": list })
}

fn annotations(d: &Document) -> Value {
    fn here<T: serde::Serialize>(d: &Document, all: &[T], view: impl Fn(&T) -> &str) -> Vec<Value> {
        all.iter()
            .enumerate()
            .filter(|(_, a)| d.is_on(view(a)))
            .map(|(index, a)| json!({ "index": index, "what": a }))
            .collect()
    }
    // Thousands of points say little: how many, and where they are.
    let retouches: Vec<Value> = d
        .retouches
        .iter()
        .enumerate()
        .filter(|(_, r)| d.is_on(&r.view))
        .map(|(index, r)| {
            json!({
                "index": index,
                "kind": r.kind,
                "points": r.points.len(),
                "from": r.points.first(),
                "to": r.points.last(),
            })
        })
        .collect();
    json!({
        "circles": here(d, &d.circles, |c| &c.view),
        "dimensions": here(d, &d.dimensions, |c| &c.view),
        "notes": here(d, &d.notes, |c| &c.view),
        "retouches": retouches,
    })
}

fn link(session: &Session) -> Value {
    match session.link() {
        None => json!({ "file": null }),
        Some(l) => json!({
            "file": l.origin.path,
            "name": l.name(),
            "followed": l.follow,
            "sheets_kept_up_to_date": l.keep_sheets,
            // Changes show here without being saved there.
            "open_in": l.origin.live.map(Program::name),
            "times_renewed": l.renewed,
            "problem": l.problem.as_ref().map(ToString::to_string),
            "cameras_not_drawable": l.apart,
            "drawn_on_sheets": l.placed,
        }),
    }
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
        .inspect(|_| lock(&self.session).unlink())
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Replace the project by one given as JSON text, in the form get_project returns. An imported
    /// model is not in that text: the one open now is kept.
    async fn load_project(&self, Parameters(p): Parameters<LoadProject>) -> Outcome {
        self.change(
            |d| {
                let model = d.maquette.take();
                *d = Document::from_json_with(&p.json, model)?;
                Ok(())
            },
            |d| Ok(summary(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Open a PERSPECTIVA project of this computer, `.perspectiva` or `.perspectiva.json`. For a
    /// building model, use import_model.
    async fn open_project(&self, Parameters(p): Parameters<FilePath>) -> Outcome {
        let open = || {
            let path = checked_path(&p.path, &PROJECT_EXTENSIONS)?;
            let next = Document::from_bytes(&read_file(&path)?)?;
            let mut session = lock(&self.session);
            session.replace(next, None)?;
            session.unlink();
            if let Some(model) = remembered_link(&path) {
                session.link_to(Origin::unread(model));
            }
            Ok(summary(session.document()))
        };
        answer(open())
    }

    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    /// Save the project to a file of this computer: `.perspectiva` holds the imported model too.
    async fn save_project(&self, Parameters(p): Parameters<SaveProject>) -> Outcome {
        let save = || {
            let path = checked_path(&p.path, &PROJECT_EXTENSIONS)?;
            let d = self.document();
            let bytes = if p.path.to_lowercase().ends_with(".json") {
                if d.maquette.is_some() {
                    return fail("only a .perspectiva file holds an imported model");
                }
                d.to_json()?.into_bytes()
            } else {
                d.to_bytes()?
            };
            write_file(&path, &bytes, p.overwrite)?;
            let model = lock(&self.session).link().and_then(|l| l.origin.path.clone());
            remember_link(&path, model.as_deref())?;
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

    // ---- Imported model

    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    /// The models open now in BIMCraft and SketchCraft on this computer, for open_live, and those opened
    /// lately, the last changed first, with the paths import_model takes.
    async fn recent_models(&self) -> Outcome {
        let open = tokio::task::spawn_blocking(open_models).await.unwrap_or_default();
        let open: Vec<Value> = open
            .into_iter()
            .map(|o| json!({ "program": o.program, "name": o.name, "path": o.path }))
            .collect();
        let list: Vec<Value> = recent_models()
            .into_iter()
            .map(|r| {
                let ago = r.modified.elapsed().map_or(0, |t| t.as_secs() / 60);
                json!({ "program": r.program, "path": r.path, "changed_minutes_ago": ago })
            })
            .collect();
        answer(Ok(json!({ "open_now": open, "models": list })))
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Open a model made elsewhere: a BIMCraft project (.bimcraft, .bimc), SketchUp (.skp), SketchCraft
    /// (.sketchcraft), .obj, .glb, .ifc or .rvt. Units, storeys, walls and rooms are found out, and the
    /// main room is framed at once. The file is then followed: each time it is saved, the drawing is
    /// brought up to date and the views stay. BIMCraft projects, .ifc and .rvt need BIMCraft on this
    /// computer. The file itself is never changed.
    async fn import_model(&self, Parameters(p): Parameters<ImportModel>) -> Outcome {
        let adjustment = if p.keep_views {
            self.document().adjustment
        } else {
            Adjustment::default()
        };
        let given = p.path.clone();
        let read = tokio::task::spawn_blocking(move || {
            let path = checked_path(&given, &MODEL_EXTENSIONS)?;
            let origin = Origin::file(path.clone());
            let model = read_model(&path, adjustment)?;
            Ok::<_, Failure>((path, origin, model))
        })
        .await;
        let put = || {
            let (path, origin, reading) = read??;
            let mut session = lock(&self.session);
            session.edit(|d| {
                if !p.keep_views {
                    let name = path.file_stem().unwrap_or_default().to_string_lossy();
                    *d = Document::from_reading(&name, reading);
                } else if d.maquette.is_some() {
                    d.update_from(reading);
                } else {
                    return Err(ProjectError::Invalid(
                        "there is no imported model to renew: leave keep_views out".into(),
                    ));
                }
                Ok(())
            })?;
            session.link_to(origin);
            session.follow_link(p.follow.unwrap_or(true));
            Ok(summary(session.document()))
        };
        answer(put())
    }

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Where the model comes from: the file, the program that has it open if its changes show without
    /// being saved, whether it is followed, whether the drawings on its sheets are kept up to date, and
    /// to read it again now. Without any field, only tells.
    async fn follow_model(&self, Parameters(p): Parameters<FollowModel>) -> Outcome {
        let (from, adjustment) = {
            let mut session = lock(&self.session);
            if let Some(f) = p.follow {
                session.follow_link(f);
            }
            if let Some(k) = p.keep_sheets {
                if !session.link().is_some_and(|l| l.origin.can_receive()) {
                    return answer(fail("the model comes from no BIMCraft or SketchCraft project"));
                }
                if let Err(e) = session.keep_sheets(k) {
                    return answer(Err(e.into()));
                }
            }
            if !p.refresh {
                return answer(Ok(link(&session)));
            }
            let Some(l) = session.link() else {
                return answer(fail("no file is linked to the model: import_model links one"));
            };
            (l.origin.clone(), session.document().adjustment)
        };
        let asked = from.clone();
        let read = tokio::task::spawn_blocking(move || match (&asked.live, &asked.path) {
            (Some(program), _) => read_open(*program, adjustment).map(|(o, r)| (o, Ok(r))),
            (None, Some(path)) => Ok((Origin::file(path.clone()), read_model(path, adjustment))),
            (None, None) => Err(ProjectError::NotOpen(asked.name.clone())),
        })
        .await;
        let renew = || {
            let (origin, read) = read??;
            // Another project may have been opened there meanwhile.
            if origin.path != from.path {
                return Err(ProjectError::NotOpen(from.name.clone()).into());
            }
            let mut session = lock(&self.session);
            if session.link().is_some_and(|l| l.origin.path == from.path) {
                session.renew(origin, read);
            }
            Ok(link(&session))
        };
        answer(renew())
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Open what is open now in BIMCraft or SketchCraft, saved or not, and follow it live: what is
    /// changed there shows in the drawing by itself. Each camera placed there (BIMCraft's Camera tool,
    /// SketchCraft's scenes) is a view here and stays in step with it. That model is only read.
    async fn open_live(&self, Parameters(p): Parameters<OpenLive>) -> Outcome {
        let read = tokio::task::spawn_blocking(move || read_open(p.program, Adjustment::default())).await;
        let put = || {
            let (origin, reading): (Origin, Reading) = read??;
            let mut session = lock(&self.session);
            session.edit(|d| {
                *d = Document::from_reading(origin.title(), reading);
                Ok(())
            })?;
            session.link_to(origin);
            Ok(summary(session.document()))
        };
        answer(put())
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Draw views on sheets of the BIMCraft or SketchCraft model they come from, which must be open
    /// there: real lines with their pens and texts, one step to undo there. A view drawn there before is
    /// replaced where it stands. The kinds of lines shown here are those drawn.
    async fn send_to_sheet(&self, Parameters(p): Parameters<SendViews>) -> Outcome {
        self.send(p.views, |session, view| {
            let placed = send_sheet(session, view)?;
            Ok(json!({ "view": view, "sheet": placed.sheet, "replaced": placed.renewed }))
        })
        .await
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Place the camera of views in the BIMCraft or SketchCraft model they come from, which must be open
    /// there, or move the camera a view comes from. A picture reframed without tilting (shift) keeps its
    /// eye and sight, not its framing: those programs have no such thing.
    async fn send_camera(&self, Parameters(p): Parameters<SendViews>) -> Outcome {
        self.send(p.views, |session, view| {
            let camera = send_camera(session, view)?;
            Ok(json!({ "view": view, "camera": camera }))
        })
        .await
    }

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// The buttons PERSPECTIVA can add to BIMCraft and SketchCraft of this computer (an extension of
    /// each: cameras at eye height, drawings asked for from there): tells whether they are there, or
    /// installs or removes them. The programs show them at their next start.
    async fn program_buttons(&self, Parameters(p): Parameters<ProgramButtons>) -> Outcome {
        let work = || {
            let mut all = Vec::new();
            let startup = Startup::of_this_computer();
            match (p.open_when_asked, &startup) {
                (Some(true), Some(s)) => s.enable()?,
                (Some(false), Some(s)) => s.disable()?,
                (Some(true), None) => return fail("only PERSPECTIVA installed on Windows can do that"),
                _ => {}
            }
            for e in Folders::of_this_computer().extensions() {
                if p.program.is_some_and(|w| w != e.program) {
                    continue;
                }
                match p.action {
                    ButtonsWanted::Tell => {}
                    ButtonsWanted::Install => e.install()?,
                    ButtonsWanted::Remove => e.remove()?,
                }
                all.push(json!({
                    "program": e.program, "folder": e.folder(), "installed": e.installed(), "up_to_date": e.current(),
                }));
            }
            let opens = startup.is_some_and(|s| s.enabled());
            Ok(json!({ "programs": all, "opens_when_asked": opens }))
        };
        answer(work())
    }

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Show the project on an iPad, a phone or another computer of the same network: `on` true gives an
    /// address to open there, false stops, and nothing tells how it stands. The other device follows
    /// what is done here, live; whoever has the address sees the project and cannot change it. Only
    /// when the person asks for it: their project is then readable on their network.
    async fn show_on_tablet(&self, Parameters(p): Parameters<ShowOnTablet>) -> Outcome {
        match p.on {
            Some(true) => {
                if let Err(e) = self.share.start(&self.session) {
                    return answer(fail(e.to_string()));
                }
            }
            Some(false) => self.share.stop(),
            None => {}
        }
        let i = self.share.invitation();
        answer(Ok(json!({
            "shown": i.is_some(),
            "address": i.as_ref().map(|i| &i.url),
            "other_addresses": i.as_ref().map(|i| &i.others),
            "devices_watching": self.share.watching(),
        })))
    }

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Put right an imported model whose file had the wrong unit or lies on its side. Its views are
    /// then made anew, and what was drawn over them goes. survey_model tells whether the sizes are those
    /// of a building.
    async fn adjust_model(&self, Parameters(p): Parameters<AdjustModel>) -> Outcome {
        let answered = self.change(
            |d| {
                let mut a = d.adjustment;
                set(&mut a.scale, p.scale);
                set(&mut a.quarters, p.quarters);
                d.adjust_maquette(a)
            },
            |d| Ok(summary(d)),
        );
        lock(&self.session).keep_link();
        answered
    }

    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    /// What was found out about the model: the direction of its walls, its storeys, and the rooms of
    /// one of them, the roomiest first, each with a point to give frame_room. A room that is not a
    /// rectangle is given as the box of the walls faced from that point.
    async fn survey_model(&self, Parameters(p): Parameters<Storey>) -> Outcome {
        let d = self.document();
        let world = d.world();
        let floors = d
            .maquette
            .as_ref()
            .map_or(vec![0.0], |m| m.survey().floors.clone());
        let floor = p.floor.unwrap_or(d.observer.floor);
        let rooms: Vec<Value> = match &d.maquette {
            None => vec![json!({
                "point": world.volume.center().truncate().to_array(),
                "size": world.volume.size.to_array(),
            })],
            Some(_) => world
                .rooms(floor, d.yaw())
                .into_iter()
                .map(|(at, r)| {
                    json!({
                        "point": at.truncate().to_array(),
                        "size": r.volume.size.to_array(),
                        "flat_ceiling": r.flat,
                        "seen_from_point": r.open,
                    })
                })
                .collect(),
        };
        answer(Ok(json!({
            "wall_direction_degrees": d.yaw().to_degrees(),
            "storeys": floors,
            "floor": floor,
            "rooms": rooms,
        })))
    }

    // ---- Views

    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    /// The views kept in the project, and which one is drawn. Each has its own camera.
    async fn list_views(&self) -> Outcome {
        answer(Ok(views(&self.document())))
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Place a camera as in a building modeller: where the observer stands, then what they look at,
    /// both on the plan. Adds a view. From outside a building, the walls in front of the room aimed at
    /// are cut away; from within a room, one sees what one would see there.
    async fn place_camera(&self, Parameters(p): Parameters<PlaceCamera>) -> Outcome {
        self.change(
            |d| {
                let point = |p: [f64; 2]| {
                    let p = Point2::from_array(p);
                    if p.is_finite() {
                        Ok(p)
                    } else {
                        Err(ProjectError::Invalid("a point is not a number".into()))
                    }
                };
                let (eye, mut target) = (point(p.eye)?, point(p.target)?);
                if (target - eye).length() < 0.05 {
                    return Err(ProjectError::Invalid(
                        "the target must be away from the eye".into(),
                    ));
                }
                if !p.replace {
                    d.add_view(p.name);
                }
                if p.align.unwrap_or(true) {
                    target = d.aligned(eye, target);
                }
                d.place_camera(eye, target, p.floor.unwrap_or(d.observer.floor));
                set(&mut d.observer.eye_height, p.eye_height);
                set(&mut d.observer.field_of_view, p.field_of_view);
                Ok(())
            },
            view,
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Add a view that shows a whole room, given by any point in it: the observer stands back and the
    /// walls in front are cut away. It stays framed when the eye height or the field of view changes.
    async fn frame_room(&self, Parameters(p): Parameters<FrameRoom>) -> Outcome {
        self.change(
            |d| {
                if !p.replace {
                    d.add_view(p.name);
                }
                set(&mut d.observer.eye_height, p.eye_height);
                let floor = p.floor.unwrap_or(d.observer.floor);
                if !d.frame_room(Point2::from_array(p.point), floor) {
                    return Err(ProjectError::Invalid(
                        "no room closed by walls there: take a point from survey_model".into(),
                    ));
                }
                if let Some(v) = p.view.filter(|v| *v != View::OnePoint) {
                    d.compose(ViewRequest::new(v, 0));
                }
                Ok(())
            },
            view,
        )
    }

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Turn the current view to face a wall squarely (one vanishing point) or at 45° to the walls (two),
    /// whichever wall is nearest. A camera placed by hand turns where it stands; a view framed
    /// automatically is framed again.
    async fn orient_view(&self, Parameters(p): Parameters<Orient>) -> Outcome {
        self.change(
            |d| {
                d.orient(p.to);
                Ok(())
            },
            view,
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Keep a copy of the current view under another name, with what was written and drawn on it, and
    /// draw that one.
    async fn duplicate_view(&self, Parameters(p): Parameters<AddView>) -> Outcome {
        self.change(
            |d| {
                d.duplicate_view(p.name);
                Ok(())
            },
            |d| Ok(views(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Draw another of the project's views. Changes to the camera then go to that one.
    async fn open_view(&self, Parameters(p): Parameters<ViewId>) -> Outcome {
        self.change(|d| d.open_view(&p.id), view)
    }

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Rename a view. Its identifier stays the same.
    async fn rename_view(&self, Parameters(p): Parameters<RenameView>) -> Outcome {
        self.change(
            |d| {
                let Some(v) = d.views.iter_mut().find(|v| v.id == p.id) else {
                    return Err(ProjectError::Invalid(format!("there is no view `{}`", p.id)));
                };
                v.name = p.name;
                Ok(())
            },
            |d| Ok(views(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Remove a view. A project keeps at least one.
    async fn remove_view(&self, Parameters(p): Parameters<ViewId>) -> Outcome {
        self.change(|d| d.remove_view(&p.id), |d| Ok(views(d)))
    }

    // ---- Model made here

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Set the size of the room or volume, or switch between a room seen from within and a solid
    /// seen from outside. The observer stays where it is: call compose_view after it.
    async fn set_volume(&self, Parameters(p): Parameters<SetVolume>) -> Outcome {
        self.change(
            |d| {
                let model = d.own_model()?;
                set(&mut model.volume, p.volume);
                for (side, v) in model.size.iter_mut().zip([p.width, p.depth, p.height]) {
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
                d.own_model()?.openings.extend(p.openings);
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
                let Some(o) = d.own_model()?.openings.get_mut(p.index) else {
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
                let openings = &mut d.own_model()?.openings;
                if p.index >= openings.len() {
                    return Err(ProjectError::Invalid(format!("there is no opening {}", p.index)));
                }
                openings.remove(p.index);
                Ok(())
            },
            |d| Ok(json!({ "openings": d.model.openings })),
        )
    }

    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    /// Everything in the scene, building parts included: identifier, category, bounds in metres and
    /// whether it is shown. A building has thousands of objects: ask for one category, or page.
    async fn list_objects(&self, Parameters(p): Parameters<ListObjects>) -> Outcome {
        let world = self.document().world();
        let mut kinds = std::collections::BTreeMap::<String, usize>::new();
        for o in &world.objects {
            *kinds.entry(category_name(o)).or_default() += 1;
        }
        let wanted: Vec<&Object> = world
            .objects
            .iter()
            .filter(|o| p.category.as_ref().is_none_or(|c| *c == category_name(o)))
            .collect();
        let list: Vec<Value> = wanted
            .iter()
            .skip(p.from)
            .take(p.count.unwrap_or(200))
            .map(|o| {
                json!({
                    "id": o.id,
                    "name": o.name,
                    "category": category_name(o),
                    "shown": o.visible,
                    "bounds": o.bounds.map(|p| p.to_array()),
                })
            })
            .collect();
        answer(Ok(
            json!({ "categories": kinds, "matching": wanted.len(), "objects": list }),
        ))
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Add furniture or plain bodies. Shapes: block, cylinder, table, chair, sofa, bed, shelf; each
    /// fills the size given.
    async fn add_objects(&self, Parameters(p): Parameters<AddObjects>) -> Outcome {
        let count = p.objects.len();
        self.change(
            |d| {
                d.own_model()?;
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
                let objects = d.world().objects;
                let mut ids = p.ids;
                if let Some(id) = ids.iter().find(|id| objects.iter().all(|o| o.id != **id)) {
                    return Err(ProjectError::UnknownObject(id.clone()));
                }
                if let Some(c) = p.category {
                    ids.extend(objects.into_iter().filter(|o| category_name(o) == c).map(|o| o.id));
                }
                for id in ids {
                    if p.visible {
                        d.hidden.remove(&id);
                    } else {
                        d.hidden.insert(id);
                    }
                }
                Ok(())
            },
            |d| Ok(json!({ "hidden_count": d.hidden.len(), "hidden": d.hidden.iter().take(100).collect::<Vec<_>>() })),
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

    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    /// Points of view worth trying: every side and every corner is drawn, and those that show the most
    /// objects the most clearly come first. Give the request of one to compose_view.
    async fn suggest_views(&self) -> Outcome {
        let views = || Ok(json!({ "views": self.document().suggest_views()? }));
        answer(views())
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
                    (&mut o.floor, p.floor),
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
                set(&mut o.open_room, p.open_room);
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
    /// Choose which construction lines show and how strongly: everything at once, or a level (simplified,
    /// intermediate, complete), whether the plan is laid over the drawing and the sketch put in the
    /// corner, whole groups, single layers, one layer alone, the palette, the strength of all construction
    /// together or of each group, the side of the squares and the grid spacing. Without any field, tells
    /// the current settings of every layer.
    async fn set_construction(&self, Parameters(p): Parameters<SetConstruction>) -> Outcome {
        self.change(
            |d| {
                if p.everything {
                    d.show_everything();
                }
                set(&mut d.level, p.level);
                if p.reset_layers {
                    d.layers.clear();
                }
                if let Some(l) = p.only {
                    d.show_only(l);
                }
                if let Some(plan) = p.plan {
                    d.show_plan(plan);
                }
                if let Some(sketch) = p.sketch {
                    d.show_sketch(sketch);
                }
                if let Some(side) = p.side {
                    d.side = (side != 0.0).then_some(side);
                }
                for (g, strength) in p.group_strengths {
                    d.set_strength_of(g, strength);
                }
                for (g, shown) in p.groups {
                    for l in g.layers() {
                        d.show_layer(l, shown);
                    }
                }
                for (l, shown) in p.layers {
                    d.show_layer(l, shown);
                }
                if let Some(ids) = p.objects {
                    let known = d.world().objects;
                    if let Some(id) = ids.iter().find(|id| known.iter().all(|o| o.id != **id)) {
                        return Err(ProjectError::Invalid(format!("there is no object {id}")));
                    }
                    d.construct_only((!ids.is_empty()).then(|| ids.into_iter().collect()));
                }
                set(&mut d.grid, p.grid);
                set(&mut d.palette, p.palette);
                set(&mut d.strength, p.strength);
                Ok(())
            },
            |d| Ok(construction(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Change the colour, width, dashes or opacity of a layer's lines. With only the layer, gives it back
    /// its default style.
    async fn set_line_style(&self, Parameters(p): Parameters<SetStyle>) -> Outcome {
        self.change(
            |d| {
                if p.color.is_none() && p.width.is_none() && p.dash.is_none() && p.opacity.is_none() {
                    d.styles.0.remove(&p.layer);
                    return Ok(());
                }
                let mut style = d.styles.of(p.layer, d.palette);
                set(&mut style.color, p.color);
                set(&mut style.width, p.width);
                set(&mut style.opacity, p.opacity);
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

    // ---- Shadows, and what is added over the drawing

    #[tool(annotations(destructive_hint = false, idempotent_hint = true, open_world_hint = false))]
    /// Draw shadows, for the sun or for a lamp: shaded faces, cast shadows with their exact borders, and
    /// the light rays with their vanishing point as construction. Without any field, lights the scene.
    async fn set_light(&self, Parameters(p): Parameters<SetLight>) -> Outcome {
        self.change(
            |d| {
                if p.on == Some(false) {
                    d.light = None;
                    return Ok(());
                }
                let mut light = d.light.unwrap_or_else(|| d.default_light());
                set(&mut light.source, p.source);
                set(&mut light.hatch, p.hatch);
                set(&mut light.open, p.open);
                d.light = Some(light);
                Ok(())
            },
            |d| Ok(json!({ "light": d.light })),
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Cut the current view open, along a line of the plan or at a height: a perspective section. What
    /// is cut through is outlined heavily. Several cuts add up. Without any field, lists them.
    async fn cut_view(&self, Parameters(p): Parameters<CutView>) -> Outcome {
        if p.along.is_none() && p.height.is_none() {
            return answer(Ok(cuts(&self.document())));
        }
        self.change(
            |d| {
                if let Some([a, b]) = p.along {
                    d.cut_along(Point2::from_array(a), Point2::from_array(b))?;
                }
                if let Some(h) = p.height {
                    d.cut_at_height(h);
                }
                Ok(())
            },
            |d| Ok(cuts(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Move, turn round or take away a cut of the current view.
    async fn update_cut(&self, Parameters(p): Parameters<UpdateCut>) -> Outcome {
        self.change(
            |d| {
                let here = d.cuts().any(|(i, _)| i == p.index);
                let Some(c) = d.sections.get_mut(p.index).filter(|_| here) else {
                    return Err(ProjectError::Invalid(format!(
                        "this view has no cut {}: cut_view lists them",
                        p.index
                    )));
                };
                c.slide(p.slide.unwrap_or(0.0));
                if p.turn {
                    c.turn();
                }
                if p.remove {
                    d.sections.remove(p.index);
                }
                Ok(())
            },
            |d| Ok(cuts(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Put circles on the model, drawn as the exact curves they are in perspective, with the square and
    /// the eight points they are built from.
    async fn add_circles(&self, Parameters(p): Parameters<AddCircles>) -> Outcome {
        self.change(
            |d| {
                d.show_layer(Layer::Circles, true);
                d.circles.extend(p.circles);
                Ok(())
            },
            |d| Ok(annotations(d)),
        )
    }

    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    /// Corners of the model seen in the picture, with their place in space: what a dimension can be
    /// taken from.
    async fn list_corners(&self, Parameters(p): Parameters<Corners>) -> Outcome {
        let list = || {
            let mut corners = self.document().drawing()?.corners;
            if let Some(at) = p.near.map(Point2::from_array) {
                corners.retain(|c| c.0.distance(at) <= 5.0);
                corners.sort_by(|a, b| a.0.distance(at).total_cmp(&b.0.distance(at)));
            }
            let found = corners.len();
            let list: Vec<Value> = corners
                .into_iter()
                .take(p.count.unwrap_or(60))
                .map(|(image, point)| json!({ "image": image.to_array(), "point": point.to_array() }))
                .collect();
            Ok(json!({ "found": found, "corners": list }))
        };
        answer(list())
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Write lengths measured in space on the current view, between points of the model.
    async fn add_dimensions(&self, Parameters(p): Parameters<AddDimensions>) -> Outcome {
        self.change(
            |d| {
                d.show_layer(Layer::Dimensions, true);
                for m in p.dimensions {
                    d.add_dimension(m.from, m.to, m.offset, m.text)?;
                }
                Ok(())
            },
            |d| Ok(annotations(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Write texts on the current view: at a place in the picture, or beside a point of the model they
    /// are joined to by a line.
    async fn add_notes(&self, Parameters(p): Parameters<AddNotes>) -> Outcome {
        self.change(
            |d| {
                d.show_layer(Layer::Notes, true);
                let projector = Projector::new(&d.camera())?;
                for n in p.notes {
                    let leader = match n.about {
                        None => None,
                        Some(q) => match projector.project(Point3::from_array(q)) {
                            Some(i) => Some(i),
                            None => {
                                return Err(ProjectError::Invalid(
                                    "the point a text is about is behind the observer".into(),
                                ));
                            }
                        },
                    };
                    let at = n.at.map(Point2::from_array);
                    let Some(at) = at.or(leader.map(|l| l + Point2::new(1.5, 1.5))) else {
                        return Err(ProjectError::Invalid("a text needs `at` or `about`".into()));
                    };
                    d.notes.push(Note {
                        view: d.view.clone(),
                        at: at.to_array(),
                        text: n.text,
                        height: n.height.unwrap_or(TEXT_HEIGHT),
                        leader: leader.map(|l| l.to_array()),
                    });
                }
                Ok(())
            },
            |d| Ok(annotations(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Draw a stroke by hand over the current view.
    async fn draw_stroke(&self, Parameters(p): Parameters<DrawStroke>) -> Outcome {
        self.change(
            |d| {
                if p.points.len() < 2 {
                    return Err(ProjectError::Invalid("a stroke needs two points or more".into()));
                }
                let mut style: LineStyle = Layer::Retouch.default_style(Palette::Colour);
                set(&mut style.color, p.color);
                set(&mut style.width, p.width);
                set(&mut style.opacity, p.opacity);
                d.show_layer(Layer::Retouch, true);
                d.retouches.push(Retouch {
                    view: d.view.clone(),
                    points: p.points,
                    widths: p.widths,
                    kind: RetouchKind::Stroke(style),
                });
                Ok(())
            },
            |d| Ok(annotations(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Rub out lines of the current view along a path, as with an eraser. The model is not changed, and
    /// undo or remove_annotation brings the lines back.
    async fn erase(&self, Parameters(p): Parameters<Erase>) -> Outcome {
        self.change(
            |d| {
                d.retouches.push(Retouch {
                    view: d.view.clone(),
                    points: p.points,
                    widths: Vec::new(),
                    kind: RetouchKind::Eraser {
                        radius: p.radius,
                        construction_only: p.construction_only,
                    },
                });
                Ok(())
            },
            |d| Ok(annotations(d)),
        )
    }

    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    /// Circles, dimensions, texts, strokes and rubbings-out of the current view.
    async fn list_annotations(&self) -> Outcome {
        answer(Ok(annotations(&self.document())))
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Take away one thing added over the drawing. Those after it in its list move up by one.
    async fn remove_annotation(&self, Parameters(p): Parameters<RemoveAdded>) -> Outcome {
        self.change(
            |d| {
                let which = match p.kind {
                    Added::Circles => Annotation::Circle(p.index),
                    Added::Dimensions => Annotation::Dimension(p.index),
                    Added::Notes => Annotation::Note(p.index),
                    Added::Retouches => Annotation::Retouch(p.index),
                };
                if d.remove_annotation(which) {
                    Ok(())
                } else {
                    Err(ProjectError::Invalid(format!(
                        "there is no such thing at {}",
                        p.index
                    )))
                }
            },
            |d| Ok(annotations(d)),
        )
    }

    #[tool(annotations(destructive_hint = false, open_world_hint = false))]
    /// Take away everything added over the current view: circles, dimensions, texts, strokes and
    /// rubbings-out.
    async fn clear_annotations(&self) -> Outcome {
        self.change(
            |d| {
                d.clear_annotations();
                Ok(())
            },
            |d| Ok(annotations(d)),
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
    /// How the view is constructed from the plan and the observer: each stage in order, then each
    /// object (its place on the floor, its height and box, its edges) with the lengths it is set up
    /// from. In French, for students. render_construction_board shows the same as pictures.
    async fn construction_stages(&self) -> Outcome {
        let stages = || {
            let d = self.document();
            let making = d.making(d.world())?;
            let told = making.stages.list.iter().zip(&making.steps).enumerate();
            let told = told.map(|(i, (stage, step))| {
                let object = stage.object.and_then(|o| making.scene.objects.get(o));
                json!({
                    "stage": i + 1,
                    "title": step.title,
                    "text": step.text,
                    "object": object.map(|o| &o.id),
                    "lines": stage.lines.len(),
                })
            });
            Ok(json!({ "stages": told.collect::<Vec<_>>() }))
        };
        answer(stages())
    }

    #[tool(annotations(read_only_hint = true, open_world_hint = false))]
    /// See one of the construction boards of the view: 1 is the whole construction, 2 the observer in
    /// plan and from the side then the first stages, four pictures a board. Says how many there are.
    async fn render_construction_board(&self, Parameters(p): Parameters<Board>) -> Outcome {
        let dpi = p.dpi.unwrap_or(110.0);
        if !(20.0..=300.0).contains(&dpi) {
            return answer(fail("dpi must be between 20 and 300"));
        }
        let page = p.board.unwrap_or(1);
        let Some(rank) = page.checked_sub(1) else {
            return answer(fail("boards are numbered from 1"));
        };
        Ok(match self.document().board_picture(rank, dpi) {
            Ok((png, count)) => CallToolResult::success(vec![
                image_of(&png),
                ContentBlock::text(json!({ "board": page, "boards": count }).to_string()),
            ]),
            Err(e) => CallToolResult::error(vec![ContentBlock::text(Failure::from(e).0)]),
        })
    }

    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    /// Write the construction boards to a PDF: the whole construction, the observer in plan and from
    /// the side, then every stage and every object in order, for the view drawn or for all the views.
    async fn export_construction_boards(&self, Parameters(p): Parameters<ExportBoards>) -> Outcome {
        let write = || {
            let path = checked_path(&p.path, &[".pdf"])?;
            let bytes = self.document().export_boards(p.all_views)?;
            write_file(&path, &bytes, p.overwrite)?;
            Ok(json!({ "written": path, "bytes": bytes.len() }))
        };
        answer(write())
    }

    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    /// Write an exercise on the view drawn to a PDF, for students: what is given on the first page, the
    /// answer on the second at the same scale. Also gives both texts, in French. Ask the question
    /// before telling the answer.
    async fn export_exercise(&self, Parameters(p): Parameters<ExportExercise>) -> Outcome {
        let write = || {
            let path = checked_path(&p.path, &[".pdf"])?;
            let made = self.document().exercise(p.exercise, p.object.as_deref())?;
            let bytes = export_sheets(&made.sheets);
            write_file(&path, &bytes, p.overwrite)?;
            Ok(json!({
                "written": path,
                "title": made.title,
                "question": made.question,
                "answer": made.answer,
            }))
        };
        answer(write())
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
            let path = checked_path(&p.path, &[&format!(".{}", p.format.extension())])?;
            let bytes = self.document().export(p.format, p.dpi.unwrap_or(300.0))?;
            write_file(&path, &bytes, p.overwrite)?;
            Ok(json!({ "written": path, "bytes": bytes.len() }))
        };
        answer(write())
    }

    #[tool(annotations(destructive_hint = true, open_world_hint = false))]
    /// Write a full set of views to a folder: facing each of the four walls of the room and at 45° to
    /// each, or every view kept in the project. The project itself does not change.
    async fn export_all_views(&self, Parameters(p): Parameters<ExportViews>) -> Outcome {
        let write = || {
            let folder = checked_path(&p.folder, &[])?;
            std::fs::create_dir_all(&folder)?;
            let mut d = self.document();
            let mut files = Vec::new();
            let mut write = |d: &Document, name: &str| -> Result<(), Failure> {
                for f in &p.formats {
                    let path = folder.join(format!("{name}.{}", f.extension()));
                    write_file(&path, &d.export(*f, 200.0)?, p.overwrite)?;
                    files.push(path);
                }
                Ok(())
            };
            match p.which {
                Which::Walls => {
                    for (view, name) in [(View::OnePoint, "frontal"), (View::TwoPoint, "45deg")] {
                        for (wall, side) in (0..).zip(["east", "north", "west", "south"]) {
                            d.compose(ViewRequest::new(view, wall));
                            write(&d, &format!("{name}-{side}"))?;
                        }
                    }
                }
                Which::Saved if p.one_file => {
                    for f in &p.formats {
                        let (bytes, extension) = d.export_views(*f, 200.0)?;
                        let path = folder.join(format!("views-{}.{extension}", f.extension()));
                        write_file(&path, &bytes, p.overwrite)?;
                        files.push(path);
                    }
                }
                Which::Saved => {
                    for v in d.views.clone() {
                        d.open_view(&v.id)?;
                        write(&d, &format!("{} {}", v.id, file_name(&v.name)))?;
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
