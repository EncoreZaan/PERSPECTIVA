//! Boards: several states of a drawing on one sheet, each with its name and what to do.

use crate::{ExportError, Fit, Paper, Sheet, SheetOptions, Text, font};
use perspectiva_construction::{Drawing, Layer, LineStyle, Palette};
use perspectiva_geometry::{Point2, Rect2};

/// One picture of a board.
#[derive(Clone, Debug)]
pub struct Panel {
    pub drawing: Drawing,
    pub fit: Fit,
    /// See [`SheetOptions::area`].
    pub area: Option<Rect2>,
    pub title: String,
    pub text: String,
}

/// Paper around the writing and between panels, millimetres.
const GAP: f64 = 6.0;
const HEADING: f64 = 4.0;
const TITLE: f64 = 2.8;
const TEXT: f64 = 2.0;
/// Between the feet of two lines, over the height of their capitals.
const LEADING: f64 = 1.75;

/// Words on lines no wider than `width`.
fn wrapped(text: &str, height: f64, width: f64) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(l) if font::width(&format!("{l} {word}"), height) <= width => {
                l.push(' ');
                l.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// Pictures across and down a sheet, `each` at most on one.
fn grid(size: Point2, each: usize) -> [usize; 2] {
    match each {
        0 | 1 => [1, 1],
        2 | 3 if size.x < size.y => [1, each],
        2 => [2, 1],
        _ if size.x < size.y => [1, 3],
        _ => [2, 2],
    }
}

/// Lays panels out, `each` at most on a sheet, under a heading that numbers the sheets.
pub fn boards(
    panels: &[Panel],
    each: usize,
    heading: &str,
    options: &SheetOptions,
) -> Result<Vec<Sheet>, ExportError> {
    let size = options.paper.size();
    let room = Rect2 {
        min: Point2::splat(options.margin),
        max: size - options.margin - Point2::Y * (HEADING + GAP),
    };
    let [across, down] = grid(size, each);
    let cell = (room.size() - GAP * Point2::new(across as f64 - 1.0, down as f64 - 1.0))
        / Point2::new(across as f64, down as f64);
    // Small pictures have finer lines and smaller names.
    let shrink = match across * down {
        1 => 1.0,
        _ => 0.6,
    };
    // Alone on their sheets, pictures of one scale can be laid over each other.
    let alone = panels.iter().filter(|_| across * down == 1);
    let lines = alone.map(|p| wrapped(&p.text, TEXT, cell.x).len());
    let tallest = lines.max().unwrap_or(0);
    let sheets = panels.chunks(across * down);
    let count = sheets.len();
    sheets
        .enumerate()
        .map(|(n, panels)| {
            // Pictures of a sheet have one size: that which leaves room for the longest text.
            let texts_below: Vec<Vec<String>> =
                panels.iter().map(|p| wrapped(&p.text, TEXT, cell.x)).collect();
            let longest = texts_below.iter().map(Vec::len).max().unwrap_or(0).max(tallest);
            let below = (TITLE + longest as f64 * TEXT) * LEADING + 1.0;
            let mut out: Option<Sheet> = None;
            let mut texts = Vec::new();
            let mut write = |at: Point2, text: String, height: f64| {
                texts.push(Text {
                    layer: Layer::Notes,
                    at,
                    text,
                    height,
                    angle: 0.0,
                });
            };
            let top = Point2::new(room.min.x, size.y - options.margin - HEADING);
            let number = if count > 1 {
                format!(" ({}/{count})", n + 1)
            } else {
                String::new()
            };
            write(top, format!("{heading}{number}"), HEADING);
            for (i, (p, lines)) in panels.iter().zip(texts_below).enumerate() {
                let corner = Point2::new(
                    room.min.x + (i % across) as f64 * (cell.x + GAP),
                    room.max.y - (i / across) as f64 * (cell.y + GAP) - cell.y,
                );
                let picture = cell - Point2::Y * below;
                let sheet = Sheet::lay_out(
                    &p.drawing,
                    &SheetOptions {
                        paper: Paper::Custom {
                            width: picture.x / shrink,
                            height: picture.y / shrink,
                        },
                        margin: 0.0,
                        fit: p.fit,
                        area: p.area,
                        ..options.clone()
                    },
                )?;
                let sheet = sheet.placed(corner + Point2::Y * below, shrink);
                let mut foot = corner.y + below - TITLE * LEADING;
                write(Point2::new(corner.x, foot), p.title.clone(), TITLE);
                foot -= 0.4;
                for l in lines {
                    foot -= TEXT * LEADING;
                    write(Point2::new(corner.x, foot), l, TEXT);
                }
                match &mut out {
                    Some(all) => all.add(sheet),
                    None => out = Some(sheet),
                }
            }
            let mut sheet = out.ok_or(ExportError::Paper)?;
            sheet.size = size;
            sheet.texts.extend(texts);
            if sheet.layers.iter().all(|(l, _)| *l != Layer::Notes) {
                let style: LineStyle = Layer::Notes.default_style(Palette::Graphite);
                sheet.layers.push((Layer::Notes, style));
            }
            Ok(sheet)
        })
        .collect()
}

impl Sheet {
    /// The same at `scale`, its lower left corner moved to `at`.
    fn placed(mut self, at: Point2, scale: f64) -> Self {
        let place = |p: &mut Point2| *p = at + *p * scale;
        for s in &mut self.strokes {
            place(&mut s.a);
            place(&mut s.b);
        }
        for t in &mut self.texts {
            place(&mut t.at);
            t.height *= scale;
        }
        self.freehand.iter_mut().flat_map(|(l, _)| l).for_each(place);
        for r in std::iter::once(&mut self.frame).chain(&mut self.others) {
            place(&mut r.min);
            place(&mut r.max);
        }
        let hand = self.freehand.iter_mut().map(|(_, s)| s);
        for s in self.layers.iter_mut().map(|(_, s)| s).chain(hand) {
            s.width *= scale as f32;
            s.dash = s.dash.map(|d| d.map(|v| v * scale as f32));
        }
        self.scale *= scale;
        self
    }

    /// Puts what is on another sheet on this one.
    fn add(&mut self, other: Self) {
        self.strokes.extend(other.strokes);
        self.texts.extend(other.texts);
        self.freehand.extend(other.freehand);
        self.others.push(other.frame);
        self.others.extend(other.others);
    }
}
