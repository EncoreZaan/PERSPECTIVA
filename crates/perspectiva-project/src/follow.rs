//! Follows the model of a session on a thread of its own: in the window of the program that has it
//! open, and otherwise in its file.

use crate::link::{Seen, Stamp};
use crate::live::{Ready, is_live_sketch, named, one_file, read_window};
use crate::{Adjustment, Document, Maquette, Origin, ProjectError, SharedSession, lock, read_model};
use perspectiva_import::{BIMCRAFT_EXTENSIONS, Program};
use perspectiva_programs::{LinkError, Placed, Sketch, State, Waiting, Window, bridge_file};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Between two looks.
const PERIOD: Duration = Duration::from_millis(500);
/// Between two questions to a window.
const ASK: Duration = Duration::from_secs(1);
/// Between two tries to reach a window that is not there.
const RETRY: Duration = Duration::from_secs(3);
/// Between two readings of a window whose changes no longer show.
const BLIND: Duration = Duration::from_secs(10);
/// The person must have stopped for this long, there and here, before sheets are drawn again: each
/// time is a step to undo in the other program.
const PAUSE: Duration = Duration::from_secs(10);
/// A window is kept busy a small part of the time at most: one over these.
const SHARE_ASKED: u32 = 20;
/// But one slow to answer was busy with something else, and is asked again before long.
const LONGEST_ASKED: Duration = Duration::from_secs(5);
const SHARE_READ: u32 = 10;

/// The link of a session, as it was when it was looked at.
struct Task {
    origin: Origin,
    adjustment: Adjustment,
    prints: std::collections::BTreeSet<u64>,
}

impl Task {
    /// What there is to follow, if anything.
    fn of(session: &SharedSession) -> Option<Self> {
        let session = lock(session);
        let link = session.link().filter(|l| l.follow)?;
        let own = session.document().maquette.as_ref();
        let ours = own.is_some_and(|m| link.prints.contains(&m.print()));
        ours.then(|| Self {
            origin: link.origin.clone(),
            adjustment: session.document().adjustment,
            prints: link.prints.clone(),
        })
    }

    /// Gives the session what was read, unless it has gone on to something else meanwhile.
    fn give(&self, session: &SharedSession, origin: Origin, read: Result<crate::Reading, ProjectError>) {
        let mut session = lock(session);
        let same = session
            .link()
            .is_some_and(|l| l.follow && l.origin == self.origin);
        if same && session.document().adjustment == self.adjustment {
            session.renew(origin, read);
        }
    }
}

/// How a session is followed from one look to the next.
pub(crate) struct Watcher {
    /// The state of the file at the last look.
    last: Option<Stamp>,
    /// Where a window says how to reach it.
    bridge: Option<PathBuf>,
    window: Option<Window>,
    /// When a window may be looked for, asked, and read again.
    seek: Instant,
    ask: Instant,
    read: Instant,
    /// Requests that could not be answered: they are not tried again.
    refused: Vec<Waiting>,
    refused_scenes: Vec<String>,
    /// The state requests were last looked for in.
    answered: Option<Seen>,
    pause: Duration,
    /// How things stood at the last look, since when, and whether the sheets were compared since.
    still: Option<(u64, bool, Option<Seen>)>,
    since: Instant,
    compared: bool,
    /// The state of the window and its steps to undo, and whether the last thing done there was to undo:
    /// drawing on a sheet then would keep the person from redoing.
    mark: Option<u64>,
    steps: usize,
    undone: bool,
}

impl Watcher {
    fn new(bridge: Option<PathBuf>) -> Self {
        let now = Instant::now();
        Self {
            last: None,
            bridge,
            window: None,
            seek: now,
            ask: now,
            read: now,
            refused: Vec::new(),
            refused_scenes: Vec::new(),
            answered: None,
            pause: PAUSE,
            still: None,
            since: now,
            compared: false,
            mark: None,
            steps: 0,
            undone: false,
        }
    }

    /// One that knows files only, whatever is open on this computer.
    #[cfg(test)]
    pub(crate) fn apart() -> Self {
        Self::new(None)
    }

    pub(crate) fn look(&mut self, session: &SharedSession) {
        let Some(task) = Task::of(session) else {
            // Nothing is asked of a program for nothing.
            self.window = None;
            return;
        };
        let extension = task.origin.path.as_ref().and_then(|p| p.extension());
        let extension = extension.map(|e| e.to_string_lossy().to_lowercase());
        let building = extension.is_none_or(|e| BIMCRAFT_EXTENSIONS.contains(&&*e));
        if building && self.look_in_window(session, &task) {
            return;
        }
        let Some(task) = Task::of(session) else { return };
        self.look_at_file(session, &task);
    }

    /// Looks at the file, and takes its new state if it has one that has not changed since the look
    /// before: a file is not read while it is being written.
    fn look_at_file(&mut self, session: &SharedSession, task: &Task) {
        let Some(path) = &task.origin.path else { return };
        let Some(stamp) = Stamp::of(path) else { return };
        let seen = Some(Seen::File(stamp));
        if task.origin.seen == seen {
            if task.origin.live.is_some() && self.answered != seen {
                self.answered = seen;
                self.answer_scenes(session, path);
            } else if task.origin.live.is_some() && self.may_draw(session, seen) {
                self.renew_scenes(session, path);
            }
            return;
        }
        if self.last != Some(stamp) {
            self.last = Some(stamp);
            return;
        }
        // Read with the session free: it takes seconds.
        let read = read_model(path, task.adjustment);
        let sketch = is_live_sketch(path);
        let origin = Origin {
            live: sketch.then_some(Program::Sketchcraft),
            seen,
            ..task.origin.clone()
        };
        task.give(session, origin, read);
    }

    /// Whether the window of BIMCraft has the model, whose file then says nothing more.
    fn look_in_window(&mut self, session: &SharedSession, task: &Task) -> bool {
        let unsaved = task.origin.path.is_none();
        let now = Instant::now();
        if self.window.is_none() {
            if now < self.seek {
                return unsaved;
            }
            self.seek = now + RETRY;
            self.window = self.bridge.as_ref().and_then(|b| Window::connect(b).ok());
        } else if now < self.ask {
            return unsaved || task.origin.live.is_some();
        }
        let Some(window) = &mut self.window else {
            leave(session, task);
            return unsaved;
        };
        let state = window.state();
        self.ask = Instant::now() + (now.elapsed() * SHARE_ASKED).clamp(ASK, LONGEST_ASKED);
        let state = match state {
            Ok(s) => s,
            Err(_) => {
                self.window = None;
                leave(session, task);
                return unsaved;
            }
        };
        let same = match (&task.origin.path, &state.path) {
            (Some(a), Some(b)) => one_file(a, b),
            (None, None) => task.origin.name == state.name,
            _ => false,
        };
        // Saved for the first time or under another name, unless another project was opened there: its
        // model tells.
        let same = same
            || task.origin.live.is_some()
                && window
                    .glb()
                    .ok()
                    .and_then(|g| Maquette::adjusted(&g, task.adjustment).ok())
                    .is_some_and(|m| task.prints.contains(&m.print()));
        if !same {
            leave(session, task);
            return unsaved;
        }
        let seen = Some(Seen::Open(state.mark));
        if self.mark.replace(state.mark) != Some(state.mark) {
            self.undone = state.steps < self.steps;
        }
        self.steps = state.steps;
        let known = task.origin.seen == seen && task.origin.path == state.path;
        if known && self.answered != seen {
            self.answered = seen;
            self.answer_sheets(session);
        } else if known && self.may_draw(session, seen) {
            self.renew_sheets(session);
        } else if (!known || state.blind) && Instant::now() >= self.read {
            self.take(session, task, state);
        }
        true
    }

    fn take(&mut self, session: &SharedSession, task: &Task, state: State) {
        let Some(window) = &mut self.window else { return };
        let start = Instant::now();
        let read = read_window(window, task.adjustment);
        let least = if state.blind { BLIND } else { ASK };
        self.read = Instant::now() + least.max(start.elapsed() * SHARE_READ);
        let name = state.path.as_ref().and_then(|p| p.file_name());
        let origin = Origin {
            name: name.map_or(task.origin.name.clone(), |n| n.to_string_lossy().into_owned()),
            path: state.path.or(task.origin.path.clone()),
            live: Some(Program::Bimcraft),
            seen: Some(Seen::Open(state.mark)),
        };
        task.give(session, origin, read);
    }

    /// Whether the person wants the sheets kept up to date, and has stopped for a while.
    fn may_draw(&mut self, session: &SharedSession, seen: Option<Seen>) -> bool {
        let session = lock(session);
        let keep = session.link().is_some_and(|l| l.keep_sheets);
        let still = Some((session.revision(), keep, seen));
        if self.still != still {
            (self.still, self.since, self.compared) = (still, Instant::now(), false);
        }
        keep && !self.compared && !self.undone && self.since.elapsed() >= self.pause
    }

    /// The views drawn there under these names whose drawing is no longer the same.
    fn stale(&mut self, session: &SharedSession, drawn: &[String]) -> Vec<Ready> {
        self.compared = true;
        let document = lock(session).document().clone();
        let views = named(&document, drawn);
        // Calculated with the session free.
        let ready = views.iter().filter_map(|v| Ready::new(&document, v).ok());
        let ready: Vec<Ready> = ready.collect();
        let session = lock(session);
        let Some(link) = session.link() else {
            return Vec::new();
        };
        ready.into_iter().filter(|r| !r.is_drawn(link)).collect()
    }

    fn renew_sheets(&mut self, session: &SharedSession) {
        let Some(drawn) = self.window.as_mut().and_then(|w| w.drawn().ok()) else {
            return;
        };
        let stale = self.stale(session, &drawn);
        let Some(window) = &mut self.window else { return };
        if window.read_only && !stale.is_empty() {
            self.window = None;
            return tell(session, Err(perspectiva_programs::LinkError::ReadOnly.into()));
        }
        for r in stale {
            let made = r.put(window, None);
            if matches!(made, Err(ProjectError::Program(LinkError::Closed))) {
                self.window = None;
                return;
            }
            r.note(session);
            tell(session, made);
        }
    }

    fn renew_scenes(&mut self, session: &SharedSession, model: &std::path::Path) {
        let drawn = Sketch::drawn(&std::fs::read(model).unwrap_or_default());
        let stale = self.stale(session, &drawn);
        if stale.is_empty() {
            return;
        }
        let mut sketch = match Sketch::open(model) {
            Ok(s) => s,
            Err(e) => return tell(session, Err(e.into())),
        };
        for r in stale {
            let made = r.put_in_sketch(&mut sketch);
            r.note(session);
            tell(session, made);
        }
    }

    /// Draws on the sheets of BIMCraft that wait for it.
    fn answer_sheets(&mut self, session: &SharedSession) {
        let Some(window) = &mut self.window else { return };
        let all = window.waiting().unwrap_or_default();
        if window.read_only && !all.is_empty() {
            // Asked again at the next change: the person may allow it meanwhile.
            self.window = None;
            return tell(session, Err(perspectiva_programs::LinkError::ReadOnly.into()));
        }
        for w in all {
            if self.refused.contains(&w) {
                continue;
            }
            let document = lock(session).document().clone();
            let ready = of_camera(&document, &w.camera).and_then(|view| Ready::new(&document, &view));
            let made = ready.and_then(|r| {
                let placed = r.put(window, Some(&w))?;
                r.note(session);
                Ok(placed)
            });
            if made.is_err() {
                self.refused.push(w);
            }
            tell(session, made);
        }
    }

    /// The same for the scenes of SketchCraft whose drawing is asked for.
    fn answer_scenes(&mut self, session: &SharedSession, model: &std::path::Path) {
        let mut asked = Sketch::asked(&std::fs::read(model).unwrap_or_default());
        asked.retain(|a| !self.refused_scenes.contains(a));
        if asked.is_empty() {
            return;
        }
        let mut sketch = Sketch::open(model).map_err(ProjectError::from);
        for name in asked {
            let document = lock(session).document().clone();
            let made = match &mut sketch {
                Ok(s) => of_camera(&document, &name)
                    .and_then(|view| Ready::new(&document, &view))
                    .and_then(|r| {
                        let placed = r.put_in_sketch(s)?;
                        r.note(session);
                        Ok(placed)
                    }),
                Err(_) => Err(perspectiva_programs::LinkError::NoSketchcraft.into()),
            };
            if made.is_err() {
                self.refused_scenes.push(name);
            }
            tell(session, made);
        }
    }
}

/// The view made of a camera, by the name the program gives it.
fn of_camera(document: &Document, name: &str) -> Result<String, ProjectError> {
    let is = |v: &&crate::SavedView| v.camera.as_ref().is_some_and(|c| c.name == name);
    let view = document.views.iter().find(is);
    view.map(|v| v.id.clone())
        .ok_or_else(|| ProjectError::Undrawable(name.into()))
}

fn tell(session: &SharedSession, made: Result<Placed, ProjectError>) {
    lock(session).note_link(|l| match made {
        Ok(p) => l.placed.push(p.sheet),
        Err(e) => l.problem = Some(e),
    });
}

/// The program no longer has the model open: its file is what is left of it.
fn leave(session: &SharedSession, task: &Task) {
    if task.origin.live.is_none() {
        return;
    }
    let mut session = lock(session);
    session.note_link(|l| {
        if l.origin == task.origin {
            (l.origin.live, l.origin.seen) = (None, None);
            // Closed without being saved, it may have lost what was drawn there.
            l.sent.clear();
        }
    });
}

/// Follows the model of the session for as long as the session is used: a wall moved in BIMCraft
/// moves in the drawing.
pub fn follow(session: &SharedSession) {
    let session = Arc::downgrade(session);
    std::thread::spawn(move || {
        let mut watcher = Watcher::new(bridge_file());
        loop {
            std::thread::sleep(PERIOD);
            let Some(session) = session.upgrade() else { return };
            watcher.look(&session);
        }
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{lock, share};
    use serde_json::{Value, json};
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;

    const HOUSE: &[u8] = include_bytes!("../../../fixtures/bimcraft/maison.glb");

    /// What a window of BIMCraft has open. It answers as BIMCraft does to what is asked of it here.
    #[derive(Default)]
    struct Desk {
        path: Option<PathBuf>,
        history: Vec<&'static str>,
        cameras: Vec<Value>,
        notes: Vec<Value>,
        groups: Vec<Value>,
        /// The scripts it was sent, and whether each was only tried.
        scripts: Vec<(String, bool)>,
        exports: usize,
        model: Vec<u8>,
    }

    fn answer(desk: &mut Desk, asked: &Value) -> Value {
        let list = |all: &[Value]| json!({ "count": all.len(), "elements": all });
        let p = &asked["params"];
        match (asked["op"].as_str().unwrap(), asked["command"].as_str()) {
            ("hello", _) => json!({ "app": "bimcraft", "read_only": false }),
            (_, Some("inspect")) => {
                json!({ "name": "Maison", "path": desk.path, "history": desk.history })
            }
            (_, Some("elements")) => match p["category"].as_str().unwrap() {
                "view3d" => list(&desk.cameras),
                "text" => list(&desk.notes),
                "detailgroup" => list(&desk.groups),
                "sheet" => {
                    list(&[json!({ "guid": "s1", "number": "A101", "name": "Salon", "paper": [420, 297] })])
                }
                _ => list(&[]),
            },
            (_, Some("export")) => {
                desk.exports += 1;
                std::fs::write(p["path"].as_str().unwrap(), &desk.model).unwrap();
                json!({})
            }
            (_, Some("line_weights")) => json!({ "annotation": [0.1, 0.18, 0.25, 0.35, 0.5] }),
            ("script", _) => {
                let text = asked["text"].as_str().unwrap().to_owned();
                let dry = asked["dry_run"] == true;
                desk.scripts.push((text, dry));
                if dry {
                    return json!({ "results": [{ "ids": [] }, { "elements": [] }] });
                }
                desk.notes.clear();
                desk.history.push("Script");
                json!([])
            }
            other => panic!("{other:?} is not known here"),
        }
    }

    /// A window, and the file that leads to it.
    fn open(name: &str) -> (Arc<Mutex<Desk>>, PathBuf) {
        let desk = Arc::new(Mutex::new(Desk {
            model: HOUSE.into(),
            ..Desk::default()
        }));
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let bridge = std::env::temp_dir().join(format!("perspectiva-{name}-{}.json", std::process::id()));
        let entry = json!({ "port": door.local_addr().unwrap().port(), "token": "secret" });
        std::fs::write(&bridge, entry.to_string()).unwrap();
        let shared = desk.clone();
        std::thread::spawn(move || {
            for mut stream in door.incoming().map_while(Result::ok) {
                let lines = BufReader::new(stream.try_clone().unwrap()).lines();
                for line in lines.map_while(Result::ok) {
                    let asked: Value = serde_json::from_str(&line).unwrap();
                    assert_eq!(asked["token"], "secret");
                    let said = answer(&mut shared.lock().unwrap(), &asked);
                    writeln!(stream, "{}", json!({ "ok": said })).unwrap();
                }
            }
        });
        (desk, bridge)
    }

    fn camera(x: f64) -> Value {
        json!({ "guid": "g", "name": "Salon", "perspective": { "lens": 28.0, "on": true },
                "camera": { "eye": [x, 1000.0, 1600.0], "target": [5000.0, 3000.0, 1600.0] } })
    }

    /// Looks as the thread does, without its waits.
    fn look(w: &mut Watcher, session: &SharedSession) {
        let now = Instant::now();
        (w.seek, w.ask, w.read) = (now, now, now);
        w.look(session);
    }

    #[test]
    fn a_window_is_followed_without_being_saved() {
        let (desk, bridge) = open("window");
        let session = share(Document::from_reading(
            "Maison",
            Maquette::from_glb(HOUSE).unwrap().into(),
        ));
        lock(&session).link_to(Origin {
            path: None,
            name: "Maison".into(),
            live: Some(Program::Bimcraft),
            seen: None,
        });
        let mut w = Watcher::new(Some(bridge.clone()));
        let views = || lock(&session).document().views.len();
        look(&mut w, &session);
        assert_eq!((views(), desk.lock().unwrap().exports), (1, 1));
        // Nothing done there: nothing is asked for but the state.
        look(&mut w, &session);
        look(&mut w, &session);
        assert_eq!(desk.lock().unwrap().exports, 1);

        // A camera placed there is a view here, and moves with it.
        {
            let mut d = desk.lock().unwrap();
            d.cameras.push(camera(1000.0));
            d.history.push("Camera");
        }
        look(&mut w, &session);
        assert_eq!((views(), lock(&session).document().observer.x), (2, 1.0));
        {
            let mut d = desk.lock().unwrap();
            d.cameras[0] = camera(2000.0);
            d.history.push("Camera");
        }
        look(&mut w, &session);
        assert_eq!((views(), lock(&session).document().observer.x), (2, 2.0));

        // Saved for the first time, it is still the same project.
        let saved = std::env::temp_dir().join("perspectiva-not-there.bimc");
        desk.lock().unwrap().path = Some(saved.clone());
        look(&mut w, &session);
        assert_eq!(lock(&session).link().unwrap().origin.path, Some(saved));

        // A sheet that waits for the camera gets its drawing, once.
        {
            let mut d = desk.lock().unwrap();
            d.notes = vec![
                json!({ "guid": "n0", "text": "Bois", "view": "plan" }),
                json!({ "guid": "n1", "text": "En attente de PERSPECTIVA : Salon", "view": "s1" }),
            ];
            d.history.push("Sheet");
        }
        for _ in 0..4 {
            look(&mut w, &session);
        }
        assert_eq!(lock(&session).link().unwrap().placed, ["A101 Salon"]);
        let scripts = std::mem::take(&mut desk.lock().unwrap().scripts);
        let [(script, false)] = scripts.as_slice() else {
            panic!("{} scripts", scripts.len())
        };
        assert!(script.starts_with(r#"delete {"ids":["n1"]}"#), "the note goes");
        let group = script.lines().last().unwrap();
        assert!(group.starts_with("create_group ") && group.contains(r#""name":"PERSPECTIVA Salon""#));
        // What the drawing has is what the sheet gets: as many lines, all of them on the paper.
        let points = |l: &str| -> Vec<[f64; 2]> {
            let v: Value = serde_json::from_str(l.split_once("detail_line ").unwrap().1).unwrap();
            assert_eq!(v["view"], "s1");
            serde_json::from_value(v["points"].clone()).unwrap()
        };
        let lines: Vec<_> = script
            .lines()
            .filter(|l| l.contains(" detail_line "))
            .map(points)
            .collect();
        assert!(lines.len() > 20);
        for [x, y] in lines.iter().flatten() {
            assert!(
                (20.0..=410.0).contains(x) && (50.0..=287.0).contains(y),
                "{x} {y}"
            );
        }

        // Kept up to date, its drawing follows the camera once the person has stopped.
        let drawn = |desk: &Mutex<Desk>| desk.lock().unwrap().scripts.iter().filter(|s| !s.1).count();
        {
            let mut d = desk.lock().unwrap();
            d.groups = vec![
                json!({ "guid": "g1", "type": "PERSPECTIVA Salon", "view": "s1", "at": [0.0, 0.0] }),
                json!({ "guid": "g2", "type": "Porte", "view": "s1", "at": [0.0, 0.0] }),
            ];
            d.cameras[0] = camera(2500.0);
            d.history.push("Camera");
        }
        w.pause = Duration::ZERO;
        let settle = |w: &mut Watcher| (0..6).for_each(|_| look(w, &session));
        settle(&mut w);
        assert_eq!(drawn(&desk), 0, "nobody asked for it");
        lock(&session).note_link(|l| l.keep_sheets = true);
        settle(&mut w);
        assert_eq!(drawn(&desk), 1);
        {
            let d = desk.lock().unwrap();
            let last = &d.scripts.iter().rfind(|s| !s.1).unwrap().0;
            assert!(
                last.starts_with(r#"delete {"ids":["g1"]}"#),
                "in place of the one before"
            );
        }
        // Something that is not in the picture, then an undo, which the person may take back.
        desk.lock().unwrap().history.push("Text");
        settle(&mut w);
        assert_eq!(drawn(&desk), 1);
        let change = |x: f64, undo: bool| {
            let mut d = desk.lock().unwrap();
            d.cameras[0] = camera(x);
            if undo {
                d.history.pop();
            } else {
                d.history.push("Camera");
            }
        };
        change(2000.0, true);
        settle(&mut w);
        assert_eq!((lock(&session).document().observer.x, drawn(&desk)), (2.0, 1));
        change(2200.0, false);
        settle(&mut w);
        assert_eq!(drawn(&desk), 2);
        // While the person works, nothing is drawn.
        w.pause = PAUSE;
        change(2300.0, false);
        settle(&mut w);
        assert_eq!((lock(&session).document().observer.x, drawn(&desk)), (2.3, 2));

        // Another project opened there is none of this one: what is drawn stays.
        let cube = "# units: meters\n# z up\nv 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nf 1 3 2\nf 1 2 4\nf 1 4 3\nf 2 3 4\n";
        {
            let mut d = desk.lock().unwrap();
            d.model = crate::to_glb(cube.as_bytes(), "obj", &|_| None).unwrap();
            d.path = Some(std::env::temp_dir().join("perspectiva-other.bimc"));
        }
        let before = lock(&session).document().clone();
        look(&mut w, &session);
        look(&mut w, &session);
        let s = lock(&session);
        assert_eq!((s.document(), s.link().unwrap().origin.live), (&before, None));
        drop(s);
        std::fs::remove_file(bridge).unwrap();
    }
}
