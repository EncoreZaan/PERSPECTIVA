//! The model open in SketchCraft. SketchCraft writes it whole to one file after every change, and takes
//! what other programs write there: the file is read as it is, and changed only through
//! SketchCraft's own MCP server, which keeps both sides from losing work. Metres, Z up.

use crate::ink::{hex, strokes, text_color};
use crate::{LinkError, Placed, home, quiet, variable};
use perspectiva_construction::Drawing;
use perspectiva_export::{Paper, Sheet, SheetOptions, Text};
use perspectiva_geometry::Point2;
use perspectiva_import::{Camera, Sight};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::time::{Duration, SystemTime};

const NAME: &str = "SketchCraft";
/// Lines SketchCraft lets another program add at once.
const AT_ONCE: usize = 4_900;
/// Items a sheet is given: it takes more, but its file grows by a kilobyte for ten.
const MOST_LINES: usize = 40_000;
/// What the extension and PERSPECTIVA keep in a model is under this name.
const KEY: &str = "perspectiva";

/// The file SketchCraft keeps the model it has open in.
pub fn live_model() -> Option<PathBuf> {
    variable("SKETCHCRAFT_DOC").or_else(|| Some(home()?.join("Documents/SketchCraft/live.sketchcraft")))
}

/// What the extension and PERSPECTIVA tell each other, kept in the model.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Notebook {
    /// Scenes whose drawing is asked for.
    ask: Vec<String>,
    /// When the last of them was, milliseconds since 1970.
    asked_at: u64,
    /// For each scene drawn, its sheet and the first and last items of each run made on it.
    drawn: BTreeMap<String, Made>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Made {
    sheet: u64,
    items: Vec<[u64; 2]>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Contents {
    plugin_data: BTreeMap<String, String>,
    sheets: BTreeMap<u64, Value>,
    sheet_items: BTreeMap<u64, Value>,
}

impl Contents {
    fn read(bytes: &[u8]) -> Self {
        serde_json::from_slice(bytes).unwrap_or_default()
    }

    fn notebook(&self) -> Notebook {
        let text = self.plugin_data.get(KEY).map_or("", String::as_str);
        serde_json::from_str(text).unwrap_or_default()
    }

    /// Those still there of a drawing: some may have been taken away by hand.
    fn items_of(&self, made: &Made) -> Vec<u64> {
        let ours = |i: &u64| made.items.iter().any(|[a, b]| (a..=b).contains(&i));
        let all = self.sheet_items.iter();
        let on_it = all.filter(|(i, v)| ours(i) && v["sheet"] == made.sheet);
        on_it.map(|(i, _)| *i).collect()
    }
}

fn program() -> Option<PathBuf> {
    let named = variable("PERSPECTIVA_SKETCHCRAFT");
    let mut places: Vec<PathBuf> = Vec::new();
    if let Some(p) = variable("LOCALAPPDATA") {
        places.push(p.join("SketchCraft/sketchcraft-app.exe"));
        places.push(p.join("Programs/SketchCraft-CLI/sketchcraft.exe"));
    }
    places.push("/Applications/SketchCraft.app/Contents/MacOS/sketchcraft-app".into());
    let path = std::env::var_os("PATH").unwrap_or_default();
    let file = if cfg!(windows) {
        "sketchcraft.exe"
    } else {
        "sketchcraft"
    };
    places.extend(std::env::split_paths(&path).map(|p| p.join(file)));
    named.into_iter().chain(places).find(|p| p.is_file())
}

/// SketchCraft's MCP server at work on a model.
pub struct Sketch {
    process: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    count: u64,
    model: PathBuf,
}

impl Drop for Sketch {
    fn drop(&mut self) {
        // It ends by itself once nobody speaks to it.
        drop(self.input.take());
        let _ = self.process.wait();
    }
}

impl Sketch {
    /// Scenes whose drawing the extension asks for, in the bytes of a model.
    pub fn asked(model: &[u8]) -> Vec<String> {
        Contents::read(model).notebook().ask
    }

    /// When a drawing was last asked for, if one still is.
    pub fn asked_at(model: &[u8]) -> Option<SystemTime> {
        let notes = Contents::read(model).notebook();
        let at = SystemTime::UNIX_EPOCH.checked_add(Duration::from_millis(notes.asked_at))?;
        (!notes.ask.is_empty()).then_some(at)
    }

    /// The scenes that have a drawing on a sheet, in the bytes of a model.
    pub fn drawn(model: &[u8]) -> Vec<String> {
        let contents = Contents::read(model);
        let drawn = contents.notebook().drawn.into_iter();
        let there = drawn.filter(|(_, made)| !contents.items_of(made).is_empty());
        there.map(|(name, _)| name).collect()
    }

    /// Starts the server on a model.
    pub fn open(model: &Path) -> Result<Self, LinkError> {
        let mut process = quiet(&program().ok_or(LinkError::NoSketchcraft)?)
            .args(["mcp".as_ref(), "--doc".as_ref(), model.as_os_str()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let (input, output) = (process.stdin.take(), process.stdout.take());
        let Some(output) = output else {
            return Err(LinkError::NoSketchcraft);
        };
        let mut sketch = Self {
            process,
            input,
            output: BufReader::new(output),
            count: 0,
            model: model.to_owned(),
        };
        let who = json!({ "name": "PERSPECTIVA", "version": env!("CARGO_PKG_VERSION") });
        let start = json!({ "protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": who });
        sketch.ask("initialize", &start)?;
        Ok(sketch)
    }

    fn ask(&mut self, method: &str, params: &Value) -> Result<Value, LinkError> {
        self.count += 1;
        let request = json!({ "jsonrpc": "2.0", "id": self.count, "method": method, "params": params });
        let input = self.input.as_mut().ok_or(LinkError::NoSketchcraft)?;
        writeln!(input, "{request}")?;
        input.flush()?;
        loop {
            let mut line = String::new();
            if self.output.read_line(&mut line)? == 0 {
                return Err(LinkError::Unclear(NAME, "it stopped".into()));
            }
            let mut v: Value =
                serde_json::from_str(&line).map_err(|e| LinkError::Unclear(NAME, e.to_string()))?;
            // It may say things of its own in between.
            if v["id"] == self.count {
                return Ok(v["result"].take());
            }
        }
    }

    /// Runs commands, one step to undo in all. The answer to each.
    fn run(&mut self, commands: Vec<Value>) -> Result<Vec<Value>, LinkError> {
        let answer = self.ask(
            "tools/call",
            &json!({ "name": "sketchcraft_run", "arguments": { "commands": commands } }),
        )?;
        let text = answer["content"][0]["text"].as_str().unwrap_or_default();
        // Below a word of caution, an answer a line.
        let answers: Vec<Value> = text
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        match answers.iter().find(|a| a["ok"] == false) {
            Some(a) => {
                let why = a["error"].as_str().unwrap_or_default();
                Err(LinkError::Refused(NAME, why.chars().take(400).collect()))
            }
            None if answer["isError"] == true || answers.is_empty() => {
                Err(LinkError::Refused(NAME, text.chars().take(400).collect()))
            }
            None => Ok(answers),
        }
    }

    /// Saves a camera as a scene, in place of the one of that name.
    pub fn put_camera(&mut self, camera: &Camera) -> Result<Camera, LinkError> {
        let Sight::Upright(fov) = camera.sight else {
            return Err(LinkError::Unclear(
                NAME,
                "a scene has an angle, not a lens".into(),
            ));
        };
        self.run(vec![json!({
            "cmd": "save_view", "name": camera.name, "eye": camera.eye, "target": camera.target,
            "fov": fov, "camera_only": true,
        })])?;
        let all = perspectiva_import::sketchcraft_cameras(&std::fs::read(&self.model)?)
            .map_err(|e| LinkError::Unclear(NAME, e.to_string()))?;
        let made = all.into_iter().find(|c| c.name == camera.name);
        made.ok_or_else(|| LinkError::Unclear(NAME, "the scene is not listed".into()))
    }

    /// Draws a view on a sheet of the model, in place of the drawing made of it before.
    pub fn put_drawing(
        &mut self,
        view: &str,
        drawing: &Drawing,
        options: &SheetOptions,
    ) -> Result<Placed, LinkError> {
        let contents = Contents::read(&std::fs::read(&self.model)?);
        let mut notes = contents.notebook();
        let made = notes.drawn.get(view).cloned().unwrap_or_default();
        let known = contents.sheets.get(&made.sheet);
        let size = known.and_then(|s| {
            Some(Point2::new(
                s["paper"]["w_mm"].as_f64()?,
                s["paper"]["h_mm"].as_f64()?,
            ))
        });
        let size = size.unwrap_or(options.paper.size());
        let laid = SheetOptions {
            paper: Paper::Custom {
                width: size.x,
                height: size.y,
            },
            ..options.clone()
        };
        let sheet = Sheet::lay_out(drawing, &laid).map_err(|e| LinkError::Refused(NAME, e.to_string()))?;
        // From the top left there, y down.
        let at = |p: Point2| [p.x, size.y - p.y].map(|v| (v * 1000.0).round() / 1000.0);
        let mut lines: Vec<(Vec<[f64; 2]>, usize)> = Vec::new();
        let all = strokes(&sheet);
        for (i, s) in all.iter().enumerate() {
            for l in &s.lines {
                let mut points: Vec<[f64; 2]> = l.iter().map(|p| at(*p)).collect();
                points.dedup();
                if points.len() > 1 {
                    lines.push((points, i));
                }
            }
        }
        // Texts there have no angle: the letters of those along a line are drawn.
        let (level, along): (Vec<&Text>, Vec<&Text>) = sheet.texts.iter().partition(|t| t.angle.abs() < 1e-3);
        let letters: Vec<Value> = along
            .into_iter()
            .flat_map(|t| {
                let pen = hex(text_color(&sheet, t.layer));
                // About as wide as the strokes of the letters are, which fills them.
                let width = (t.height * 0.04).clamp(0.05, 0.5);
                t.outlines().into_iter().map(move |l| (l, pen.clone(), width))
            })
            .map(|(l, color, width)| {
                let points: Vec<[f64; 2]> = l.into_iter().map(at).collect();
                json!({ "pts_mm": points, "w_mm": width, "color": color })
            })
            .collect();
        let count = lines.len() + letters.len() + level.len();
        if count > MOST_LINES {
            return Err(LinkError::TooManyLines(count, MOST_LINES));
        }

        let name = format!("PERSPECTIVA {view}");
        let id = match known {
            Some(_) => made.sheet,
            None => {
                let paper = json!({ "w_mm": size.x, "h_mm": size.y });
                let answer = self.run(vec![json!({ "cmd": "sheet_add", "name": name, "paper": paper })])?;
                let id = answer.first().and_then(|a| a["sheet"].as_u64());
                id.ok_or_else(|| LinkError::Unclear(NAME, "the sheet has no number".into()))?
            }
        };
        let old = contents.items_of(&made);
        let renewed = !old.is_empty();
        let mut commands = Vec::new();
        if renewed {
            commands.push(json!({ "cmd": "sheet_item_delete", "ids": old }));
        }
        let lines: Vec<Value> = lines
            .into_iter()
            .map(|(points, i)| {
                let pen = &all[i].pen;
                let mut line = json!({
                    "sheet": id, "pts_mm": points, "w_mm": pen.width.clamp(0.05, 2.0), "color": pen.hex(),
                });
                if let Some(d) = pen.dash {
                    line["dash_mm"] = json!(d);
                }
                line
            })
            .collect();
        let letters = letters.into_iter().map(|mut l| {
            l["sheet"] = json!(id);
            l
        });
        let lines: Vec<Value> = lines.into_iter().chain(letters).collect();
        for part in lines.chunks(AT_ONCE) {
            commands.push(json!({ "cmd": "sheet_line", "lines": part }));
        }
        for t in level {
            commands.push(json!({
                "cmd": "sheet_text", "sheet": id, "at_mm": at(t.at), "text": t.text,
                "height_mm": t.height.clamp(1.0, 50.0),
            }));
        }
        let mut items: Vec<[u64; 2]> = Vec::new();
        for a in self.run(commands)? {
            let new = a["items"]
                .as_array()
                .cloned()
                .unwrap_or_else(|| vec![a["item"].clone()]);
            for i in new.iter().filter_map(Value::as_u64) {
                match items.last_mut() {
                    Some(run) if run[1] + 1 == i => run[1] = i,
                    _ => items.push([i, i]),
                }
            }
        }
        notes.ask.retain(|a| a != view);
        notes.drawn.insert(view.into(), Made { sheet: id, items });
        let text = serde_json::to_string(&notes).unwrap_or_default();
        self.run(vec![
            json!({ "cmd": "plugin_data", "plugin": KEY, "value": text }),
        ])?;
        let named = known.and_then(|s| s["name"].as_str()).unwrap_or(&name);
        Ok(Placed {
            sheet: named.into(),
            renewed,
        })
    }
}
