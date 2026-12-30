use crate::{Document, ProjectError};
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
        if let Some(w) = &self.watcher {
            w();
        }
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
        Ok(())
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
