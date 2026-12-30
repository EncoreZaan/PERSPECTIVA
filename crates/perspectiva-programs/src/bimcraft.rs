//! The project a BIMCraft window has open, saved or not, through the control port BIMCraft opens for
//! other programs (File > Settings > Agents). The window leaves its port and a token in a file of the
//! person; one request a line, one answer a line. Lengths are millimetres there, metres here.

use crate::ink::{FRAME, Pen, strokes, text_color};
use crate::{LinkError, Placed, home, variable};
use perspectiva_construction::Drawing;
use perspectiva_export::{ExportError, Paper, Sheet, SheetOptions};
use perspectiva_geometry::{Point2, Rect2};
use perspectiva_import::{Camera, bimcraft_cameras};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

const NAME: &str = "BIMCraft";
/// A window of this computer answers at once, or is not there.
const CONNECT: Duration = Duration::from_millis(400);
/// A large model takes a while to be written out.
const ANSWER: Duration = Duration::from_secs(120);
/// Steps BIMCraft keeps to undo. With as many, a further change may leave the same list.
const HISTORY: usize = 200;
/// Lines a view of BIMCraft draws of a group: a larger drawing is in several.
const GROUP_LINES: usize = 9_000;
/// Lines a drawing may have. The time BIMCraft takes grows as their square: with as many, its window
/// stops for half a minute.
const MOST_LINES: usize = 13_000;
/// Begins the names of what is put in a project, and the note that asks for a drawing.
const OURS: &str = "PERSPECTIVA ";
/// Written by the extension on a sheet that waits for its drawing, before the name of the camera.
const WAITING: &str = "En attente de PERSPECTIVA : ";

/// The file where a window says how to reach it.
pub fn bridge_file() -> Option<PathBuf> {
    if let Some(p) = variable("BIMCRAFT_FAVORITES") {
        return Some(p.with_file_name("bridge.json"));
    }
    let folder = if cfg!(windows) {
        variable("APPDATA")?.join("BIMCraft")
    } else if cfg!(target_os = "macos") {
        home()?.join("Library/Application Support/BIMCraft")
    } else {
        variable("XDG_CONFIG_HOME")
            .or_else(|| Some(home()?.join(".config")))?
            .join("bimcraft")
    };
    Some(folder.join("bridge.json"))
}

/// What a window has open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub name: String,
    /// None for a project never saved.
    pub path: Option<PathBuf>,
    /// Changes when the project does, but when [`State::blind`].
    pub mark: u64,
    /// How many things there are to undo.
    pub steps: usize,
    /// So much was done that a further change may not show in `mark`.
    pub blind: bool,
}

/// A sheet the extension made, waiting for the drawing of a camera.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    /// Name of the camera.
    pub camera: String,
    pub(crate) note: String,
    sheet: String,
}

/// A connection to a window of BIMCraft.
pub struct Window {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    token: String,
    /// The person lets other programs only read.
    pub read_only: bool,
}

#[derive(Deserialize)]
struct Listed<T> {
    elements: Vec<T>,
}

#[derive(Deserialize)]
struct Group {
    guid: String,
    r#type: String,
    view: String,
    at: [f64; 2],
}

#[derive(Deserialize)]
struct Paperwork {
    guid: String,
    number: String,
    name: String,
    paper: [f64; 2],
}

#[derive(Deserialize)]
struct Note {
    guid: String,
    text: String,
    view: Option<String>,
}

fn understood<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, LinkError> {
    serde_json::from_value(v).map_err(|e| LinkError::Unclear(NAME, e.to_string()))
}

/// Lines of a script, each a command.
#[derive(Default)]
struct Script(String);

impl Script {
    fn add(&mut self, command: &str, params: &Value) {
        // Writing to a String cannot fail.
        let _ = writeln!(self.0, "{command} {params}");
    }

    /// The same, for what it makes to be named later on as `@name`.
    fn named(&mut self, name: &str, command: &str, params: &Value) {
        let _ = writeln!(self.0, "@{name} = {command} {params}");
    }
}

/// What is free on a sheet of BIMCraft: its border is 20 mm from the left and 10 mm from the other
/// sides, and the title block along the bottom is 40 mm high.
fn room(paper: Point2) -> Rect2 {
    Rect2 {
        min: Point2::new(20.0, 50.0),
        max: paper - 10.0,
    }
}

/// The names BIMCraft gives to sizes are those of sheets lying down.
fn size_name(paper: Paper) -> String {
    let p = paper.size();
    match paper {
        Paper::A4Landscape => "A4".into(),
        Paper::A3Landscape => "A3".into(),
        _ => format!("{} x {}", p.x, p.y),
    }
}

/// Name of the group holding a part of a drawing, counted from 0.
fn part_name(kind: &str, part: usize) -> String {
    match part {
        0 => kind.to_owned(),
        n => format!("{kind}{PART}{})", n + 1),
    }
}

const PART: &str = " (suite ";

/// The drawing a group is a part of, and which part.
fn part_of(name: &str) -> (&str, usize) {
    let rest = name.rsplit_once(PART);
    let known = rest.and_then(|(kind, n)| Some((kind, n.strip_suffix(')')?.parse::<usize>().ok()?)));
    match known {
        Some((kind, n)) if n > 1 => (kind, n - 1),
        _ => (name, 0),
    }
}

/// The lines of a script that draw a sheet in the view `place`, moved by `shift`, and how many groups
/// they make. The frame is in the first.
fn drawn(
    kind: &str,
    sheet: &Sheet,
    shift: Point2,
    place: &str,
    widths: &[f64],
) -> Result<(Script, usize), LinkError> {
    let at = |p: Point2| {
        let p = p + shift;
        [p.x, p.y].map(|v| (v * 1000.0).round() / 1000.0)
    };
    let mut script = Script::default();
    let mut members = Vec::new();
    for s in strokes(sheet) {
        style(&mut script, &s.pen, widths);
        for line in &s.lines {
            let name = format!("p{}", members.len());
            let Some(points) = long_enough(line.iter().map(|p| at(*p)).collect()) else {
                continue;
            };
            let params = json!({ "view": place, "style": s.pen.name, "points": points });
            script.named(&name, "detail_line", &params);
            members.push(format!("@{name}"));
        }
    }
    let mut lettering = BTreeMap::new();
    for t in &sheet.texts {
        let color = text_color(sheet, t.layer);
        let name = format!("{OURS}{} {:.1} mm", t.layer.name(), t.height);
        lettering.entry(name.clone()).or_insert_with(|| {
            script.add(
                "text_type",
                &json!({ "name": name, "size": t.height, "color": color, "font": "IBM Plex Sans" }),
            );
        });
        // They are placed there by the top of their capitals.
        let top = t.at + Point2::from_angle(t.angle).perp() * t.height;
        let id = format!("p{}", members.len());
        let params = json!({
            "view": place, "type": name, "text": t.text, "at": at(top), "angle": t.angle.to_degrees(),
        });
        script.named(&id, "text", &params);
        members.push(format!("@{id}"));
    }
    if members.len() > MOST_LINES {
        return Err(LinkError::TooManyLines(members.len(), MOST_LINES));
    }
    let parts = members.chunks(GROUP_LINES);
    let count = parts.len();
    for (i, ids) in parts.enumerate() {
        script.add("create_group", &json!({ "ids": ids, "name": part_name(kind, i) }));
    }
    Ok((script, count))
}

/// BIMCraft refuses a line whose length on paper is a millimetre or less, and a distant window has many.
/// Such a line goes back and forth over itself until it is longer: the ink is the same. None for one
/// far shorter than any pen is wide.
fn long_enough(mut points: Vec<[f64; 2]>) -> Option<Vec<[f64; 2]>> {
    const LEAST: f64 = 1.01;
    const NOTHING: f64 = 0.01;
    // It refuses a step of no length too, which rounding makes.
    points.dedup();
    let step = |w: &[[f64; 2]]| Point2::from_array(w[0]).distance(Point2::from_array(w[1]));
    let length: f64 = points.windows(2).map(step).sum();
    if length < NOTHING {
        return None;
    }
    let once = points.clone();
    let mut all = length;
    let mut back = true;
    while all < LEAST {
        if back {
            points.extend(once.iter().rev().skip(1));
        } else {
            points.extend(once.iter().skip(1));
        }
        back = !back;
        all += length;
    }
    Some(points)
}

/// Makes the line style of a pen, or brings it up to date.
fn style(script: &mut Script, pen: &Pen, widths: &[f64]) {
    // Pens are numbered from 1; the nearest in width is taken.
    let off = |w: &f64| (w - pen.width).abs();
    let near = (1..).zip(widths).min_by(|a, b| off(a.1).total_cmp(&off(b.1)));
    let pattern = pen.dash.map_or("Solid".to_owned(), |[dash, space]| {
        let name = format!("{OURS}{dash:.2}-{space:.2}");
        let segments = json!([{ "dash": dash }, { "space": space }]);
        script.add("line_pattern", &json!({ "name": name, "segments": segments }));
        name
    });
    let n = near.map_or(1, |n| n.0);
    script.add(
        "line_style",
        &json!({ "name": pen.name, "pen": n, "color": pen.hex(), "pattern": pattern }),
    );
}

impl Window {
    /// Reaches the window that left the file `bridge`.
    pub fn connect(bridge: &Path) -> Result<Self, LinkError> {
        #[derive(Deserialize)]
        struct Entry {
            port: u16,
            token: String,
        }
        let text = std::fs::read(bridge).map_err(|_| LinkError::NoWindow)?;
        let entry: Entry = serde_json::from_slice(&text).map_err(|_| LinkError::NoWindow)?;
        let address = SocketAddr::new(Ipv4Addr::LOCALHOST.into(), entry.port);
        // The file of a window that ended badly stays behind it.
        let writer = TcpStream::connect_timeout(&address, CONNECT).map_err(|_| LinkError::NoWindow)?;
        writer.set_nodelay(true)?;
        writer.set_read_timeout(Some(ANSWER))?;
        let mut window = Self {
            reader: BufReader::new(writer.try_clone()?),
            writer,
            token: entry.token,
            read_only: false,
        };
        let hello = window.ask(json!({ "op": "hello" }))?;
        if hello["app"] != "bimcraft" {
            return Err(LinkError::NoWindow);
        }
        window.read_only = hello["read_only"].as_bool().unwrap_or(false);
        Ok(window)
    }

    fn ask(&mut self, mut request: Value) -> Result<Value, LinkError> {
        request["token"] = json!(self.token);
        let gone = |_| LinkError::Closed;
        writeln!(self.writer, "{request}").map_err(gone)?;
        let mut line = String::new();
        if self.reader.read_line(&mut line).map_err(gone)? == 0 {
            return Err(LinkError::Closed);
        }
        let mut answer: Value = understood(serde_json::from_str(&line).unwrap_or(Value::Null))?;
        if let Some(why) = answer["error"].as_str() {
            return Err(LinkError::Refused(NAME, why.chars().take(400).collect()));
        }
        match answer.get_mut("ok") {
            Some(v) => Ok(v.take()),
            None => Err(LinkError::Unclear(NAME, line.chars().take(80).collect())),
        }
    }

    /// Asks for something that changes nothing, and that BIMCraft refuses if it would.
    fn read(&mut self, command: &str, params: Value) -> Result<Value, LinkError> {
        self.ask(json!({ "op": "execute", "command": command, "params": params, "read_only": true }))
    }

    fn list<T: serde::de::DeserializeOwned>(&mut self, category: &str) -> Result<Vec<T>, LinkError> {
        let all = self.read("elements", json!({ "category": category, "limit": 10_000 }))?;
        Ok(understood::<Listed<T>>(all)?.elements)
    }

    /// Runs a script whole or not at all: one step to undo in BIMCraft. The answer to each line.
    fn write(&mut self, script: &Script, dry: bool) -> Result<Vec<Value>, LinkError> {
        if self.read_only {
            return Err(LinkError::ReadOnly);
        }
        let mut answer =
            self.ask(json!({ "op": "script", "text": script.0, "atomic": true, "dry_run": dry }))?;
        understood(if dry { answer["results"].take() } else { answer })
    }

    pub fn state(&mut self) -> Result<State, LinkError> {
        #[derive(Deserialize)]
        struct Brief {
            name: String,
            path: Option<PathBuf>,
            history: Vec<String>,
        }
        let told = self.read("inspect", json!({ "brief": true }))?;
        let mut mark = DefaultHasher::new();
        told.to_string().hash(&mut mark);
        let brief: Brief = understood(told)?;
        Ok(State {
            name: brief.name,
            path: brief.path,
            mark: mark.finish(),
            steps: brief.history.len(),
            blind: brief.history.len() >= HISTORY,
        })
    }

    pub fn cameras(&mut self) -> Result<Vec<Camera>, LinkError> {
        let all = self.read("elements", json!({ "category": "view3d", "limit": 500 }))?;
        bimcraft_cameras(all).map_err(|e| LinkError::Unclear(NAME, e.to_string()))
    }

    /// The model as it stands, as a GLB file.
    pub fn glb(&mut self) -> Result<Vec<u8>, LinkError> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("perspectiva-live-{}-{n}.glb", std::process::id()));
        let asked = self.read(
            "export",
            json!({ "format": "glb", "path": path, "overwrite": true }),
        );
        let bytes = asked.and_then(|_| Ok(std::fs::read(&path)?));
        // What stays in a temporary folder does no harm.
        let _ = std::fs::remove_file(&path);
        bytes
    }

    /// Places a camera, or moves the one known as `id`. The camera as BIMCraft then has it.
    pub fn put_camera(&mut self, id: Option<&str>, camera: &Camera) -> Result<Camera, LinkError> {
        let mm = |p: [f64; 3]| p.map(|v| v * 1000.0);
        let mut params = json!({ "eye": mm(camera.eye), "target": mm(camera.target) });
        if let perspectiva_import::Sight::Focal(f) = camera.sight {
            params["lens"] = json!(f);
        }
        let known = self.cameras()?;
        match id.filter(|id| known.iter().any(|c| c.id == *id)) {
            Some(id) => params["view"] = json!(id),
            None => {
                // Two views cannot have one name.
                let free = |n: &String| known.iter().all(|c| c.name != *n);
                let numbered = (2..).map(|i| format!("{} {i}", camera.name));
                let name = std::iter::once(camera.name.clone()).chain(numbered).find(free);
                params["name"] = json!(name);
            }
        }
        let mut script = Script::default();
        script.add("camera", &params);
        let made = self.write(&script, false)?;
        let name = made.first().and_then(|v| v["name"].as_str()).unwrap_or_default();
        let found = self
            .cameras()?
            .into_iter()
            .find(|c| c.name == name || id == Some(&*c.id));
        found.ok_or_else(|| LinkError::Unclear(NAME, "the camera is not listed".into()))
    }

    /// The sheets that wait for a drawing.
    pub fn waiting(&mut self) -> Result<Vec<Waiting>, LinkError> {
        let one = |n: Note| {
            Some(Waiting {
                camera: n.text.strip_prefix(WAITING)?.trim().to_owned(),
                note: n.guid,
                sheet: n.view?,
            })
        };
        Ok(self.list::<Note>("text")?.into_iter().filter_map(one).collect())
    }

    /// The views that have a drawing on a sheet, by the names they were drawn under.
    pub fn drawn(&mut self) -> Result<Vec<String>, LinkError> {
        let one = |g: Group| match part_of(g.r#type.strip_prefix(OURS)?) {
            (view, 0) => Some(view.to_owned()),
            _ => None,
        };
        let all = self.list::<Group>("detailgroup")?;
        Ok(all.into_iter().filter_map(one).collect())
    }

    /// Where the frame of a drawing already there stands now: it may have been moved since.
    fn frame_of(&mut self, group: &Group) -> Result<Option<Point2>, LinkError> {
        let mut script = Script::default();
        script.add("ungroup", &json!({ "id": group.guid }));
        script.add("elements", &json!({ "category": "line", "limit": 20_000 }));
        let mut answers = self.write(&script, true)?;
        let own: Vec<u64> = answers
            .first_mut()
            .map_or(Ok(Vec::new()), |a| understood(a["ids"].take()))?;
        let lines = answers.get(1).and_then(|a| a["elements"].as_array());
        let frame = lines
            .into_iter()
            .flatten()
            .find(|l| l["style"] == FRAME && l["id"].as_u64().is_some_and(|i| own.contains(&i)));
        let Some(points) = frame.map(|f| f["points"].clone()) else {
            return Ok(None);
        };
        let points: Vec<[f64; 2]> = understood(points)?;
        let all = points.iter().map(|p| Point2::from_array(*p));
        let Some(first) = all.clone().next() else {
            return Ok(None);
        };
        let around = all.fold(
            Rect2 {
                min: first,
                max: first,
            },
            |r, p| r.including(p),
        );
        Ok(Some(around.center()))
    }

    /// Draws a view on a sheet, with the lines, pens and texts it has here. It goes on the sheet
    /// that waits for it, takes the place of the drawing made of it before, or has a new sheet.
    pub fn put_drawing(
        &mut self,
        view: &str,
        drawing: &Drawing,
        options: &SheetOptions,
        waiting: Option<&Waiting>,
    ) -> Result<Placed, LinkError> {
        let kind = format!("{OURS}{view}");
        let mut before = self.list::<Group>("detailgroup")?;
        before.retain(|g| part_of(&g.r#type).0 == kind);
        // The further parts of a large drawing go with the first, which tells where it stands.
        let (before, further): (Vec<Group>, Vec<Group>) =
            before.into_iter().partition(|g| part_of(&g.r#type).1 == 0);
        let sheets = self.list::<Paperwork>("sheet")?;
        let target = waiting.map(|w| &w.sheet).or(before.first().map(|g| &g.view));
        let target = sheets.iter().find(|s| Some(&s.guid) == target);
        let paper = target.map_or(options.paper.size(), |s| Point2::from_array(s.paper));
        let free = room(paper);
        let laid = Sheet::lay_out(
            drawing,
            &SheetOptions {
                paper: Paper::Custom {
                    width: free.size().x,
                    height: free.size().y,
                },
                margin: 4.0,
                ..options.clone()
            },
        );
        let sheet = laid.map_err(|e: ExportError| LinkError::Refused(NAME, e.to_string()))?;
        let mut shift = free.min;
        if let Some(old) = before
            .first()
            .filter(|g| target.is_some_and(|s| s.guid == g.view))
            && let Some(center) = self.frame_of(old)?
        {
            shift = center - sheet.frame.center();
        }
        let weights: Value = self.read("line_weights", json!({}))?;
        let widths: Vec<f64> = understood(weights["annotation"].clone())?;

        // Whatever else was done with the drawing made before, such as a copy on another sheet, is
        // done again with the new one, whose origin is only known once it is made.
        let copies = before.get(1..).unwrap_or_default();
        let mut origins: Vec<Point2> = Vec::new();
        if let Some(first) = before.first().filter(|_| !copies.is_empty()) {
            let name = format!("{kind} (essai)");
            let (mut trial, parts) = drawn(&name, &sheet, shift, &first.view, &widths)?;
            trial.add("elements", &json!({ "category": "detailgroup", "limit": 10_000 }));
            let mut answers = self.write(&trial, true)?;
            let all = answers.pop().map_or(Ok(Vec::new()), |a| {
                understood::<Listed<Group>>(a).map(|l| l.elements)
            })?;
            let of = |i: usize| all.iter().find(|g| g.r#type == part_name(&name, i));
            origins = (0..parts)
                .filter_map(|i| Some(Point2::from_array(of(i)?.at) - Point2::from_array(first.at)))
                .collect();
        }

        let mut script = Script::default();
        let all = || before.iter().chain(&further);
        let mut old: Vec<&str> = all().map(|g| g.guid.as_str()).collect();
        old.extend(waiting.map(|w| w.note.as_str()));
        if !old.is_empty() {
            script.add("delete", &json!({ "ids": old }));
        }
        let kinds: BTreeSet<&str> = all().map(|g| g.r#type.as_str()).collect();
        for name in kinds {
            script.add("group_type", &json!({ "name": name, "delete": true }));
        }
        if target.is_none() {
            script.named(
                "sheet",
                "sheet",
                &json!({ "name": view, "size": size_name(options.paper) }),
            );
        }
        let place = target.map_or("@sheet", |s| s.guid.as_str());
        script.0 += &drawn(&kind, &sheet, shift, place, &widths)?.0.0;
        for c in copies {
            for (i, origin) in origins.iter().enumerate() {
                let at = Point2::from_array(c.at) + *origin;
                script.add(
                    "detail_group",
                    &json!({ "type": part_name(&kind, i), "at": at.to_array(), "view": c.view }),
                );
            }
        }
        let answers = self.write(&script, false)?;
        let sheet = match target {
            Some(s) => format!("{} {}", s.number, s.name),
            None => {
                let number = answers.iter().find_map(|a| a["number"].as_str());
                format!("{} {view}", number.unwrap_or_default())
            }
        };
        Ok(Placed {
            sheet: sheet.trim().into(),
            renewed: !before.is_empty(),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parts_of_a_drawing_are_told_from_drawings() {
        for (kind, part) in [
            ("PERSPECTIVA Salon", 0),
            ("PERSPECTIVA Salon", 1),
            ("PERSPECTIVA A (suite", 4),
        ] {
            let name = part_name(kind, part);
            assert_eq!(part_of(&name), (kind, part), "{name}");
        }
        assert_eq!(part_of("PERSPECTIVA Salon (suite x)").1, 0);
    }

    #[test]
    fn short_lines_keep_their_place() {
        let long = vec![[0.0, 0.0], [3.0, 4.0]];
        assert_eq!(long_enough(long.clone()), Some(long));
        let short = vec![[1.0, 1.0], [1.3, 1.0], [1.3, 1.1]];
        let drawn = long_enough(short.clone()).unwrap();
        let length = |l: &[[f64; 2]]| -> f64 {
            l.windows(2)
                .map(|w| (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1]))
                .sum()
        };
        assert!(length(&drawn) > 1.0 && length(&drawn) < 1.0 + 2.0 * length(&short));
        // Every step is one of the line's own, one way or the other: no ink goes elsewhere.
        for w in drawn.windows(2) {
            assert!(
                short
                    .windows(2)
                    .any(|s| (s[0], s[1]) == (w[0], w[1]) || (s[1], s[0]) == (w[0], w[1]))
            );
        }
        assert_eq!(long_enough(vec![[1.0, 1.0], [1.001, 1.0]]), None);
        let twice = vec![[0.0, 0.0], [3.0, 4.0], [3.0, 4.0], [0.0, 4.0]];
        assert_eq!(long_enough(twice).unwrap().len(), 3);
    }
}
