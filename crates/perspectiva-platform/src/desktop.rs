use perspectiva_import::ImportError;
use std::path::{Path, PathBuf};

pub async fn convert(name: &str, project: Vec<u8>) -> Result<Vec<u8>, String> {
    let extension = Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    perspectiva_import::convert(&project, &extension).map_err(|e| match e {
        ImportError::NoBimcraft => {
            "BIMCraft n'est pas installé sur cet ordinateur, et lui seul sait lire ses projets. Exportez plutôt la maquette en .glb depuis BIMCraft".into()
        }
        ImportError::Bimcraft(said) => format!("BIMCraft répond : {said}"),
        e => e.to_string(),
    })
}

fn place() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let folder = if cfg!(windows) {
        var("APPDATA")?
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support")
    } else {
        var("XDG_DATA_HOME").or_else(|| Some(var("HOME")?.join(".local/share")))?
    };
    Some(folder.join("perspectiva").join("last.perspectiva"))
}

pub async fn recall() -> Option<Vec<u8>> {
    std::fs::read(place()?).ok()
}

pub fn keep(project: &[u8]) {
    let write = |to: PathBuf| {
        std::fs::create_dir_all(to.parent()?).ok()?;
        // Written beside, then put in place: a computer that stops meanwhile leaves the former one.
        let next = to.with_extension("next");
        std::fs::write(&next, project).ok()?;
        std::fs::rename(next, to).ok()
    };
    if place().and_then(write).is_none() {
        tracing::error!("the project could not be kept for next time");
    }
}
