//! The document of PERSPECTIVA and every operation on it. The interface and the MCP server are two
//! ways of driving this crate, so both always give the same drawing.

mod boards;
mod cameras;
mod document;
mod exercises;
#[cfg(not(target_arch = "wasm32"))]
mod files;
#[cfg(not(target_arch = "wasm32"))]
mod follow;
mod guide;
mod light;
mod link;
#[cfg(not(target_arch = "wasm32"))]
mod live;
mod maquette;
mod mirror;
mod model;
mod section;
mod session;
mod suggest;

pub use boards::{Making, category_name, object_name};
pub use cameras::Reading;
pub use document::{
    Annotation, Document, LinesShown, Observer, Orientation, PlacedCircle, Report, SCHEMA, STRONGEST,
    SavedView, SheetSetup, VanishingReport, View, ViewRequest, file_name,
};
pub use exercises::{Exercise, ExerciseKind};
#[cfg(not(target_arch = "wasm32"))]
pub use files::{Recent, folder, keeps_sheets, read_model, recent_models, remember_link, remembered_link};
#[cfg(not(target_arch = "wasm32"))]
pub use follow::follow;
pub use guide::{Step, tenths};
pub use light::{LightSetup, LightSource};
pub use link::{Link, Origin};
#[cfg(not(target_arch = "wasm32"))]
pub use live::{OpenModel, has_open, open_models, read_open, send_camera, send_sheet};
pub use maquette::Maquette;
pub use mirror::{Mirror, Taken, Told};
pub use model::{Item, MAX_ITEMS, Model, Opening, OpeningKind, Shape, Template, Volume};
pub use perspectiva_camera::Placement as FrontalPlacement;
#[cfg(not(target_arch = "wasm32"))]
pub use perspectiva_import::convert;
pub use perspectiva_import::{
    Adjustment, BIMCRAFT_EXTENSIONS, Program, READ_EXTENSIONS, project_cameras, sketchcraft_cameras, to_glb,
};
#[cfg(not(target_arch = "wasm32"))]
pub use perspectiva_programs::{
    Attendant, Extension, Folders, LinkError, Placed, Startup, be_attendant, be_present, is_present,
};
pub use section::Section;
pub use session::{Session, SharedSession, lock, share};
pub use suggest::Suggestion;

use perspectiva_camera::CameraError;
use perspectiva_export::ExportError;
use perspectiva_import::ImportError;

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("{0}")]
    Invalid(String),
    #[error("there is no object `{0}`")]
    UnknownObject(String),
    #[error(transparent)]
    Camera(#[from] CameraError),
    #[error(transparent)]
    Export(#[from] ExportError),
    #[error(transparent)]
    Import(#[from] ImportError),
    #[cfg(not(target_arch = "wasm32"))]
    #[error(transparent)]
    Program(#[from] perspectiva_programs::LinkError),
    #[error(
        "`{0}` is not what is open in BIMCraft or SketchCraft: open it there, then open what is open there"
    )]
    NotOpen(String),
    #[error(
        "the camera `{0}` cannot be drawn: it looks too steeply, too wide or too narrow, or from too high"
    )]
    Undrawable(String),
    #[error(
        "this view does not lend itself to this exercise: take a level view at 45° to the walls, of a room with objects"
    )]
    NoExercise,
    #[error("the model `{0}` is not there any more")]
    Missing(String),
    #[error("this archive cannot be read: {0}")]
    Archive(#[from] zip::result::ZipError),
    #[error("this archive cannot be read: {0}")]
    Read(#[from] std::io::Error),
    #[error("this is not a PERSPECTIVA project: {0}")]
    Format(#[from] serde_json::Error),
    #[error(
        "this project was made by a newer version (format {found}, this version reads up to {supported})"
    )]
    Newer { found: u32, supported: u32 },
}

pub(crate) fn invalid<T>(message: impl Into<String>) -> Result<T, ProjectError> {
    Err(ProjectError::Invalid(message.into()))
}

/// Checks that a number the user gives is in a sensible range.
pub(crate) fn within(name: &str, value: f64, lowest: f64, highest: f64) -> Result<(), ProjectError> {
    if value.is_finite() && (lowest..=highest).contains(&value) {
        return Ok(());
    }
    invalid(format!(
        "{name} must be between {lowest} and {highest}, not {value}"
    ))
}
