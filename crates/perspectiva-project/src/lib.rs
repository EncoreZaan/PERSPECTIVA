//! The document of PERSPECTIVA and every operation on it. The interface and the MCP server are two
//! ways of driving this crate, so both always give the same drawing.

mod document;
mod guide;
mod model;
mod session;

pub use document::{Document, Observer, Report, SCHEMA, SheetSetup, VanishingReport, View, ViewRequest};
pub use guide::{Step, tenths};
pub use model::{Item, MAX_ITEMS, Model, Opening, OpeningKind, Shape, Template, Volume};
pub use perspectiva_camera::Placement as FrontalPlacement;
pub use session::{Session, SharedSession, lock, share};

use perspectiva_camera::CameraError;
use perspectiva_export::ExportError;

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
