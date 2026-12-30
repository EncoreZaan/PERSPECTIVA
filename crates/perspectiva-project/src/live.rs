//! What is open in BIMCraft and SketchCraft: read as it stands, saved or not, and given drawings and
//! cameras. Every call waits on another program: none is to be made from the interface.

use crate::link::Seen;
use crate::{Adjustment, Document, Origin, ProjectError, Reading, SharedSession, lock, read_model};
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

pub(crate) fn draw_in_window(
    window: &mut Window,
    document: &Document,
    view: &str,
    waiting: Option<&Waiting>,
) -> Result<Placed, ProjectError> {
    let (d, name) = shown(document, view)?;
    Ok(window.put_drawing(&name, &d.drawing()?, &d.sheet_options(300.0), waiting)?)
}

pub(crate) fn draw_in_sketch(
    sketch: &mut Sketch,
    document: &Document,
    view: &str,
) -> Result<Placed, ProjectError> {
    let (d, name) = shown(document, view)?;
    Ok(sketch.put_drawing(&name, &d.drawing()?, &d.sheet_options(300.0))?)
}

/// Draws a view on a sheet of the project its model comes from, in the program that has it open. A
/// drawing made of it before is replaced where it is.
pub fn send_sheet(session: &SharedSession, view: &str) -> Result<Placed, ProjectError> {
    let (document, origin) = {
        let s = lock(session);
        (s.document().clone(), s.link().map(|l| l.origin.clone()))
    };
    match desk(origin.as_ref())? {
        Desk::Building(mut w) => draw_in_window(&mut w, &document, view, None),
        Desk::Sketch(mut s) => draw_in_sketch(&mut s, &document, view),
    }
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
