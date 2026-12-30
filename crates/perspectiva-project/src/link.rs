//! The file a model comes from, followed while its author goes on working on it.

use crate::{Maquette, ProjectError};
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

/// The file the model came from. It is known to the session and never written in the project.
#[derive(Debug)]
pub struct Link {
    pub path: PathBuf,
    /// Take each new state of the file as soon as it is saved.
    pub follow: bool,
    /// Why its last state could not be taken.
    pub problem: Option<ProjectError>,
    /// How many times it was taken anew.
    pub renewed: u32,
    /// The state read last; none to read it at once.
    pub(crate) seen: Option<Stamp>,
    /// The models that came from it. When an undo brings back another, the file is not its own.
    pub(crate) prints: BTreeSet<u64>,
}

impl Link {
    pub(crate) fn new(path: PathBuf, seen: Option<Stamp>, model: &Maquette) -> Self {
        Self {
            path,
            follow: true,
            problem: None,
            renewed: 0,
            seen,
            prints: BTreeSet::from([model.print()]),
        }
    }

    /// Its name, without its folder.
    pub fn name(&self) -> String {
        let name = self.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod watch {
    use super::Stamp;
    use crate::{SharedSession, lock, read_model};
    use std::sync::Arc;
    use std::time::Duration;

    /// Between two looks at the file.
    const PERIOD: Duration = Duration::from_millis(500);

    /// Looks once at the file of the session's link, and takes its new state if it has one that has
    /// not changed since `last`, the look before: a file is not read while it is being written.
    pub(crate) fn look(session: &SharedSession, last: &mut Option<Stamp>) {
        let (path, adjustment) = {
            let session = lock(session);
            let Some(link) = session.link().filter(|l| l.follow) else {
                return;
            };
            let Some(stamp) = Stamp::of(&link.path) else {
                return;
            };
            let own = session.document().maquette.as_ref();
            if link.seen == Some(stamp) || !own.is_some_and(|m| link.prints.contains(&m.print())) {
                return;
            }
            if *last != Some(stamp) {
                *last = Some(stamp);
                return;
            }
            (link.path.clone(), session.document().adjustment)
        };
        // Read with the session free: it takes seconds.
        let read = read_model(&path, adjustment);
        let mut session = lock(session);
        let same = session.link().is_some_and(|l| l.path == path && l.follow);
        if same && session.document().adjustment == adjustment {
            session.renew(*last, read);
        }
    }

    /// Follows the file of the session's link for as long as the session is used: a wall moved in
    /// BIMCraft moves in the drawing once saved.
    pub fn follow(session: &SharedSession) {
        let session = Arc::downgrade(session);
        std::thread::spawn(move || {
            let mut last = None;
            loop {
                std::thread::sleep(PERIOD);
                let Some(session) = session.upgrade() else { return };
                look(&session, &mut last);
            }
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use watch::follow;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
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
        let stamp = Stamp::of(&path);
        let first = read_model(&path, Adjustment::default()).unwrap();
        let session = share(Document::from_maquette("bloc", first));
        lock(&session).link_to(path.clone(), stamp);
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
        let mut last = None;
        for _ in 0..3 {
            watch::look(&session, &mut last);
        }
        assert_eq!((top(), lock(&session).link().unwrap().renewed), (2.0, 0));

        // Seen once, it may still be being written; seen twice the same, it is read.
        std::fs::write(&path, block(3.25)).unwrap();
        watch::look(&session, &mut last);
        assert_eq!(top(), 2.0);
        watch::look(&session, &mut last);
        assert_eq!(top(), 3.25);
        assert_eq!(lock(&session).link().unwrap().renewed, 1);
        assert_eq!(lock(&session).document().views.len(), 2);

        // A file broken meanwhile leaves the model as it was, and says why.
        std::fs::write(&path, "o nothing\n").unwrap();
        for _ in 0..2 {
            watch::look(&session, &mut last);
        }
        assert_eq!(top(), 3.25);
        assert!(lock(&session).link().unwrap().problem.is_some());

        // Undone, it is not taken again until it changes. A project without it does not get it.
        assert!(lock(&session).undo());
        assert_eq!(top(), 2.0);
        std::fs::write(&path, block(5.5)).unwrap();
        for _ in 0..2 {
            watch::look(&session, &mut last);
        }
        assert_eq!(top(), 5.5);
        lock(&session)
            .replace(Document::new(crate::Template::Cube), None)
            .unwrap();
        std::fs::write(&path, block(6.75)).unwrap();
        for _ in 0..3 {
            watch::look(&session, &mut last);
        }
        assert!(lock(&session).document().maquette.is_none());
        std::fs::remove_file(path).unwrap();
    }
}
