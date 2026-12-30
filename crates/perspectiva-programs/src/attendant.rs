//! Opens PERSPECTIVA when one of our buttons in BIMCraft or SketchCraft asks for a drawing while it is
//! closed: an extension may not start a program itself. The same program does it, without a window,
//! started with the computer if the person ticked it. It only reads, and rests while a window is
//! open, which answers by itself.

use crate::{LinkError, Sketch, Window, live_model};
use perspectiva_import::Program;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Between two questions to a window of BIMCraft, which is kept busy a small part of the time at most.
const ASK: Duration = Duration::from_secs(2);
const SHARE: u32 = 20;
/// A window slow to answer was busy with something else, a project being opened for instance.
const LONGEST: Duration = Duration::from_secs(5);
/// A request older than this was left there: nobody waits for it any more.
const FRESH: Duration = Duration::from_secs(60);

fn lock_file(folder: &Path, name: &str) -> Result<File, LinkError> {
    std::fs::create_dir_all(folder)?;
    Ok(File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join(name))?)
}

/// Says that a window of PERSPECTIVA is open, for as long as what it gives is kept. The system takes it
/// back from a program that ends badly.
pub fn be_present(folder: &Path) -> Result<File, LinkError> {
    let file = lock_file(folder, "window.lock")?;
    // Several windows may be open: it is shared between them.
    file.lock_shared()?;
    Ok(file)
}

/// Whether a window of PERSPECTIVA is open.
pub fn is_present(folder: &Path) -> bool {
    let taken = |f: File| matches!(f.try_lock(), Err(TryLockError::WouldBlock));
    lock_file(folder, "window.lock").is_ok_and(taken)
}

/// The right to be the attendant, which one program has at a time; none while another has it.
pub fn be_attendant(folder: &Path) -> Result<Option<File>, LinkError> {
    let file = lock_file(folder, "attendant.lock")?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e.into()),
    }
}

/// Looks for the drawings asked for.
pub struct Attendant {
    bridge: Option<PathBuf>,
    sketch: Option<PathBuf>,
    window: Option<Window>,
    /// The project the window had, in which state, and the notes there already.
    project: Option<(String, Option<PathBuf>)>,
    mark: Option<u64>,
    notes: Vec<String>,
    ask: Instant,
    /// The state of SketchCraft's file at the last look, and the one read.
    last: Option<(SystemTime, u64)>,
    read: Option<(SystemTime, u64)>,
    /// When the last request answered was made: only a later one counts.
    since: SystemTime,
}

impl Attendant {
    pub fn new(bridge: Option<PathBuf>, sketch: Option<PathBuf>) -> Self {
        Self {
            bridge,
            sketch,
            window: None,
            project: None,
            mark: None,
            notes: Vec::new(),
            ask: Instant::now(),
            last: None,
            read: None,
            since: SystemTime::now(),
        }
    }

    pub fn of_this_computer() -> Self {
        Self::new(crate::bridge_file(), live_model())
    }

    /// While PERSPECTIVA is open: it answers what is asked meanwhile.
    pub fn rest(&mut self) {
        (self.window, self.project, self.mark) = (None, None, None);
        self.since = SystemTime::now();
    }

    /// The program where a drawing was asked for since the last look. Each request is told once: one
    /// that cannot be drawn does not open PERSPECTIVA again and again.
    pub fn look(&mut self) -> Option<Program> {
        if self.sketch_asks() {
            return Some(Program::Sketchcraft);
        }
        let now = Instant::now();
        if now < self.ask {
            return None;
        }
        let asks = self.building_asks();
        if asks.is_err() {
            // Closed, or not listening: looked for again later.
            self.window = None;
        }
        self.ask = Instant::now() + (now.elapsed() * SHARE).clamp(ASK, LONGEST);
        asks.unwrap_or(false).then_some(Program::Bimcraft)
    }

    fn building_asks(&mut self) -> Result<bool, LinkError> {
        if self.window.is_none() {
            let bridge = self.bridge.as_ref().ok_or(LinkError::NoWindow)?;
            self.window = Some(Window::connect(bridge)?);
        }
        let window = self.window.as_mut().ok_or(LinkError::NoWindow)?;
        let state = window.state()?;
        if self.mark == Some(state.mark) && !state.blind {
            return Ok(false);
        }
        let notes: Vec<String> = window.waiting()?.into_iter().map(|w| w.note).collect();
        self.mark = Some(state.mark);
        let project = Some((state.name, state.path));
        // What a project already had when it was opened was asked for another day.
        let known = self.project == project;
        let new = known && notes.iter().any(|n| !self.notes.contains(n));
        (self.project, self.notes) = (project, notes);
        Ok(new)
    }

    fn sketch_asks(&mut self) -> bool {
        let Some(path) = &self.sketch else { return false };
        let stamp = std::fs::metadata(path)
            .ok()
            .and_then(|m| Some((m.modified().ok()?, m.len())));
        // One that has just changed may still be being written.
        let steady = stamp.is_some() && std::mem::replace(&mut self.last, stamp) == stamp;
        if !steady || self.read == stamp {
            return false;
        }
        self.read = stamp;
        // Not read at all when it was left as it is for a while.
        let recent = |t: SystemTime| t.elapsed().is_ok_and(|e| e < FRESH);
        if stamp.is_none_or(|(modified, _)| !recent(modified) && modified < SystemTime::now()) {
            return false;
        }
        let at = std::fs::read(path).ok().and_then(|b| Sketch::asked_at(&b));
        let Some(at) = at.filter(|a| *a > self.since && recent(*a)) else {
            return false;
        };
        self.since = at;
        true
    }
}

/// Whether PERSPECTIVA is started with the computer to attend to the buttons.
#[cfg(windows)]
#[derive(Clone, Debug)]
pub struct Startup {
    /// Key of the registry holding what Windows starts for the person: another one in tests.
    key: String,
    program: PathBuf,
}

#[cfg(windows)]
impl Startup {
    const NAME: &str = "PERSPECTIVA";

    /// None where the application is not beside the program that asks.
    pub fn of_this_computer() -> Option<Self> {
        let own = std::env::current_exe().ok()?;
        let program = own.with_file_name("perspectiva-desktop.exe");
        program.is_file().then(|| Self {
            key: r"Software\Microsoft\Windows\CurrentVersion\Run".into(),
            program,
        })
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    fn command(&self) -> String {
        format!("\"{}\" --attendant", self.program.display())
    }

    /// Whether it is this very program that Windows starts.
    pub fn enabled(&self) -> bool {
        let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(&self.key);
        let said = key.and_then(|k| k.get_value::<String, _>(Self::NAME));
        said.is_ok_and(|s| s == self.command())
    }

    /// Has it started with the computer, and starts it now.
    pub fn enable(&self) -> Result<(), LinkError> {
        self.write()?;
        crate::quiet(&self.program)
            .arg("--attendant")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        Ok(())
    }

    fn write(&self) -> Result<(), LinkError> {
        let root = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let (key, _) = root.create_subkey(&self.key)?;
        Ok(key.set_value(Self::NAME, &self.command())?)
    }

    /// No more. The one that runs sees it and ends. That of another copy of PERSPECTIVA is left.
    pub fn disable(&self) -> Result<(), LinkError> {
        if !self.enabled() {
            return Ok(());
        }
        let root = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let key = root.open_subkey_with_flags(&self.key, winreg::enums::KEY_WRITE)?;
        Ok(key.delete_value(Self::NAME)?)
    }
}

/// Only Windows has it so far: elsewhere there is no installed PERSPECTIVA to start.
#[cfg(not(windows))]
#[derive(Clone, Debug)]
pub struct Startup(std::convert::Infallible);

#[cfg(not(windows))]
impl Startup {
    pub fn of_this_computer() -> Option<Self> {
        None
    }

    pub fn program(&self) -> &Path {
        match self.0 {}
    }

    pub fn enabled(&self) -> bool {
        match self.0 {}
    }

    pub fn enable(&self) -> Result<(), LinkError> {
        match self.0 {}
    }

    pub fn disable(&self) -> Result<(), LinkError> {
        match self.0 {}
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    fn place(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("perspectiva-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn windows_and_attendants_know_of_each_other() {
        let folder = place("presence");
        assert!(!is_present(&folder));
        let (one, two) = (be_present(&folder).unwrap(), be_present(&folder).unwrap());
        assert!(is_present(&folder));
        drop(one);
        assert!(is_present(&folder), "the second is still open");
        drop(two);
        assert!(!is_present(&folder));

        let first = be_attendant(&folder).unwrap();
        assert!(first.is_some() && be_attendant(&folder).unwrap().is_none());
        drop(first);
        assert!(be_attendant(&folder).unwrap().is_some());
        std::fs::remove_dir_all(folder).unwrap();
    }

    fn milliseconds(ago: u64) -> u64 {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap();
        u64::try_from(now.as_millis()).unwrap() - ago
    }

    #[test]
    fn a_scene_asked_for_is_told_once() {
        let folder = place("asked");
        let file = folder.join("live.sketchcraft");
        let write = |scenes: &[&str], at: u64| {
            let notes = json!({ "ask": scenes, "asked_at": at }).to_string();
            let model = json!({ "plugin_data": { "perspectiva": notes } });
            std::fs::write(&file, model.to_string()).unwrap();
        };
        // Left there by the last time SketchCraft was open.
        write(&["Salon"], milliseconds(3_600_000));
        let mut a = Attendant::new(None, Some(file.clone()));
        let mut looks = || [a.look(), a.look(), a.look()];
        assert_eq!(looks(), [None; 3]);

        std::thread::sleep(Duration::from_millis(5));
        write(&["Salon", "Chambre"], milliseconds(0));
        // Seen steady at the second look, and not told again.
        assert_eq!(looks(), [None, Some(Program::Sketchcraft), None]);
        // Another change of the model, the request still there.
        let at = milliseconds(0);
        write(&["Salon", "Chambre", "x"], at - 1000);
        assert_eq!(looks(), [None; 3]);
        // Answered: nothing is asked for any more.
        write(&[], milliseconds(0));
        assert_eq!(looks(), [None; 3]);

        // Asked while a window was open, which has seen to it.
        std::thread::sleep(Duration::from_millis(5));
        write(&["Salon"], milliseconds(0));
        std::thread::sleep(Duration::from_millis(5));
        a.rest();
        assert_eq!([a.look(), a.look(), a.look()], [None; 3]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_sheet_that_waits_is_told_once_and_only_when_new() {
        let folder = place("waits");
        let bridge = folder.join("bridge.json");
        let mut a = Attendant::new(Some(bridge.clone()), None);
        // Without the delay between two questions.
        let mut look = || {
            a.ask = Instant::now();
            a.look()
        };
        assert_eq!(look(), None, "BIMCraft is closed");

        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let entry = json!({ "port": door.local_addr().unwrap().port(), "token": "t" });
        std::fs::write(&bridge, entry.to_string()).unwrap();
        // Name of the project, its history, the notes on its sheets.
        type Desk = (&'static str, Vec<&'static str>, Vec<&'static str>);
        let desk: Arc<Mutex<Desk>> = Arc::new(Mutex::new(("Maison", vec![], vec!["old"])));
        let shared = desk.clone();
        std::thread::spawn(move || {
            for mut stream in door.incoming().map_while(Result::ok) {
                let lines = BufReader::new(stream.try_clone().unwrap()).lines();
                for line in lines.map_while(Result::ok) {
                    let asked: Value = serde_json::from_str(&line).unwrap();
                    let (name, history, notes) = shared.lock().unwrap().clone();
                    let said = match asked["command"].as_str() {
                        Some("inspect") => json!({ "name": name, "path": null, "history": history }),
                        Some("elements") => {
                            let one = |n: &&str| json!({ "guid": n, "view": "s", "text": format!("En attente de PERSPECTIVA : {n}") });
                            json!({ "elements": notes.iter().map(one).collect::<Vec<_>>() })
                        }
                        None => json!({ "app": "bimcraft", "read_only": false }),
                        other => panic!("{other:?} would change something"),
                    };
                    writeln!(stream, "{}", json!({ "ok": said })).unwrap();
                }
            }
        });
        assert_eq!(look(), None, "it waited before the project was opened");
        let act = |what, notes: &[&'static str]| {
            let mut d = desk.lock().unwrap();
            d.1.push(what);
            d.2 = notes.to_vec();
        };
        act("Wall", &["old"]);
        assert_eq!(look(), None);
        act("Sheet", &["old", "new"]);
        assert_eq!((look(), look()), (Some(Program::Bimcraft), None));
        act("Wall", &["old", "new"]);
        assert_eq!(look(), None, "it was told already");
        *desk.lock().unwrap() = ("Atelier", vec!["Open"], vec!["other"]);
        assert_eq!(
            look(),
            None,
            "another project, with a request of its own from before"
        );
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn windows_starts_it_or_not() {
        let root = format!(r"Software\PERSPECTIVA-test-attendant-{}", std::process::id());
        let of = |program: &str| Startup {
            key: format!(r"{root}\Run"),
            program: program.into(),
        };
        let (own, other) = (of(r"C:\Été\perspectiva-desktop.exe"), of(r"D:\p.exe"));
        assert!(!own.enabled());
        own.disable().unwrap();
        own.write().unwrap();
        assert!(own.enabled() && !other.enabled());
        // Asked of the registry by Windows' own tool.
        let said = std::process::Command::new("reg")
            .args(["query", &format!(r"HKCU\{root}\Run"), "/v", "PERSPECTIVA"])
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&said.stdout).contains(r#"\perspectiva-desktop.exe" --attendant"#));
        other.disable().unwrap();
        assert!(own.enabled(), "one copy does not undo what another did");
        own.disable().unwrap();
        assert!(!own.enabled());
        let registry = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        registry.delete_subkey_all(&root).unwrap();
    }
}
