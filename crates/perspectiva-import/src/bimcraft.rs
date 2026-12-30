//! BIMCraft projects. They hold parameters, not geometry: a wall is an axis, a type and joins. Only
//! BIMCraft's own engine gives what they look like, so it is asked for it. On a computer that is the
//! BIMCraft installed there, whose version is the one that wrote the file.

use crate::{Camera, ImportError, bimcraft_cameras};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

const PROGRAM: &str = if cfg!(windows) {
    "bimcraft-cli.exe"
} else {
    "bimcraft-cli"
};

/// Where BIMCraft's command line may be: named by hand, beside this program, on the path, or where
/// its installers put it.
fn places() -> impl Iterator<Item = PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let named = var("PERSPECTIVA_BIMCRAFT");
    let beside = std::env::current_exe()
        .ok()
        .and_then(|p| Some(p.parent()?.join(PROGRAM)));
    let path = std::env::var_os("PATH").unwrap_or_default();
    let on_path: Vec<PathBuf> = std::env::split_paths(&path).map(|p| p.join(PROGRAM)).collect();
    let installed = [
        ("LOCALAPPDATA", "Programs/BIMCraft"),
        ("PROGRAMFILES", "BIMCraft"),
        ("USERPROFILE", ".cargo/bin"),
        ("HOME", ".cargo/bin"),
        ("HOME", ".local/bin"),
    ]
    .into_iter()
    .filter_map(move |(root, folder)| Some(var(root)?.join(folder).join(PROGRAM)));
    named.into_iter().chain(beside).chain(on_path).chain(installed)
}

/// A folder for one conversion, gone with it.
struct Workshop(PathBuf);

impl Workshop {
    fn new() -> std::io::Result<Self> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("perspectiva-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        Ok(Self(folder))
    }
}

impl Drop for Workshop {
    fn drop(&mut self) {
        // What stays in a temporary folder does no harm.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(program: &Path, args: &[OsString]) -> std::io::Result<std::process::Output> {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.output()
}

/// What BIMCraft says of a project.
pub struct Converted {
    pub glb: Vec<u8>,
    /// The cameras placed in it.
    pub cameras: Vec<Camera>,
}

/// The shape and the cameras of a project BIMCraft reads: `.bimc` and `.bimcraft`, and also `.ifc` and
/// Revit's `.rvt`. It takes a few seconds: call it away from the interface.
pub fn convert(project: &[u8], extension: &str) -> Result<Converted, ImportError> {
    let program = places().find(|p| p.is_file()).ok_or(ImportError::NoBimcraft)?;
    // It works on a copy: the project itself is never touched.
    let folder = Workshop::new()?;
    let (from, to) = (
        folder.0.join(format!("model.{extension}")),
        folder.0.join("model.glb"),
    );
    std::fs::write(&from, project)?;
    let ask = r#"elements {"category": "view3d", "limit": 500}"#;
    let args = [
        "run".into(),
        from.into(),
        "--cmd".into(),
        ask.into(),
        "--save".into(),
        to.clone().into(),
    ];
    let out = run(&program, &args)?;
    if out.status.success() {
        // An answer a line; the list is the one that has elements.
        let said = String::from_utf8_lossy(&out.stdout);
        let cameras = said
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .find_map(|v| bimcraft_cameras(v).ok());
        return Ok(Converted {
            glb: std::fs::read(to)?,
            cameras: cameras.unwrap_or_default(),
        });
    }
    let said = String::from_utf8_lossy(&out.stderr);
    Err(ImportError::Bimcraft(said.trim().chars().take(400).collect()))
}
