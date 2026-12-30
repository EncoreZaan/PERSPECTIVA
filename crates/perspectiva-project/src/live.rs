//! What is open in BIMCraft and SketchCraft: read as it stands, saved or not, and given drawings and
//! cameras. Every call waits on another program: none is to be made from the interface.

use crate::link::Seen;
use crate::{Adjustment, Document, Link, Origin, ProjectError, Reading, SharedSession, lock, read_model};
use perspectiva_construction::Drawing;
use perspectiva_export::SheetOptions;
use perspectiva_import::{BIMCRAFT_EXTENSIONS, Camera, Program};
use perspectiva_programs::{LinkError, Placed, Sketch, Waiting, Window, bridge_file, live_model};
use std::path::{Path, PathBuf};

/// A model a program has open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenModel {
    pub program: Program,
    pub name: String,
    /// None for a project of BIMCraft never saved.
    pub path: Option<PathBuf>,
}

/// SketchCraft keeps what it has open in one file, under one name.
const SKETCH: &str = "Modèle SketchCraft";

pub(crate) fn window() -> Result<Window, ProjectError> {
    let bridge = bridge_file().ok_or(LinkError::NoWindow)?;
    Ok(Window::connect(&bridge)?)
}

/// Whether two paths lead to one file.
pub(crate) fn one_file(a: &Path, b: &Path) -> bool {
    let whole = |p: &Path| std::fs::canonicalize(p);
    a == b || matches!((whole(a), whole(b)), (Ok(a), Ok(b)) if a == b)
}

/// Whether a file is the one SketchCraft keeps the model it has open in.
pub(crate) fn is_live_sketch(path: &Path) -> bool {
    live_model().is_some_and(|l| one_file(&l, path))
}

/// The models open now. SketchCraft leaves the last one it had when it closes.
pub fn open_models() -> Vec<OpenModel> {
    let building = window().and_then(|mut w| Ok(w.state()?)).ok().map(|s| OpenModel {
        program: Program::Bimcraft,
        name: title(&s.name, s.path.as_deref()),
        path: s.path,
    });
    let sketch = live_model().filter(|p| p.is_file()).map(|p| OpenModel {
        program: Program::Sketchcraft,
        name: SKETCH.into(),
        path: Some(p),
    });
    building.into_iter().chain(sketch).collect()
}

/// Whether what a program has open is this file.
pub fn has_open(program: Program, path: &Path) -> bool {
    let this = |m: &OpenModel| m.program == program && m.path.as_deref().is_some_and(|p| one_file(p, path));
    open_models().iter().any(this)
}

/// The file's name says more than the project's, which few people fill in.
fn title(name: &str, path: Option<&Path>) -> String {
    let file = path.and_then(Path::file_name);
    file.map_or(name.into(), |f| f.to_string_lossy().into_owned())
}

/// The model of a window, read whole.
pub(crate) fn read_window(window: &mut Window, adjustment: Adjustment) -> Result<Reading, ProjectError> {
    let cameras = Some((Program::Bimcraft, window.cameras()?));
    Reading::adjusted(&window.glb()?, cameras, adjustment)
}

/// Reads the model a program has open, to be followed from then on without being saved.
pub fn read_open(program: Program, adjustment: Adjustment) -> Result<(Origin, Reading), ProjectError> {
    match program {
        Program::Bimcraft => {
            let mut window = window()?;
            let state = window.state()?;
            let reading = read_window(&mut window, adjustment)?;
            let origin = Origin {
                name: title(&state.name, state.path.as_deref()),
                path: state.path,
                live: Some(program),
                seen: Some(Seen::Open(state.mark)),
            };
            Ok((origin, reading))
        }
        Program::Sketchcraft => {
            let path = live_model()
                .filter(|p| p.is_file())
                .ok_or(LinkError::NoSketchcraft)?;
            let origin = Origin {
                name: SKETCH.into(),
                live: Some(program),
                ..Origin::file(path.clone())
            };
            Ok((origin, read_model(&path, adjustment)?))
        }
    }
}

/// A program with the model of a session open, ready to be written in.
enum Desk {
    Building(Window),
    Sketch(Sketch),
}

fn desk(origin: Option<&Origin>) -> Result<Desk, ProjectError> {
    let none = || ProjectError::NotOpen(origin.map_or("?", |o| &o.name).into());
    let origin = origin.ok_or_else(none)?;
    if let Some(path) = origin.path.as_deref().filter(|p| is_live_sketch(p)) {
        return Ok(Desk::Sketch(Sketch::open(path)?));
    }
    let extension = origin.path.as_ref().and_then(|p| p.extension());
    let extension = extension.map(|e| e.to_string_lossy().to_lowercase());
    if extension.is_some_and(|e| !BIMCRAFT_EXTENSIONS.contains(&&*e)) {
        return Err(none());
    }
    let mut window = window()?;
    let state = window.state()?;
    let same = match (&origin.path, &state.path) {
        (Some(a), Some(b)) => one_file(a, b),
        (None, None) => origin.name == state.name,
        _ => false,
    };
    if same {
        Ok(Desk::Building(window))
    } else {
        Err(none())
    }
}

/// A view, by its identifier, as it is drawn: the project showing it, and the name of its camera
/// where it has one, which is what the programs know it by.
fn shown(document: &Document, view: &str) -> Result<(Document, String), ProjectError> {
    let mut d = document.clone();
    d.open_view(view)?;
    let v = d.views.iter().find(|v| v.id == view);
    let name = v.map(|v| v.camera.as_ref().map_or(&v.name, |c| &c.name).clone());
    Ok((d, name.unwrap_or_default()))
}

/// The ink of a view as it was drawn there: when it is the same, there is nothing to draw again.
pub(crate) type Sent = perspectiva_export::Sheet;

/// A view ready to be drawn on a sheet of another program.
pub(crate) struct Ready {
    view: String,
    /// What that program calls it.
    name: String,
    drawing: Drawing,
    options: SheetOptions,
    ink: Sent,
}

impl Ready {
    pub fn new(document: &Document, view: &str) -> Result<Self, ProjectError> {
        let (d, name) = shown(document, view)?;
        let (drawing, options) = (d.drawing()?, d.sheet_options(300.0));
        Ok(Self {
            view: view.into(),
            name,
            ink: Sent::lay_out(&drawing, &options)?,
            drawing,
            options,
        })
    }

    pub fn is_drawn(&self, link: &Link) -> bool {
        link.sent.get(&self.view) == Some(&self.ink)
    }

    /// Remembers what was drawn. One that was refused is not tried again either, until it changes.
    pub fn note(self, session: &SharedSession) {
        lock(session).note_link(|l| {
            l.sent.insert(self.view, self.ink);
        });
    }

    pub fn put(&self, window: &mut Window, waiting: Option<&Waiting>) -> Result<Placed, ProjectError> {
        Ok(window.put_drawing(&self.name, &self.drawing, &self.options, waiting)?)
    }

    pub fn put_in_sketch(&self, sketch: &mut Sketch) -> Result<Placed, ProjectError> {
        Ok(sketch.put_drawing(&self.name, &self.drawing, &self.options)?)
    }
}

/// The views a program knows by these names.
pub(crate) fn named(document: &Document, names: &[String]) -> Vec<String> {
    let name = |v: &crate::SavedView| v.camera.as_ref().map_or(&v.name, |c| &c.name).clone();
    let own = document.views.iter().filter(|v| names.contains(&name(v)));
    own.map(|v| v.id.clone()).collect()
}

/// Draws a view on a sheet of the project its model comes from, in the program that has it open. A
/// drawing made of it before is replaced where it is.
pub fn send_sheet(session: &SharedSession, view: &str) -> Result<Placed, ProjectError> {
    let (document, origin) = {
        let s = lock(session);
        (s.document().clone(), s.link().map(|l| l.origin.clone()))
    };
    let ready = Ready::new(&document, view)?;
    let placed = match desk(origin.as_ref())? {
        Desk::Building(mut w) => ready.put(&mut w, None),
        Desk::Sketch(mut s) => ready.put_in_sketch(&mut s),
    }?;
    ready.note(session);
    Ok(placed)
}

/// Places the camera of a view in the program that has the model open, or moves the one the view comes
/// from. The camera as that program has it.
pub fn send_camera(session: &SharedSession, view: &str) -> Result<Camera, ProjectError> {
    let (document, origin) = {
        let s = lock(session);
        (s.document().clone(), s.link().map(|l| l.origin.clone()))
    };
    if document.adjustment != Adjustment::default() {
        return crate::invalid(
            "the model was put right here: a camera would be elsewhere in its own program",
        );
    }
    let mut desk = desk(origin.as_ref())?;
    let program = match desk {
        Desk::Building(_) => Program::Bimcraft,
        Desk::Sketch(_) => Program::Sketchcraft,
    };
    let (d, name) = shown(&document, view)?;
    let known = d
        .views
        .iter()
        .find(|v| v.id == view)
        .and_then(|v| v.camera.as_ref());
    let known = known.filter(|c| c.program == program).map(|c| c.id.clone());
    let camera = d.observer.camera_for(program, &name);
    let made = match &mut desk {
        Desk::Building(w) => w.put_camera(known.as_deref(), &camera)?,
        Desk::Sketch(s) => s.put_camera(&camera)?,
    };
    lock(session).edit(|d| {
        d.link_camera(view, made.clone());
        Ok(())
    })?;
    Ok(made)
}
