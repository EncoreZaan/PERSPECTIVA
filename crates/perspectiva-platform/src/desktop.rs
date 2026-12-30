use crate::{Event, File};
use perspectiva_project::{Adjustment, ProjectError, Reading, read_model as read};
use std::path::PathBuf;

pub use crate::memory::{keep, recall};

pub async fn read_model(file: File, adjustment: Adjustment) -> Result<Reading, ProjectError> {
    match &file.path {
        Some(p) => read(p, adjustment),
        None => Err(ProjectError::Missing(file.name)),
    }
}

pub fn load(path: PathBuf) -> Event {
    let name = path.file_name().unwrap_or_default();
    let mut file = File {
        name: name.to_string_lossy().into_owned(),
        path: None,
        bytes: Vec::new(),
    };
    if !file.is_model() {
        match std::fs::read(&path) {
            Ok(bytes) => file.bytes = bytes,
            Err(e) => return Event::Unreadable(file.name, e.to_string()),
        }
    }
    file.path = Some(path);
    Event::Opened(file)
}

pub async fn chosen(file: rfd::FileHandle) -> Event {
    load(file.path().to_owned())
}

pub fn path_of(file: &rfd::FileHandle) -> Option<PathBuf> {
    Some(file.path().to_owned())
}
