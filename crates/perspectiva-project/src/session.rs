use crate::{Document, Link, Origin, ProjectError, Reading};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Steps kept to undo.
const HISTORY: usize = 200;

/// An open document and its history. Changes are checked, all or nothing.
pub struct Session {
    document: Document,
    undo: VecDeque<Document>,
    redo: Vec<Document>,
    revision: u64,
    gesture: Option<u64>,
    watcher: Option<Box<dyn Fn() + Send + Sync>>,
    link: Option<Link>,
}

/// A session driven from several places: the window and the MCP server, for instance.
pub type SharedSession = Arc<Mutex<Session>>;

pub fn share(document: Document) -> SharedSession {
    Arc::new(Mutex::new(Session::new(document)))
}

/// Locks a session. Edits are applied whole or not at all, so one left by a thread that failed is
/// still sound.
pub fn lock(session: &SharedSession) -> MutexGuard<'_, Session> {
    session.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Session {
    pub fn new(document: Document) -> Self {
        Self {
            document,
            undo: VecDeque::new(),
            redo: Vec::new(),
            revision: 0,
            gesture: None,
            watcher: None,
            link: None,
        }
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    /// Changes with every change of the document.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Calls `watcher` after every change, so that a window can show what an AI client does. The
    /// session is locked meanwhile: the watcher must only pass the news on.
    pub fn watch(&mut self, watcher: impl Fn() + Send + Sync + 'static) {
        self.watcher = Some(Box::new(watcher));
    }

    fn changed(&mut self) {
        self.revision += 1;
        self.tell();
    }

    fn tell(&self) {
        if let Some(w) = &self.watcher {
            w();
        }
    }

    /// Where the model comes from, if it is known.
    pub fn link(&self) -> Option<&Link> {
        self.link.as_ref()
    }

    /// Says where the model of the document comes from. It is followed from then on.
    pub fn link_to(&mut self, origin: Origin) {
        let model = self.document.maquette.as_ref();
        self.link = model.map(|m| Link::new(origin, m));
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(l) = &mut self.link {
            l.keep_sheets = l.origin.path.as_deref().is_some_and(crate::keeps_sheets);
        }
        self.tell();
    }

    /// Says that the model now shown is another reading of its origin. It is read again: the views
    /// may have lost their cameras.
    pub fn keep_link(&mut self) {
        if let (Some(l), Some(m)) = (&mut self.link, &self.document.maquette) {
            l.prints.insert(m.print());
            l.origin.seen = None;
        }
    }

    /// Leaves the place the model came from.
    pub fn unlink(&mut self) {
        self.link = None;
        self.tell();
    }

    /// Takes the new states of the model as they come, or no more.
    pub fn follow_link(&mut self, follow: bool) {
        if let Some(l) = &mut self.link {
            l.follow = follow;
        }
        self.tell();
    }

    /// Keeps the drawings made on the sheets of the model up to date, or no more. Remembered for that
    /// model, but for a project of BIMCraft never saved.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn keep_sheets(&mut self, keep: bool) -> Result<(), ProjectError> {
        let Some(l) = &mut self.link else { return Ok(()) };
        l.keep_sheets = keep;
        let path = l.origin.path.clone();
        self.tell();
        path.map_or(Ok(()), |p| crate::files::remember_sheets(&p, keep))
    }

    /// Changes what is known of the link, and tells.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn note_link(&mut self, change: impl FnOnce(&mut Link)) {
        if let Some(l) = &mut self.link {
            change(l);
            self.tell();
        }
    }

    /// Takes what was read of the model, in the state `origin` says.
    pub fn renew(&mut self, origin: Origin, read: Result<Reading, ProjectError>) {
        let before = self.revision;
        let print = read.as_ref().ok().map(|r| r.maquette.print());
        let mut apart = Vec::new();
        let problem = read
            .and_then(|r| {
                self.edit(|d| {
                    apart = d.update_from(r);
                    Ok(())
                })
            })
            .err();
        let changed = self.revision != before;
        if let Some(l) = &mut self.link {
            l.origin = origin;
            if problem.is_none() {
                l.prints.extend(print);
                l.renewed += u32::from(changed);
                l.apart = apart;
            }
            l.problem = problem;
        }
        self.tell();
    }

    /// Takes a document as the one the session starts from, with nothing to undo before it.
    pub fn start_from(&mut self, document: Document) -> Result<(), ProjectError> {
        document.check()?;
        self.document = document;
        self.undo.clear();
        self.redo.clear();
        self.gesture = None;
        self.changed();
        Ok(())
    }

    /// Applies a change as one step. An error leaves the document as it was.
    pub fn edit<T>(
        &mut self,
        change: impl FnOnce(&mut Document) -> Result<T, ProjectError>,
    ) -> Result<T, ProjectError> {
        let mut next = self.document.clone();
        let out = change(&mut next)?;
        self.replace(next, None)?;
        Ok(out)
    }

    /// Takes a changed document. Changes that follow each other in one `gesture`, such as dragging
    /// a slider, are one step.
    pub fn replace(&mut self, mut next: Document, gesture: Option<u64>) -> Result<(), ProjectError> {
        if next == self.document {
            return Ok(());
        }
        next.check()?;
        next.settle(&self.document);
        self.step(next, gesture);
        Ok(())
    }

    /// Takes a document exactly as it is, as one step: one already settled somewhere else.
    pub(crate) fn put(&mut self, document: Document) -> Result<(), ProjectError> {
        document.check()?;
        self.step(document, None);
        Ok(())
    }

    fn step(&mut self, next: Document, gesture: Option<u64>) {
        let previous = std::mem::replace(&mut self.document, next);
        if gesture.is_none() || gesture != self.gesture {
            if self.undo.len() == HISTORY {
                self.undo.pop_front();
            }
            self.undo.push_back(previous);
        }
        self.gesture = gesture;
        self.redo.clear();
        self.changed();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Whether there was something to undo.
    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop_back() else {
            return false;
        };
        self.redo.push(std::mem::replace(&mut self.document, previous));
        self.gesture = None;
        self.changed();
        true
    }

    /// Whether there was something to redo.
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false };
        self.undo.push_back(std::mem::replace(&mut self.document, next));
        self.gesture = None;
        self.changed();
        true
    }
}
