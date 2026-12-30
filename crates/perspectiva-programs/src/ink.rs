//! What a sheet holds, as the other programs want it: lines each with a pen, and texts.

use perspectiva_construction::{Color, Layer, LineStyle};
use perspectiva_export::Sheet;
use perspectiva_geometry::Point2;

/// How a kind of line is drawn on white paper.
#[derive(Clone, Debug, PartialEq)]
pub struct Pen {
    /// Shown to people in the lists of styles.
    pub name: String,
    pub color: Color,
    /// Millimetres.
    pub width: f64,
    pub dash: Option<[f64; 2]>,
}

impl Pen {
    fn of(name: String, style: &LineStyle) -> Self {
        Self {
            name,
            color: on_white(style.color, style.opacity),
            width: f64::from(style.width),
            dash: style.dash.map(|d| d.map(f64::from)),
        }
    }

    pub fn hex(&self) -> String {
        let [r, g, b] = self.color;
        format!("#{r:02x}{g:02x}{b:02x}")
    }
}

/// These programs have no transparency for lines: a light line takes the colour it has on white.
fn on_white(color: Color, opacity: f32) -> Color {
    let o = opacity.clamp(0.0, 1.0);
    color.map(|v| (255.0 - (255.0 - f32::from(v)) * o).round() as u8)
}

/// Lines drawn with one pen.
pub struct Strokes {
    pub pen: Pen,
    pub lines: Vec<Vec<Point2>>,
}

/// Everything on the sheet, from the bottom up: the picture's frame first.
pub fn strokes(sheet: &Sheet) -> Vec<Strokes> {
    let f = &sheet.frame;
    let corners = [f.min, f.min.with_x(f.max.x), f.max, f.max.with_x(f.min.x), f.min];
    let mut all = vec![Strokes {
        pen: Pen {
            name: FRAME.into(),
            color: [120; 3],
            width: 0.18,
            dash: None,
        },
        lines: vec![corners.to_vec()],
    }];
    for (layer, style) in &sheet.layers {
        let lines = sheet.paths(*layer);
        if !lines.is_empty() {
            let pen = Pen::of(style_name(*layer), style);
            all.push(Strokes { pen, lines });
        }
    }
    for (line, style) in &sheet.freehand {
        let pen = Pen::of(String::new(), style);
        let same = |s: &&mut Strokes| {
            s.pen
                == Pen {
                    name: s.pen.name.clone(),
                    ..pen.clone()
                }
                && s.pen.name.starts_with(HAND)
        };
        match all.iter_mut().find(same) {
            Some(s) => s.lines.push(line.clone()),
            None => {
                let n = all.iter().filter(|s| s.pen.name.starts_with(HAND)).count() + 1;
                all.push(Strokes {
                    pen: Pen {
                        name: format!("{HAND} {n}"),
                        ..pen
                    },
                    lines: vec![line.clone()],
                });
            }
        }
    }
    all
}

/// Name of the style of the picture's frame: a drawing is found again by it.
pub const FRAME: &str = "PERSPECTIVA Cadre";
const HAND: &str = "PERSPECTIVA Crayon";

fn style_name(layer: Layer) -> String {
    format!("PERSPECTIVA {}", layer.name())
}

/// The colour a text has on white paper.
pub fn text_color(sheet: &Sheet, layer: Layer) -> Color {
    let style = sheet.layers.iter().find(|(l, _)| *l == layer);
    style.map_or([0; 3], |(_, s)| on_white(s.color, s.opacity))
}
