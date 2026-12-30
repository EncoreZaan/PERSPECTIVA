//! Files another application gives to this one: "Copy to PERSPECTIVA" on an iPad puts them in a folder
//! of ours, and says it in a way egui does not hear. They are therefore looked for there.
#![cfg_attr(
    not(target_os = "ios"),
    allow(dead_code, reason = "tried on a computer, used on an iPad")
)]

use crate::{Event, File};
use std::path::Path;

/// What has been put in this folder, oldest first. It is taken out: these are copies made for us.
pub fn arrived(folder: &Path) -> Vec<Event> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        // The system makes it when it first has something to put there.
        return Vec::new();
    };
    let mut found: Vec<_> = entries
        .flatten()
        .filter_map(|e| {
            let about = e.metadata().ok().filter(|m| m.is_file())?;
            Some((about.modified().ok(), e.path()))
        })
        .collect();
    found.sort();
    found
        .into_iter()
        .filter_map(|(_, path)| {
            let event = load(&path);
            // One that could not be taken out would be opened again and again.
            std::fs::remove_file(&path).is_ok().then_some(event)
        })
        .collect()
}

/// A file read whole; nothing remembers where it was.
pub fn load(path: &Path) -> Event {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match std::fs::read(path) {
        Ok(bytes) => Event::Opened(File {
            name: name.into_owned(),
            path: None,
            bytes,
        }),
        Err(e) => Event::Unreadable(name.into_owned(), e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_file_given_is_opened_once() {
        let folder = std::env::temp_dir().join(format!("perspectiva-arrivals-{}", std::process::id()));
        assert!(arrived(&folder).is_empty());
        std::fs::create_dir_all(folder.join("a folder")).unwrap();
        std::fs::write(folder.join("Maison é.glb"), b"glTF").unwrap();
        let events = arrived(&folder);
        let [Event::Opened(file)] = &events[..] else {
            panic!("one file was given");
        };
        assert_eq!((&*file.name, &*file.bytes), ("Maison é.glb", &b"glTF"[..]));
        assert!(file.is_model() && file.path.is_none());
        assert!(arrived(&folder).is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
