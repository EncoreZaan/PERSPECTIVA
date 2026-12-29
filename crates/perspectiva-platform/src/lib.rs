//! What differs between a computer and a browser: opening and saving files. Dialogs never block the
//! interface; their outcome is collected later from an [`Inbox`].

use std::sync::mpsc::{Receiver, Sender, channel};

pub enum Event {
    /// A file the person chose: its name and content.
    Opened(String, Vec<u8>),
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

#[cfg(target_arch = "wasm32")]
fn run(work: impl Future<Output = ()> + 'static) {
    wasm_bindgen_futures::spawn_local(work);
}

#[cfg(not(target_arch = "wasm32"))]
fn run(work: impl Future<Output = ()> + Send + 'static) {
    std::thread::spawn(move || pollster::block_on(work));
}

impl Inbox {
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
