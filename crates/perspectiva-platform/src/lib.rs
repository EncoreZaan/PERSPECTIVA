//! What differs between a computer, a browser and the application of an iPad: opening and saving files, reading models, and
//! keeping the project left last. Nothing here blocks the interface;
//! outcomes are collected later from an [`Inbox`].

#[cfg(not(target_arch = "wasm32"))]
mod arrivals;
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
mod desktop;
#[cfg(target_os = "ios")]
mod ipad;
#[cfg(not(target_arch = "wasm32"))]
mod memory;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
use desktop as host;
#[cfg(target_os = "ios")]
use ipad as host;
#[cfg(target_os = "ios")]
pub use ipad::{Reader, set_reader};
#[cfg(target_arch = "wasm32")]
use web as host;

use perspectiva_project::{
    Adjustment, BIMCRAFT_EXTENSIONS, Document, Maquette, Origin, ProjectError, READ_EXTENSIONS, Reading,
};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

/// A file the person chose.
pub struct File {
    pub name: String,
    /// Where it is, on a computer.
    pub path: Option<PathBuf>,
    /// What it holds. Left empty for a model that has a path: it is read from there.
    pub bytes: Vec<u8>,
}

impl File {
    pub fn extension(&self) -> String {
        let end = self.name.rsplit_once('.').map(|n| n.1.to_lowercase());
        end.unwrap_or_default()
    }

    /// Whether it is a model made in another program rather than a project.
    pub fn is_model(&self) -> bool {
        let e = self.extension();
        BIMCRAFT_EXTENSIONS.contains(&&*e) || READ_EXTENSIONS.contains(&&*e)
    }
}

/// A model read, or why it could not be.
pub struct Model {
    pub name: String,
    /// Where it was read, on a computer.
    pub origin: Option<Origin>,
    pub read: Result<Reading, ProjectError>,
}

pub enum Event {
    Opened(File),
    Model(Box<Model>),
    /// A file that could not be read, and why.
    Unreadable(String, String),
    /// The project left last time, if there is one.
    Recalled(Option<Vec<u8>>),
    /// A file made, to be written where the person chooses: its name, its extension, what it holds.
    Made(String, String, Result<Vec<u8>, ProjectError>),
    /// A file written: its name, and where it is on a computer.
    Saved(String, Option<PathBuf>),
    Failed(String),
    /// The models BIMCraft and SketchCraft have open.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    Open(Vec<perspectiva_project::OpenModel>),
    /// What was to be opened live is what is followed already.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    Followed,
    /// What the computer that gave this page does.
    Computer(Computer),
    /// Something done in one of them: what to say of it, or why it was not.
    Done(Result<String, ProjectError>),
}

/// News of the computer whose project a page shows.
pub enum Computer {
    /// Its project as it is now.
    Shows(Box<Document>),
    /// It does not answer for now.
    Silent,
    /// It shows its project no more, or with another code.
    Gone,
    Unreadable(ProjectError),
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

/// Tells the interface to look at its [`Inbox`].
pub trait Wake: Fn() + Clone + Send + 'static {}
impl<F: Fn() + Clone + Send + 'static> Wake for F {}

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
    /// Opens a file whose content `read` gives, one dropped on the page for instance.
    pub fn load(
        &self,
        name: String,
        read: impl Work<Output = Result<Vec<u8>, String>>,
        wake: impl FnOnce() + Send + 'static,
    ) {
        let sender = self.sender.clone();
        run(async move {
            let _ = sender.send(match read.await {
                Ok(bytes) => Event::Opened(File {
                    name,
                    path: None,
                    bytes,
                }),
                Err(why) => Event::Unreadable(name, why),
            });
            wake();
        });
    }

    /// Opens a file of this computer.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_path(&self, path: PathBuf, wake: impl FnOnce() + Send + 'static) {
        let sender = self.sender.clone();
        run(async move {
            let _ = sender.send(host::load(path));
            wake();
        });
    }

    /// Reads a model, away from the interface: it takes seconds.
    pub fn read_model(&self, file: File, adjustment: Adjustment, wake: impl FnOnce() + Send + 'static) {
        let sender = self.sender.clone();
        run(async move {
            // Taken before reading: what is written meanwhile is then seen as new.
            let origin = file.path.clone().map(Origin::file);
            let name = file.name.clone();
            let read = host::read_model(file, adjustment).await;
            let model = Model { name, origin, read };
            let _ = sender.send(Event::Model(Box::new(model)));
            wake();
        });
    }

    /// Reads again, with another unit or upright axis, the file a model came in.
    pub fn adjust(&self, name: String, glb: Vec<u8>, to: Adjustment, wake: impl FnOnce() + Send + 'static) {
        let sender = self.sender.clone();
        run(async move {
            let model = Model {
                name,
                origin: None,
                read: Maquette::adjusted(&glb, to).map(Reading::from),
            };
            let _ = sender.send(Event::Model(Box::new(model)));
            wake();
        });
    }

    /// Does something with BIMCraft or SketchCraft away from the interface, which waits for neither.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    pub fn ask(&self, work: impl FnOnce() -> Event + Send + 'static, wake: impl FnOnce() + Send + 'static) {
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            let _ = sender.send(work());
            wake();
        });
    }

    /// Follows the project of the computer that gave this page, if one did.
    #[cfg(target_arch = "wasm32")]
    pub fn follow_computer(&self, wake: impl Fn() + Send + 'static) -> bool {
        let sender = self.sender.clone();
        let follows = host::given_by_computer();
        if follows {
            run(host::follow_computer(move |news| {
                let _ = sender.send(Event::Computer(news));
                wake();
            }));
        }
        follows
    }

    /// Reads what [`keep`] kept.
    pub fn recall(&self, wake: impl FnOnce() + Send + 'static) {
        let sender = self.sender.clone();
        run(async move {
            let _ = sender.send(Event::Recalled(host::recall().await));
            wake();
        });
    }

    pub fn next(&self) -> Option<Event> {
        self.receiver.try_recv().ok()
    }

    /// Lets the person choose a file with one of these extensions. `wake` is called when done.
    #[cfg(not(target_os = "ios"))]
    pub fn open(&self, kind: &str, extensions: &[&str], wake: impl Wake) {
        let dialog = rfd::AsyncFileDialog::new()
            .add_filter(kind, extensions)
            .pick_file();
        let sender = self.sender.clone();
        run(async move {
            if let Some(file) = dialog.await {
                // The window may be closed by now; then no one is left to tell.
                let _ = sender.send(host::chosen(file).await);
            }
            wake();
        });
    }

    /// Makes a file to be saved, away from the interface: a large drawing takes a while. In a browser
    /// it is made at once, for the download to follow what the person touched.
    pub fn make(
        &self,
        name: String,
        extension: String,
        work: impl FnOnce() -> Result<Vec<u8>, ProjectError> + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) {
        let sender = self.sender.clone();
        let make = move || {
            let _ = sender.send(Event::Made(name, extension, work()));
            wake();
        };
        #[cfg(target_arch = "wasm32")]
        make();
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(make);
    }

    /// Lets the person choose where to write a file: a download, in a browser.
    #[cfg(not(target_os = "ios"))]
    pub fn save(&self, name: &str, extension: &str, bytes: Vec<u8>, wake: impl Wake) {
        let dialog = rfd::AsyncFileDialog::new()
            .set_file_name(name)
            .add_filter(extension, &[extension])
            .save_file();
        let sender = self.sender.clone();
        run(async move {
            if let Some(file) = dialog.await {
                let event = match file.write(&bytes).await {
                    Ok(()) => Event::Saved(file.file_name(), host::path_of(&file)),
                    Err(e) => Event::Failed(e.to_string()),
                };
                let _ = sender.send(event);
            }
            wake();
        });
    }

    /// Lets the person choose a file with one of these extensions. `wake` is called when done.
    #[cfg(target_os = "ios")]
    pub fn open(&self, kind: &str, extensions: &[&str], wake: impl Wake) {
        host::open(kind, extensions, self.sender.clone(), wake);
    }

    /// Lets the person choose where to write a file.
    #[cfg(target_os = "ios")]
    pub fn save(&self, name: &str, _extension: &str, bytes: Vec<u8>, wake: impl Wake) {
        host::save(name, bytes, self.sender.clone(), wake);
    }

    /// Opens what other applications of the iPad give to this one.
    #[cfg(target_os = "ios")]
    pub fn follow_arrivals(&self, wake: impl Wake) {
        host::follow_arrivals(self.sender.clone(), wake);
    }
}

/// Whether this is used with fingers from the start.
pub fn is_touched() -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::is_touched();
    #[cfg(not(target_arch = "wasm32"))]
    cfg!(target_os = "ios")
}

/// Whether only a pen tells how hard it presses. Browsers other than Apple's may tell it for a finger.
pub fn pens_press() -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::pens_press();
    #[cfg(not(target_arch = "wasm32"))]
    true
}

/// Keeps a project for the next time the application starts, instead of the one before.
pub fn keep(project: Vec<u8>) {
    #[cfg(target_arch = "wasm32")]
    run(host::keep(project));
    // Done at once: the application may be closing.
    #[cfg(not(target_arch = "wasm32"))]
    host::keep(&project);
}
