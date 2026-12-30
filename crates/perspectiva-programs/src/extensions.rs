//! The buttons PERSPECTIVA adds to BIMCraft and SketchCraft: a folder of files in the place each keeps
//! for the extensions of others. The files are carried in PERSPECTIVA; their sources are in `integrations/`.

use crate::{LinkError, bridge_file, live_model, variable};
use perspectiva_import::Program;
use std::path::{Path, PathBuf};

/// Our folder among the extensions of each program.
const FOLDER: &str = "perspectiva";

type Files = &'static [(&'static str, &'static [u8])];

const BIMCRAFT: Files = &[
    (
        "plugin.json",
        include_bytes!("../../../integrations/bimcraft/plugin.json"),
    ),
    (
        "perspectiva.wasm",
        include_bytes!("../../../integrations/bimcraft/perspectiva.wasm"),
    ),
];

const SKETCHCRAFT: Files = &[
    (
        "plugin.json",
        include_bytes!("../../../integrations/sketchcraft/plugin.json"),
    ),
    (
        "main.js",
        include_bytes!("../../../integrations/sketchcraft/main.js"),
    ),
];

/// Where each program keeps its extensions; none for one that is not on this computer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folders {
    pub bimcraft: Option<PathBuf>,
    pub sketchcraft: Option<PathBuf>,
}

impl Folders {
    /// Those of the person using this computer.
    pub fn of_this_computer() -> Self {
        // A program that was never opened has not made its own folder yet.
        let beside = |file: Option<PathBuf>, name: &str| {
            let folder = file?.parent()?.to_owned();
            folder.is_dir().then(|| folder.join(name))
        };
        Self {
            bimcraft: variable("BIMCRAFT_PLUGINS").or_else(|| beside(bridge_file(), "plugins")),
            sketchcraft: beside(live_model(), "Plugins"),
        }
    }

    /// The extension for a program, when that program is there.
    pub fn extension(&self, program: Program) -> Option<Extension> {
        let (folder, files) = match program {
            Program::Bimcraft => (&self.bimcraft, BIMCRAFT),
            Program::Sketchcraft => (&self.sketchcraft, SKETCHCRAFT),
        };
        Some(Extension {
            program,
            folder: folder.as_ref()?.join(FOLDER),
            files,
        })
    }

    pub fn extensions(&self) -> Vec<Extension> {
        Program::ALL
            .into_iter()
            .filter_map(|p| self.extension(p))
            .collect()
    }
}

/// Our extension of one program, installed or not.
#[derive(Clone, Debug)]
pub struct Extension {
    pub program: Program,
    folder: PathBuf,
    files: Files,
}

impl Extension {
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn installed(&self) -> bool {
        self.folder.join("plugin.json").is_file()
    }

    /// Whether what is installed is what this PERSPECTIVA carries.
    pub fn current(&self) -> bool {
        let same =
            |(name, bytes): &(&str, &[u8])| std::fs::read(self.folder.join(name)).is_ok_and(|b| b == *bytes);
        self.files.iter().all(same)
    }

    /// Puts the files in place. The program finds them when it next starts, or reads its extensions.
    pub fn install(&self) -> Result<(), LinkError> {
        std::fs::create_dir_all(&self.folder)?;
        // The manifest is written last: a program looking meanwhile finds nothing half made.
        for (name, bytes) in self.files.iter().rev() {
            std::fs::write(self.folder.join(name), bytes)?;
        }
        Ok(())
    }

    /// Takes the files away: only ours, and the folder once nothing else is in it.
    pub fn remove(&self) -> Result<(), LinkError> {
        for (name, _) in self.files {
            match std::fs::remove_file(self.folder.join(name)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        // Refused while something of someone else is there, which is right.
        let _ = std::fs::remove_dir(&self.folder);
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn extensions_come_and_go_and_leave_the_rest() {
        let folder = std::env::temp_dir().join(format!("perspectiva-extensions-{}", std::process::id()));
        let folders = Folders {
            bimcraft: Some(folder.join("plugins")),
            sketchcraft: None,
        };
        // A program that is not there gets nothing.
        let all = folders.extensions();
        assert_eq!(
            all.iter().map(|e| e.program).collect::<Vec<_>>(),
            [Program::Bimcraft]
        );
        let e = &all[0];
        assert!(!e.installed() && !e.current());
        e.remove().unwrap();
        e.install().unwrap();
        assert!(e.installed() && e.current());
        // One of a former version is told from this one, and renewed.
        std::fs::write(e.folder().join("plugin.json"), "{}").unwrap();
        assert!(e.installed() && !e.current());
        e.install().unwrap();
        assert!(e.current());
        std::fs::write(e.folder().join("notes.txt"), "à moi").unwrap();
        e.remove().unwrap();
        assert!(!e.installed() && e.folder().join("notes.txt").is_file());
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Each program refuses an extension whose list of files does not say what it wants.
    #[test]
    fn manifests_are_of_this_version() {
        for files in [BIMCRAFT, SKETCHCRAFT] {
            let manifest: serde_json::Value = serde_json::from_slice(files[0].1).unwrap();
            assert_eq!(files[0].0, "plugin.json");
            assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
            assert_eq!(manifest["name"], "PERSPECTIVA");
        }
        assert!(BIMCRAFT[1].1.starts_with(b"\0asm"));
        // SketchCraft keeps the notebook of an extension under the name of its folder.
        let script = std::str::from_utf8(SKETCHCRAFT[1].1).unwrap();
        assert!(script.contains(&format!("BOOK = \"{FOLDER}\"")));
    }
}
