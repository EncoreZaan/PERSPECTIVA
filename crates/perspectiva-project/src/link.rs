//! Where a model comes from, followed while its author goes on working on it: a file, or the project
//! open in the program it is made with. See `docs/LINKS.md`.

use crate::{Maquette, ProjectError};
use perspectiva_import::Program;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Tells one state of a file from another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    modified: SystemTime,
    length: u64,
}

impl Stamp {
    /// The state a file is in, if it is there. To be taken before reading it: what is written
    /// meanwhile is then seen as new.
    pub fn of(path: &Path) -> Option<Self> {
        let m = std::fs::metadata(path).ok()?;
        Some(Self {
            modified: m.modified().ok()?,
            length: m.len(),
        })
    }
}

/// One state of a model, to tell it from the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seen {
    File(Stamp),
    /// As its program had it open, saved or not.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(dead_code, reason = "a browser reaches no program")
    )]
    Open(u64),
}

/// Where a model was read, and in which state. Never written in the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    /// None for a project open in BIMCraft and never saved.
    pub path: Option<PathBuf>,
    /// What people call it.
    pub name: String,
    /// The program that has it open, and whose work shows here without being saved.
    pub live: Option<Program>,
    /// The state read last; none to read it at once.
    pub(crate) seen: Option<Seen>,
}

impl Origin {
    /// The name without what tells the kind of file, for a project made from it.
    pub fn title(&self) -> &str {
        let stem = self.path.as_ref().and(self.name.rsplit_once('.'));
        stem.map_or(&self.name, |s| s.0)
    }

    /// Whether the program it comes from can be given cameras and drawings.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn can_receive(&self) -> bool {
        use perspectiva_import::BIMCRAFT_EXTENSIONS;
        let extension = self.path.as_ref().and_then(|p| p.extension());
        let extension = extension.map(|e| e.to_string_lossy().to_lowercase());
        self.live.is_some() || extension.is_none_or(|e| BIMCRAFT_EXTENSIONS.contains(&&*e))
    }

    /// A file about to be read. To be made before reading it: what is written meanwhile is then seen
    /// as new.
    pub fn file(path: PathBuf) -> Self {
        Self {
            seen: Stamp::of(&path).map(Seen::File),
            ..Self::unread(path)
        }
    }

    /// A file to read again as soon as it is followed.
    pub fn unread(path: PathBuf) -> Self {
        let name = path.file_name().unwrap_or_default();
        Self {
            name: name.to_string_lossy().into_owned(),
            path: Some(path),
            live: None,
            seen: None,
        }
    }
}

/// Where the model came from, and how following it goes.
#[derive(Debug)]
pub struct Link {
    pub origin: Origin,
    /// Take each new state as soon as it is there.
    pub follow: bool,
    /// Draw again, on the sheets there, the views whose drawing is no longer the same.
    pub keep_sheets: bool,
    /// Why the last state could not be taken, or the last drawing asked for not be made.
    pub problem: Option<ProjectError>,
    /// How many times it was taken anew.
    pub renewed: u32,
    /// Cameras placed there that cannot be drawn.
    pub apart: Vec<String>,
    /// Sheets drawn on there because they waited for it, in order.
    pub placed: Vec<String>,
    /// The models that came from it. When an undo brings back another, the origin is not its own.
    pub(crate) prints: BTreeSet<u64>,
    /// What was last drawn there of each view, by its identifier.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) sent: std::collections::BTreeMap<String, crate::live::Sent>,
}

impl Link {
    pub(crate) fn new(origin: Origin, model: &Maquette) -> Self {
        Self {
            origin,
            follow: true,
            keep_sheets: false,
            problem: None,
            renewed: 0,
            apart: Vec::new(),
            placed: Vec::new(),
            prints: BTreeSet::from([model.print()]),
            #[cfg(not(target_arch = "wasm32"))]
            sent: std::collections::BTreeMap::new(),
        }
    }

    pub fn name(&self) -> &str {
        &self.origin.name
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::follow::Watcher;
    use crate::{Adjustment, Document, lock, read_model, share};

    fn block(height: f64) -> String {
        let mut s = String::from("# units: meters\n# z up\no block\n");
        for i in 0..8 {
            let on = |bit: u32| f64::from((i >> bit) & 1);
            s += &format!("v {} {} {}\n", on(0) * 3.0, on(1) * 4.0, on(2) * height);
        }
        s + "f 1 3 4 2\nf 5 6 8 7\nf 1 2 6 5\nf 3 7 8 4\nf 1 5 7 3\nf 2 4 8 6\n"
    }

    #[test]
    fn a_model_saved_again_is_taken_and_its_views_are_kept() {
        let path = std::env::temp_dir().join(format!("perspectiva-link-{}.obj", std::process::id()));
        std::fs::write(&path, block(2.0)).unwrap();
        let origin = Origin::file(path.clone());
        let first = read_model(&path, Adjustment::default()).unwrap();
        let session = share(Document::from_reading("bloc", first));
        lock(&session).link_to(origin);
        let top = || {
            let s = lock(&session);
            s.document().maquette.as_ref().unwrap().objects()[0].bounds[1].z
        };
        lock(&session)
            .edit(|d| {
                d.add_view(Some("Autre".into()));
                Ok(())
            })
            .unwrap();
        let mut watcher = Watcher::apart();
        for _ in 0..3 {
            watcher.look(&session);
        }
        assert_eq!((top(), lock(&session).link().unwrap().renewed), (2.0, 0));

        // Seen once, it may still be being written; seen twice the same, it is read.
        std::fs::write(&path, block(3.25)).unwrap();
        watcher.look(&session);
        assert_eq!(top(), 2.0);
        watcher.look(&session);
        assert_eq!(top(), 3.25);
        assert_eq!(lock(&session).link().unwrap().renewed, 1);
        assert_eq!(lock(&session).document().views.len(), 2);

        // A file broken meanwhile leaves the model as it was, and says why.
        std::fs::write(&path, "o nothing\n").unwrap();
        for _ in 0..2 {
            watcher.look(&session);
        }
        assert_eq!(top(), 3.25);
        assert!(lock(&session).link().unwrap().problem.is_some());

        // Undone, it is not taken again until it changes. A project without it does not get it.
        assert!(lock(&session).undo());
        assert_eq!(top(), 2.0);
        std::fs::write(&path, block(5.5)).unwrap();
        for _ in 0..2 {
            watcher.look(&session);
        }
        assert_eq!(top(), 5.5);
        lock(&session)
            .replace(Document::new(crate::Template::Cube), None)
            .unwrap();
        std::fs::write(&path, block(6.75)).unwrap();
        for _ in 0..3 {
            watcher.look(&session);
        }
        assert!(lock(&session).document().maquette.is_none());
        std::fs::remove_file(path).unwrap();
    }
}
