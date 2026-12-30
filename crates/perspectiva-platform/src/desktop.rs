use crate::{Event, File};
use perspectiva_project::{Adjustment, Maquette, ProjectError, folder, read_model as read};
use std::path::PathBuf;

pub async fn read_model(file: File, adjustment: Adjustment) -> Result<Maquette, ProjectError> {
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

fn place() -> Option<PathBuf> {
    Some(folder()?.join("last.perspectiva"))
}

pub async fn recall() -> Option<Vec<u8>> {
    std::fs::read(place()?).ok()
}

pub fn keep(project: &[u8]) {
    let write = |to: PathBuf| {
        std::fs::create_dir_all(to.parent()?).ok()?;
        // Written beside, then put in place: a computer that stops meanwhile leaves the former one.
        let next = to.with_extension("next");
        std::fs::write(&next, project).ok()?;
        std::fs::rename(next, to).ok()
    };
    if place().and_then(write).is_none() {
        tracing::error!("the project could not be kept for next time");
    }
}
