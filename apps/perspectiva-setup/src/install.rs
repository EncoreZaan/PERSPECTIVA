//! What is put on the computer, and how it is taken away. Everything is in the person's own folders
//! and in their part of the registry; what PERSPECTIVA did not put there is never touched.

use crate::shortcut::Shortcut;
use std::io::{Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const APP: &str = "perspectiva-desktop.exe";
const REMOVER: &str = "desinstaller.exe";
/// Names of the files installed, for them alone to be removed.
const LIST: &str = "fichiers.txt";
const PROJECT_KIND: &str = "PERSPECTIVA.Projet";
const MODEL_KIND: &str = "PERSPECTIVA.Maquette";
/// Models offered to be opened with PERSPECTIVA. The programs they belong to keep them.
const MODELS: [&str; 8] = [
    "bimcraft",
    "bimc",
    "sketchcraft",
    "skp",
    "obj",
    "glb",
    "ifc",
    "rvt",
];

#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    #[error("{0} ne peut pas être écrit : {1}")]
    File(PathBuf, std::io::Error),
    #[error("le registre de Windows refuse : {0}")]
    Registry(std::io::Error),
    #[error("ce programme d'installation est incomplet : téléchargez-le à nouveau ({0})")]
    Payload(#[from] zip::result::ZipError),
    #[error("ce programme d'installation est incomplet : téléchargez-le à nouveau")]
    Empty,
    #[error("ce programme ne peut pas se lire lui-même : {0}")]
    Own(std::io::Error),
    #[error("Windows ne dit pas où est votre dossier {0}")]
    Folder(&'static str),
}

type Outcome<T = ()> = Result<T, SetupError>;

/// Where things go.
pub struct Places {
    pub programs: PathBuf,
    pub menu: PathBuf,
    pub desktop: PathBuf,
    /// Key of the registry everything is under: `Software`, but in tests.
    pub registry: String,
}

/// A folder of the person, as Windows says it: it may have been moved, to OneDrive for instance.
fn known(name: &str, usual: &str) -> Option<PathBuf> {
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders");
    let said: Option<String> = key.ok().and_then(|k| k.get_value(name).ok());
    let mut path = said.unwrap_or_else(|| usual.into());
    for v in ["USERPROFILE", "APPDATA", "LOCALAPPDATA"] {
        if let Ok(value) = std::env::var(v) {
            path = path.replace(&format!("%{v}%"), &value);
        }
    }
    Some(PathBuf::from(path)).filter(|p| p.is_absolute() && !p.to_string_lossy().contains('%'))
}

impl Places {
    pub fn of_the_person() -> Outcome<Self> {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let menu = r"%APPDATA%\Microsoft\Windows\Start Menu\Programs";
        Ok(Self {
            programs: local
                .ok_or(SetupError::Folder("AppData"))?
                .join(r"Programs\PERSPECTIVA"),
            menu: known("Programs", menu).ok_or(SetupError::Folder("Menu Démarrer"))?,
            desktop: known("Desktop", r"%USERPROFILE%\Desktop").ok_or(SetupError::Folder("Bureau"))?,
            registry: "Software".into(),
        })
    }

    pub fn app(&self) -> PathBuf {
        self.programs.join(APP)
    }

    fn uninstall_key(&self) -> String {
        format!(
            r"{}\Microsoft\Windows\CurrentVersion\Uninstall\PERSPECTIVA",
            self.registry
        )
    }

    fn classes(&self) -> String {
        format!(r"{}\Classes", self.registry)
    }

    /// The version installed, if there is one.
    pub fn installed(&self) -> Option<String> {
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(self.uninstall_key());
        key.ok()?.get_value("DisplayVersion").ok()
    }

    fn shortcuts(&self) -> [PathBuf; 3] {
        [
            self.menu.join("PERSPECTIVA.lnk"),
            self.menu.join("PERSPECTIVA avec une IA.lnk"),
            self.desktop.join("PERSPECTIVA.lnk"),
        ]
    }
}

fn write(path: &Path, bytes: &[u8]) -> Outcome {
    std::fs::write(path, bytes).map_err(|e| SetupError::File(path.into(), e))
}

/// Names a program that runs is given when another takes its place: several versions may still run.
fn asides(path: &Path) -> impl Iterator<Item = PathBuf> {
    (0..100).map(|i| path.with_extension(format!("ancien{i}")))
}

/// Puts a program in place, even over one that is running: Windows lets it be renamed, not replaced.
fn replace(path: &Path, bytes: &[u8]) -> Outcome {
    // Left by the installations before, if they still ran then.
    for a in asides(path).filter(|a| a.exists()) {
        let _ = std::fs::remove_file(a);
    }
    let aside = asides(path).find(|a| !a.exists()).unwrap_or_default();
    if path.exists() {
        std::fs::rename(path, &aside).map_err(|e| SetupError::File(path.into(), e))?;
    }
    if let Err(e) = write(path, bytes) {
        let _ = std::fs::rename(&aside, path);
        return Err(e);
    }
    let _ = std::fs::remove_file(&aside);
    Ok(())
}

fn key(path: &str, values: &[(&str, &str)]) -> Outcome {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(path)
        .map_err(SetupError::Registry)?;
    for (name, value) in values {
        key.set_value(name, value).map_err(SetupError::Registry)?;
    }
    Ok(())
}

/// Where the archive put after a program begins: the program alone is what is before it.
fn program_length<R: Read + Seek>(archive: &mut ZipArchive<R>) -> Outcome<u64> {
    let mut least = None;
    for i in 0..archive.len() {
        let start = archive.by_index_raw(i)?.header_start();
        least = Some(least.map_or(start, |l: u64| l.min(start)));
    }
    least.ok_or(SetupError::Empty)
}

/// Makes the installer: this program, followed by an archive of the files to install.
pub fn pack(own: &[u8], files: &[(String, Vec<u8>)]) -> Outcome<Vec<u8>> {
    let mut whole = Cursor::new(own.to_vec());
    whole.set_position(own.len() as u64);
    let mut zip = ZipWriter::new(whole);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in files {
        zip.start_file(name.as_str(), options)?;
        zip.write_all(bytes).map_err(SetupError::Own)?;
    }
    Ok(zip.finish()?.into_inner())
}

/// Installs what `own`, the bytes of the installer, holds.
pub fn install(own: &[u8], to: &Places, desktop: bool) -> Outcome {
    let mut archive = ZipArchive::new(Cursor::new(own))?;
    let length = usize::try_from(program_length(&mut archive)?).unwrap_or(own.len());
    std::fs::create_dir_all(&to.programs).map_err(|e| SetupError::File(to.programs.clone(), e))?;
    let mut names = vec![REMOVER.to_owned(), LIST.to_owned()];
    let mut size = length;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i)?;
        // Plain names only: nothing is written elsewhere.
        let name = file.name()?.into_owned();
        if name.contains(['/', '\\', ':']) || name.contains("..") {
            return Err(SetupError::Empty);
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(SetupError::Own)?;
        size += bytes.len();
        replace(&to.programs.join(&name), &bytes)?;
        names.push(name);
    }
    replace(&to.programs.join(REMOVER), own.get(..length).unwrap_or(own))?;
    write(&to.programs.join(LIST), names.join("\r\n").as_bytes())?;

    let app = to.app();
    let [menu, with_ai, on_desktop] = to.shortcuts();
    std::fs::create_dir_all(&to.menu).map_err(|e| SetupError::File(to.menu.clone(), e))?;
    let plain = Shortcut {
        target: &app,
        arguments: "",
        about: "Dessins de perspective exacts à partir d'une maquette",
    };
    write(&menu, &plain.bytes())?;
    let ai = Shortcut {
        arguments: "--mcp",
        about: "PERSPECTIVA, où une IA peut travailler avec vous",
        ..plain
    };
    write(&with_ai, &ai.bytes())?;
    if desktop {
        write(&on_desktop, &plain.bytes())?;
    }
    register(to, &app, size)
}

fn register(to: &Places, app: &Path, size: usize) -> Outcome {
    let app = app.to_string_lossy();
    let remover = to.programs.join(REMOVER);
    let remover = remover.to_string_lossy();
    let (icon, open) = (format!("{app},0"), format!("\"{app}\" \"%1\""));
    let uninstall = to.uninstall_key();
    key(
        &uninstall,
        &[
            ("DisplayName", "PERSPECTIVA"),
            ("DisplayVersion", VERSION),
            ("Publisher", "PERSPECTIVA"),
            ("DisplayIcon", &icon),
            ("InstallLocation", &to.programs.to_string_lossy()),
            ("UninstallString", &format!("\"{remover}\" /uninstall")),
            ("QuietUninstallString", &format!("\"{remover}\" /uninstall /S")),
            ("URLInfoAbout", "https://github.com/EncoreZaan/PERSPECTIVA"),
        ],
    )?;
    let numbers = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(&uninstall, KEY_WRITE)
        .map_err(SetupError::Registry)?;
    let kilobytes = u32::try_from(size / 1024).unwrap_or(u32::MAX);
    for (name, v) in [("NoModify", 1u32), ("NoRepair", 1), ("EstimatedSize", kilobytes)] {
        numbers.set_value(name, &v).map_err(SetupError::Registry)?;
    }

    let classes = to.classes();
    for (kind, about) in [
        (PROJECT_KIND, "Projet PERSPECTIVA"),
        (MODEL_KIND, "Maquette à dessiner en perspective"),
    ] {
        key(&format!(r"{classes}\{kind}"), &[("", about)])?;
        key(&format!(r"{classes}\{kind}\DefaultIcon"), &[("", &icon)])?;
        key(&format!(r"{classes}\{kind}\shell\open\command"), &[("", &open)])?;
    }
    // Its own files open with it. For models it is one more choice in "Open with".
    key(&format!(r"{classes}\.perspectiva"), &[("", PROJECT_KIND)])?;
    let own = format!(r"{classes}\Applications\{APP}");
    key(&own, &[("FriendlyAppName", "PERSPECTIVA")])?;
    key(&format!(r"{own}\shell\open\command"), &[("", &open)])?;
    for e in MODELS {
        key(&format!(r"{own}\SupportedTypes"), &[(&format!(".{e}"), "")])?;
        key(&format!(r"{classes}\.{e}\OpenWithProgids"), &[(MODEL_KIND, "")])?;
    }
    Ok(())
}

/// Takes away what [`install`] put, and nothing else: neither the projects nor what is remembered from
/// one time to the next.
pub fn uninstall(from: &Places) -> Outcome {
    // Our buttons in BIMCraft and SketchCraft go with it; a program already gone has none to remove.
    let _ = std::process::Command::new(from.app())
        .args(["--extensions", "remove"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    for s in from.shortcuts() {
        let _ = std::fs::remove_file(s);
    }
    let registry = RegKey::predef(HKEY_CURRENT_USER);
    let classes = from.classes();
    for e in MODELS {
        let list = registry.open_subkey_with_flags(format!(r"{classes}\.{e}\OpenWithProgids"), KEY_WRITE);
        if let Ok(list) = list {
            let _ = list.delete_value(MODEL_KIND);
        }
    }
    let dot = format!(r"{classes}\.perspectiva");
    let ours = registry
        .open_subkey_with_flags(&dot, KEY_READ)
        .and_then(|k| k.get_value::<String, _>(""))
        .is_ok_and(|v| v == PROJECT_KIND);
    let own = [
        from.uninstall_key(),
        format!(r"{classes}\{PROJECT_KIND}"),
        format!(r"{classes}\{MODEL_KIND}"),
        format!(r"{classes}\Applications\{APP}"),
    ];
    for k in own.into_iter().chain(ours.then_some(dot)) {
        // Gone already is as good.
        let _ = registry.delete_subkey_all(k);
    }

    let list = std::fs::read_to_string(from.programs.join(LIST)).unwrap_or_default();
    let mut last = Ok(());
    for name in list.lines().filter(|n| !n.contains(['/', '\\', ':'])) {
        let path = from.programs.join(name);
        let all = asides(&path).enumerate().map(|(i, a)| (a, i + 1));
        for (path, i) in all.chain([(path.clone(), 0)]).filter(|(p, _)| p.exists()) {
            if std::fs::remove_file(&path).is_ok() {
                continue;
            }
            // The program doing this, or one that runs: it leaves the folder, and Windows cleans the
            // temporary one.
            let away = std::env::temp_dir().join(format!("perspectiva-{}-{i}-{name}", std::process::id()));
            if let Err(e) = std::fs::rename(&path, away) {
                last = Err(SetupError::File(path, e));
            }
        }
    }
    // Only when empty: something the person put there stays.
    let _ = std::fs::remove_dir(&from.programs);
    last
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn it_installs_updates_and_leaves_no_trace() {
        let root = std::env::temp_dir().join(format!("Perspectiva été {}", std::process::id()));
        let to = Places {
            programs: root.join("Programs"),
            menu: root.join("Menu"),
            desktop: root.join("Bureau"),
            registry: format!(r"Software\PERSPECTIVA-test-{}", std::process::id()),
        };
        std::fs::create_dir_all(&to.desktop).unwrap();
        // A real program, that can be left running.
        let system = std::env::var("SystemRoot").unwrap();
        let program = std::fs::read(format!(r"{system}\System32\PING.EXE")).unwrap();
        let files = |text: &str| {
            vec![
                (APP.to_owned(), program.clone()),
                ("lisez.txt".to_owned(), text.into()),
            ]
        };
        let own = b"MZ the installer itself";
        assert!(install(own, &to, true).is_err(), "nothing to install");
        assert!(!to.programs.exists());

        let whole = pack(own, &files("un")).unwrap();
        assert!(whole.starts_with(own));
        install(&whole, &to, true).unwrap();
        assert_eq!(to.installed().as_deref(), Some(VERSION));
        assert_eq!(std::fs::read(to.app()).unwrap(), program);
        assert_eq!(
            std::fs::read(to.programs.join(REMOVER)).unwrap(),
            own,
            "without the archive"
        );

        // Windows itself reads the shortcuts, an accent in their path included.
        let ask = |lnk: &Path| {
            let script = "$s=(New-Object -ComObject WScript.Shell).CreateShortcut($env:LNK);[Console]::OutputEncoding=[Text.Encoding]::UTF8;$s.TargetPath;$s.Arguments;$s.WorkingDirectory";
            let out = Command::new("powershell")
                .args(["-NoProfile", "-Command", script])
                .env("LNK", lnk)
                .output()
                .unwrap();
            String::from_utf8(out.stdout).unwrap().replace('\r', "")
        };
        let [menu, ai, desktop] = to.shortcuts();
        let (app, folder) = (to.app(), to.programs.clone());
        assert_eq!(ask(&menu), format!("{}\n\n{}\n", app.display(), folder.display()));
        assert_eq!(
            ask(&ai),
            format!("{}\n--mcp\n{}\n", app.display(), folder.display())
        );
        assert!(desktop.exists());

        // Twice again, over programs that run, without the shortcut of the desktop.
        let run = || {
            let mut c = Command::new(to.app());
            c.args(["-n", "60", "127.0.0.1"])
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        };
        let mut running = vec![run()];
        install(&pack(own, &files("deux")).unwrap(), &to, false).unwrap();
        running.push(run());
        install(&pack(own, &files("trois")).unwrap(), &to, false).unwrap();
        running.push(run());
        assert_eq!(std::fs::read(to.programs.join("lisez.txt")).unwrap(), b"trois");

        // What the person put there stays, and so does the choice of another program.
        std::fs::write(to.programs.join("mes notes.txt"), "à moi").unwrap();
        let skp = format!(r"{}\.skp\OpenWithProgids", to.classes());
        key(&skp, &[("SketchUp.Document", "")]).unwrap();
        uninstall(&to).unwrap();
        assert!(to.installed().is_none());
        let left: Vec<_> = std::fs::read_dir(&to.programs)
            .unwrap()
            .map(|f| f.unwrap().file_name())
            .collect();
        assert_eq!(left, ["mes notes.txt"]);
        for mut r in running {
            assert!(r.try_wait().unwrap().is_none(), "it was left running");
            r.kill().unwrap();
            r.wait().unwrap();
        }
        for f in std::fs::read_dir(std::env::temp_dir()).unwrap().flatten() {
            let ours = format!("perspectiva-{}-", std::process::id());
            if f.file_name().to_string_lossy().starts_with(&ours) {
                std::fs::remove_file(f.path()).unwrap();
            }
        }
        assert!(to.shortcuts().iter().all(|s| !s.exists()));
        let registry = RegKey::predef(HKEY_CURRENT_USER);
        let kept: Vec<String> = registry
            .open_subkey(&skp)
            .unwrap()
            .enum_values()
            .map(|v| v.unwrap().0)
            .collect();
        assert_eq!(kept, ["SketchUp.Document"]);
        registry.delete_subkey_all(&to.registry).unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }
}
