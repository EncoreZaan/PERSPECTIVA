//! The application of an iPad. Its files are the ones the Files app shows: each is given as a copy,
//! read whole at once, and nothing remembers where it was.

use crate::{Event, File, Wake, arrivals};
use perspectiva_import::ImportError;
use perspectiva_project::{
    Adjustment, BIMCRAFT_EXTENSIONS, Program, ProjectError, Reading, project_cameras, sketchcraft_cameras,
    to_glb,
};
use robius_file_picker::FileDialog;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc::Sender;
use std::time::Duration;

pub use crate::memory::{keep, recall};

/// Turns a BIMCraft, IFC or Revit file into a GLB, or says why not.
pub type Reader = fn(Vec<u8>) -> Result<Vec<u8>, String>;

/// BIMCraft's engine, when the application carries it: the crates here do not know it.
static READER: OnceLock<Reader> = OnceLock::new();

/// Gives the engine that reads BIMCraft, IFC and Revit files. The first one given stays.
pub fn set_reader(reader: Reader) {
    let _ = READER.set(reader);
}

pub async fn read_model(file: File, adjustment: Adjustment) -> Result<Reading, ProjectError> {
    let extension = file.extension();
    let (glb, cameras) = if BIMCRAFT_EXTENSIONS.contains(&&*extension) {
        let read = READER.get().ok_or(ImportError::NoBimcraft)?;
        let cameras = project_cameras(&file.bytes);
        let glb = read(file.bytes).map_err(ImportError::Bimcraft)?;
        (glb, Some((Program::Bimcraft, cameras)))
    } else {
        let cameras = match &*extension {
            "sketchcraft" => Some((Program::Sketchcraft, sketchcraft_cameras(&file.bytes)?)),
            _ => None,
        };
        // Files gives the one chosen and none of those beside it.
        (to_glb(&file.bytes, &extension, &|_| None)?, cameras)
    };
    Reading::adjusted(&glb, cameras, adjustment)
}

pub fn load(path: PathBuf) -> Event {
    arrivals::load(&path)
}

/// Lets the person choose a file in the Files app.
pub fn open(kind: &str, extensions: &[&str], sender: Sender<Event>, wake: impl Wake) {
    let (failures, again) = (sender.clone(), wake.clone());
    let shown = FileDialog::new()
        .add_filter(kind, extensions)
        .pick_file(move |chosen| {
            let event = match chosen {
                Ok(file) => file.and_then(|f| f.into_path()).map(|copy| {
                    let event = arrivals::load(&copy);
                    // It was made for us, in a temporary folder: what stays there does no harm.
                    let _ = std::fs::remove_file(copy);
                    event
                }),
                Err(e) => Some(Event::Failed(e.to_string())),
            };
            if let Some(e) = event {
                let _ = sender.send(e);
            }
            wake();
        });
    if let Err(e) = shown {
        let _ = failures.send(Event::Failed(e.to_string()));
        again();
    }
}

/// Lets the person choose where the Files app puts a new file.
pub fn save(name: &str, bytes: Vec<u8>, sender: Sender<Event>, wake: impl Wake) {
    let (failures, again) = (sender.clone(), wake.clone());
    let given = name.to_owned();
    let shown = FileDialog::new()
        .set_file_name(name)
        .save_data(bytes, move |written| {
            let event = match written {
                // The person may have given it another name there.
                Ok(file) => file.map(|f| {
                    let name = f.file_name().map_or(given, ToOwned::to_owned);
                    Event::Saved(name, None)
                }),
                Err(e) => Some(Event::Failed(e.to_string())),
            };
            if let Some(e) = event {
                let _ = sender.send(e);
            }
            wake();
        });
    if let Err(e) = shown {
        let _ = failures.send(Event::Failed(e.to_string()));
        again();
    }
}

/// Opens what other applications give to this one, for as long as it runs.
pub fn follow_arrivals(sender: Sender<Event>, wake: impl Wake) {
    const EACH: Duration = Duration::from_secs(1);
    let Some(folder) = std::env::var_os("HOME").map(|h| Path::new(&h).join("Documents/Inbox")) else {
        return;
    };
    std::thread::spawn(move || {
        loop {
            for event in arrivals::arrived(&folder) {
                if sender.send(event).is_err() {
                    return;
                }
                wake();
            }
            std::thread::sleep(EACH);
        }
    });
}
