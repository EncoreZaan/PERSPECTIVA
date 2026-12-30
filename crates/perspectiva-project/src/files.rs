//! Files of this computer: models with what is beside them, those opened last in the programs they
//! are made with, and which model a project was made from.

use crate::{ProjectError, Reading};
use perspectiva_import::{Adjustment, BIMCRAFT_EXTENSIONS, Program, convert, sketchcraft_cameras, to_glb};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Largest model read, bytes.
const MOST: u64 = 1 << 30;
/// Models listed for each program.
const LISTED: usize = 8;

/// Reads a model file of any kind, with the cameras placed in it. The kinds BIMCraft reads take a few
/// seconds.
pub fn read_model(path: &Path, adjustment: Adjustment) -> Result<Reading, ProjectError> {
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let size = std::fs::metadata(path).map_err(|_| ProjectError::Missing(path.display().to_string()))?;
    if size.len() > MOST {
        return crate::invalid("this file is too large");
    }
    let bytes = std::fs::read(path)?;
    let mut cameras = None;
    let glb = if BIMCRAFT_EXTENSIONS.contains(&extension.as_str()) {
        let read = convert(&bytes, &extension)?;
        cameras = Some((Program::Bimcraft, read.cameras));
        read.glb
    } else {
        if extension == "sketchcraft" {
            cameras = Some((Program::Sketchcraft, sketchcraft_cameras(&bytes)?));
        }
        let beside = |name: &str| {
            // Only a file next to it: a path written in a model leads nowhere else.
            let name = Path::new(name).file_name()?;
            let file = path.with_file_name(name);
            let small = std::fs::metadata(&file).is_ok_and(|m| m.len() < 64 << 20);
            small.then(|| std::fs::read(file).ok()).flatten()
        };
        to_glb(&bytes, &extension, &beside)?
    };
    Reading::adjusted(&glb, cameras, adjustment)
}

/// A model opened lately in the program that makes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Recent {
    pub program: &'static str,
    pub path: PathBuf,
    pub modified: SystemTime,
}

fn variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

/// Where programs keep their settings: the folder that follows the person from one computer to
/// another, and the one that does not.
fn settings() -> [Option<PathBuf>; 2] {
    if cfg!(windows) {
        [variable("APPDATA"), variable("LOCALAPPDATA")]
    } else if cfg!(any(target_os = "macos", target_os = "ios")) {
        let folder = variable("HOME").map(|h| h.join("Library/Application Support"));
        [folder.clone(), folder]
    } else {
        let home = |below: &str| variable("HOME").map(|h| h.join(below));
        [
            variable("XDG_CONFIG_HOME").or_else(|| home(".config")),
            variable("XDG_DATA_HOME").or_else(|| home(".local/share")),
        ]
    }
}

/// Where PERSPECTIVA keeps what it remembers from one time to the next.
pub fn folder() -> Option<PathBuf> {
    let [roaming, local] = settings();
    let place = if cfg!(windows) { roaming } else { local };
    place.map(|p| p.join("perspectiva"))
}

fn listed(program: &'static str, paths: impl Iterator<Item = PathBuf>) -> Vec<Recent> {
    let mut all: Vec<Recent> = Vec::new();
    for path in paths {
        // Those moved or thrown away meanwhile are left out.
        let modified = std::fs::metadata(&path).and_then(|m| m.modified());
        if let Ok(modified) = modified
            && all.iter().all(|r| r.path != path)
        {
            all.push(Recent {
                program,
                path,
                modified,
            });
        }
    }
    all.sort_by_key(|r| std::cmp::Reverse(r.modified));
    all.truncate(LISTED);
    all
}

/// The files BIMCraft lists as opened lately.
fn bimcraft(list: &Path) -> Vec<Recent> {
    #[derive(Deserialize)]
    struct List {
        files: Vec<PathBuf>,
    }
    let text = std::fs::read(list).unwrap_or_default();
    let list = serde_json::from_slice::<List>(&text).map_or(Vec::new(), |l| l.files);
    listed("BIMCraft", list.into_iter())
}

/// The same for SketchCraft, and the model an AI is working on, which it keeps in a file.
fn sketchcraft(list: &Path, live: Option<PathBuf>) -> Vec<Recent> {
    #[derive(Deserialize)]
    struct Entry {
        path: PathBuf,
    }
    let text = std::fs::read(list).unwrap_or_default();
    let list = serde_json::from_slice::<Vec<Entry>>(&text).unwrap_or_default();
    listed("SketchCraft", list.into_iter().map(|e| e.path).chain(live))
}

/// The models opened lately in BIMCraft and SketchCraft, the last changed first.
pub fn recent_models() -> Vec<Recent> {
    let [roaming, local] = settings();
    let home = variable(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let mut all = roaming.map_or(Vec::new(), |p| bimcraft(&p.join("BIMCraft/recent.json")));
    if let Some(p) = local {
        let live = home.map(|h| h.join("Documents/SketchCraft/live.sketchcraft"));
        all.extend(sketchcraft(
            &p.join("com.jasonsutter.sketchcraft/recent-files.json"),
            live,
        ));
    }
    all.sort_by_key(|r| std::cmp::Reverse(r.modified));
    all
}

/// Models of the projects saved here. A project itself says nothing of the folders of a computer:
/// it may be given to someone else.
fn links(folder: &Path) -> BTreeMap<PathBuf, PathBuf> {
    let text = std::fs::read(folder.join("links.json")).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_default()
}

fn remember_in(folder: &Path, project: &Path, model: Option<&Path>) -> Result<(), ProjectError> {
    let mut all = links(folder);
    let same = match model {
        Some(m) => all.insert(project.into(), m.into()).as_deref() == Some(m),
        None => all.remove(project).is_none(),
    };
    if !same {
        std::fs::create_dir_all(folder)?;
        std::fs::write(folder.join("links.json"), serde_json::to_vec_pretty(&all)?)?;
    }
    Ok(())
}

/// Remembers the file the model of a saved project comes from, or that it comes from none.
pub fn remember_link(project: &Path, model: Option<&Path>) -> Result<(), ProjectError> {
    match folder() {
        Some(f) => remember_in(&f, project, model),
        None => Ok(()),
    }
}

/// The file the model of a project comes from, if it was made on this computer and is still there.
pub fn remembered_link(project: &Path) -> Option<PathBuf> {
    links(&folder()?).remove(project).filter(|m| m.is_file())
}

/// Models whose sheets are kept up to date, which the person chose for each.
fn sheets(folder: &Path) -> BTreeSet<PathBuf> {
    let text = std::fs::read(folder.join("sheets.json")).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_default()
}

fn remember_sheets_in(folder: &Path, model: &Path, keep: bool) -> Result<(), ProjectError> {
    let mut all = sheets(folder);
    let changed = if keep {
        all.insert(model.into())
    } else {
        all.remove(model)
    };
    if changed {
        std::fs::create_dir_all(folder)?;
        std::fs::write(folder.join("sheets.json"), serde_json::to_vec_pretty(&all)?)?;
    }
    Ok(())
}

pub(crate) fn remember_sheets(model: &Path, keep: bool) -> Result<(), ProjectError> {
    folder().map_or(Ok(()), |f| remember_sheets_in(&f, model, keep))
}

/// Whether the drawings on the sheets of a model are to be kept up to date.
pub fn keeps_sheets(model: &Path) -> bool {
    folder().is_some_and(|f| sheets(&f).contains(model))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn programs_say_what_was_opened_lately() {
        let folder = std::env::temp_dir().join(format!("perspectiva-recent-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let [a, b, gone] = ["a.bimcraft", "b.sketchcraft", "gone.bimcraft"].map(|n| folder.join(n));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        let list = folder.join("list.json");
        std::fs::write(&list, serde_json::json!({ "files": [gone, a, a] }).to_string()).unwrap();
        let found: Vec<PathBuf> = bimcraft(&list).into_iter().map(|r| r.path).collect();
        assert_eq!(found, std::slice::from_ref(&a));
        std::fs::write(&list, serde_json::json!([{ "path": gone, "at": 5 }]).to_string()).unwrap();
        let found = sketchcraft(&list, Some(b.clone()));
        assert_eq!((found.len(), &found[0].path), (1, &b));
        assert_eq!(found[0].program, "SketchCraft");
        // A list that is not there, or is not one, is empty.
        assert!(bimcraft(&folder.join("none")).is_empty() && bimcraft(&list).is_empty());

        let project = folder.join("p.perspectiva");
        remember_in(&folder, &project, Some(&b)).unwrap();
        assert_eq!(links(&folder).get(&project), Some(&b));
        remember_in(&folder, &project, None).unwrap();
        assert!(links(&folder).is_empty());
        remember_sheets_in(&folder, &b, true).unwrap();
        remember_sheets_in(&folder, &a, true).unwrap();
        remember_sheets_in(&folder, &a, false).unwrap();
        assert_eq!(sheets(&folder), BTreeSet::from([b]));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
