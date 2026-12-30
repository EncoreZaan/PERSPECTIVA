//! What differs between a computer and a browser: opening and saving files, turning BIMCraft
//! projects into geometry, and keeping the project left last. Nothing here blocks the interface;
//! outcomes are collected later from an [`Inbox`].

#[cfg(not(target_arch = "wasm32"))]
mod desktop;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
use desktop as host;
#[cfg(target_arch = "wasm32")]
use web as host;

use std::sync::mpsc::{Receiver, Sender, channel};

pub enum Event {
    /// A file the person chose: its name and content.
    Opened(String, Vec<u8>),
    /// A BIMCraft project, as the GLB made of it.
    Converted(String, Vec<u8>),
    /// A file that could not be read, and why.
    Unreadable(String, String),
    /// The project left last time.
    Recalled(Vec<u8>),
    Saved(String),
    Failed(String),
}

/// Runs dialogs and holds their outcome until it is read.
pub struct Inbox {
    sender: Sender<Event>,
    receiver: Receiver<Event>,
}

impl Default for Inbox {
    fn default() -> Self {
        let (sender, receiver) = channel();
        Self { sender, receiver }
    }
}

/// Something done in the background: on another thread on a computer, between frames in a browser.
#[cfg(target_arch = "wasm32")]
pub trait Work: Future + 'static {}
#[cfg(target_arch = "wasm32")]
impl<F: Future + 'static> Work for F {}
#[cfg(not(target_arch = "wasm32"))]
pub trait Work: Future + Send + 'static {}
#[cfg(not(target_arch = "wasm32"))]
impl<F: Future + Send + 'static> Work for F {}

#[cfg(target_arch = "wasm32")]
fn run(work: impl Work<Output = ()>) {
    wasm_bindgen_futures::spawn_local(work);
}

#[cfg(not(target_arch = "wasm32"))]
fn run(work: impl Work<Output = ()>) {
    std::thread::spawn(move || pollster::block_on(work));
}

impl Inbox {
    /// Opens a file whose content `read` gives, one dropped on the window for instance.
    pub fn load(
        &self,
        name: String,
        read: impl Work<Output = Result<Vec<u8>, String>>,
        wake: impl FnOnce() + Send + 'static,
    ) {
        let sender = self.sender.clone();
        run(async move {
            let _ = sender.send(match read.await {
                Ok(bytes) => Event::Opened(name, bytes),
                Err(why) => Event::Unreadable(name, why),
            });
            wake();
        });
    }

    /// Has BIMCraft turn one of its projects into a GLB file.
    pub fn convert(&self, name: String, project: Vec<u8>, wake: impl FnOnce() + Send + 'static) {
        let sender = self.sender.clone();
        run(async move {
            let event = match host::convert(&name, project).await {
                Ok(glb) => Event::Converted(name, glb),
                Err(why) => Event::Unreadable(name, why),
            };
            let _ = sender.send(event);
            wake();
        });
    }

    /// Reads what [`keep`] kept, if there is something.
    pub fn recall(&self, wake: impl FnOnce() + Send + 'static) {
        let sender = self.sender.clone();
        run(async move {
            if let Some(bytes) = host::recall().await {
                let _ = sender.send(Event::Recalled(bytes));
                wake();
            }
        });
    }

    pub fn next(&self) -> Option<Event> {
        self.receiver.try_recv().ok()
    }

    /// Lets the person choose a file with one of these extensions. `wake` is called when done.
    pub fn open(&self, kind: &str, extensions: &[&str], wake: impl FnOnce() + Send + 'static) {
        let dialog = rfd::AsyncFileDialog::new()
            .add_filter(kind, extensions)
            .pick_file();
        let sender = self.sender.clone();
        run(async move {
            if let Some(file) = dialog.await {
                // The window may be closed by now; then no one is left to tell.
                let _ = sender.send(Event::Opened(file.file_name(), file.read().await));
            }
            wake();
        });
    }

    /// Lets the person choose where to write a file: a download, in a browser.
    pub fn save(&self, name: &str, extension: &str, bytes: Vec<u8>, wake: impl FnOnce() + Send + 'static) {
        let dialog = rfd::AsyncFileDialog::new()
            .set_file_name(name)
            .add_filter(extension, &[extension])
            .save_file();
        let sender = self.sender.clone();
        run(async move {
            if let Some(file) = dialog.await {
                let event = match file.write(&bytes).await {
                    Ok(()) => Event::Saved(file.file_name()),
                    Err(e) => Event::Failed(e.to_string()),
                };
                let _ = sender.send(event);
            }
            wake();
        });
    }
}

/// Keeps a project for the next time the application starts, instead of the one before.
pub fn keep(project: Vec<u8>) {
    #[cfg(target_arch = "wasm32")]
    run(host::keep(project));
    // Done at once: the application may be closing.
    #[cfg(not(target_arch = "wasm32"))]
    host::keep(&project);
}
