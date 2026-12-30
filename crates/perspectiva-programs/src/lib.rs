//! BIMCraft and SketchCraft as they are open on this computer: reads what they hold, saved or not,
//! and puts cameras and drawings in them. Each is asked through the way in its authors made for
//! other programs: neither is changed. See `docs/LINKS.md`.
//!
//! Nothing here knows a PERSPECTIVA project. Every call may wait on another program: none is to be
//! made from the interface.

mod attendant;
mod bimcraft;
mod extensions;
mod ink;
mod sketchcraft;

pub use attendant::{Attendant, Startup, be_attendant, be_present, is_present};
pub use bimcraft::{State, Waiting, Window, bridge_file};
pub use extensions::{Extension, Folders};
pub use sketchcraft::{Sketch, live_model};

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("no BIMCraft window can be reached: open BIMCraft, and tick File > Settings > Agents > Listen")]
    NoWindow,
    #[error("the BIMCraft window closed")]
    Closed,
    #[error("BIMCraft lets other programs only read: tick File > Settings > Agents > Allow agents to edit")]
    ReadOnly,
    #[error("{0} refused: {1}")]
    Refused(&'static str, String),
    #[error("{0} answered something that is not understood: {1}")]
    Unclear(&'static str, String),
    #[error("SketchCraft was not found on this computer")]
    NoSketchcraft,
    #[error("the drawing has {0} lines, more than the {1} a sheet takes: hide some kinds of lines")]
    TooManyLines(usize, usize),
    #[error("{0}")]
    File(#[from] std::io::Error),
}

/// Where a drawing was put.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    /// Number and name of the sheet.
    pub sheet: String,
    /// It took the place of an earlier drawing of the same view.
    pub renewed: bool,
}

fn variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn home() -> Option<PathBuf> {
    variable(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
}

/// Starts a program without a console window of its own.
fn quiet(program: &std::path::Path) -> std::process::Command {
    #[allow(unused_mut)]
    let mut command = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}
