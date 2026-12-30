//! The project left last, kept in the folder of the application.

use perspectiva_project::folder;
use std::path::PathBuf;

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
