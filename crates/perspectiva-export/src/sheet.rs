use crate::ExportError;
use perspectiva_construction::{Drawing, Layer, LineStyle, Styles};
use perspectiva_geometry::{Point2, Rect2};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Size of the sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    A4Portrait,
    #[default]
    A4Landscape,
    A3Portrait,
    A3Landscape,
    /// Width and height in millimetres.
    Custom {
        width: f64,
        height: f64,
    },
}

impl Paper {
    /// Width and height, mm.
    pub fn size(self) -> Point2 {
        match self {
            Self::A4Portrait => Point2::new(210.0, 297.0),
            Self::A4Landscape => Point2::new(297.0, 210.0),
            Self::A3Portrait => Point2::new(297.0, 420.0),
            Self::A3Landscape => Point2::new(420.0, 297.0),
            Self::Custom { width, height } => Point2::new(width, height),
        }
    }
}

/// What fills the sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// The picture's frame; construction beyond it is cut.
    #[default]
    Frame,
    /// The frame and every construction line, out to the vanishing points.
    Construction,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SheetOptions {
    pub paper: Paper,
    /// Millimetres left free on each side.
    pub margin: f64,
    pub fit: Fit,
    pub layers: BTreeSet<Layer>,
    pub styles: Styles,
    /// Resolution of PNG pictures.
    pub dpi: f64,
}

/// A line in paper millimetres, origin at the lower left, y up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub layer: Layer,
    pub a: Point2,
    pub b: Point2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Text {
    pub layer: Layer,
    /// Lower left of the text.
    pub at: Point2,
    pub text: &'static str,
    pub height: f64,
}

/// A drawing at its place on paper.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub size: Point2,
    /// The picture's frame.
    pub frame: Rect2,
    /// Paper millimetres for a picture millimetre.
    pub scale: f64,
    pub strokes: Vec<Stroke>,
    pub texts: Vec<Text>,
    pub layers: Vec<(Layer, LineStyle)>,
}

const TEXT_HEIGHT: f64 = 3.0;

impl Sheet {
    pub fn lay_out(drawing: &Drawing, options: &SheetOptions) -> Result<Self, ExportError> {
        let size = options.paper.size();
        let room = Rect2 {
            min: Point2::ZERO + options.margin,
            max: size - options.margin,
        };
        if !(size.is_finite() && options.margin >= 0.0 && room.size().min_element() > 1.0) {
            return Err(ExportError::Paper);
        }
        let keep = |l: Layer| options.layers.contains(&l);
        let source = match options.fit {
            Fit::Frame => drawing.window,
            Fit::Construction => drawing.extent(keep),
        };
        let scale = (room.size() / source.size()).min_element();
        let place = |p: Point2| room.center() + (p - source.center()) * scale;
        let shown = Rect2 {
            min: place(source.min),
            max: place(source.max),
        }
        .grown(1e-9);

        let mut strokes = Vec::with_capacity(drawing.lines.len());
        // From the bottom layer to the top one; within a layer, in the drawing's order.
        for layer in Layer::ALL.into_iter().filter(|l| keep(*l)) {
            for l in drawing.layer(layer) {
                if let Some([a, b]) = shown.clip_segment([place(l.a), place(l.b)]) {
                    strokes.push(Stroke { layer, a, b });
                }
            }
        }
        let mut texts = Vec::new();
        for m in drawing.marks.iter().filter(|m| keep(m.layer)) {
            let mut at = place(m.at);
            if !shown.contains(at) {
                if m.cross {
                    continue;
                }
                // The label of a line that is cut follows the line to the edge.
                at = at.clamp(shown.min, shown.max);
            }
            if m.cross {
                for d in [Point2::new(1.2, 1.2), Point2::new(1.2, -1.2)] {
                    strokes.push(Stroke {
                        layer: m.layer,
                        a: at - d,
                        b: at + d,
                    });
                }
            }
            // Labels stay on the sheet even when their point is at its edge.
            let width = 0.8 * TEXT_HEIGHT * m.label.len() as f64;
            let limit = if m.cross {
                Rect2 {
                    min: Point2::ONE,
                    max: size - 1.0,
                }
            } else {
                shown.grown(-1.0)
            };
            let highest = (limit.max - Point2::new(width, TEXT_HEIGHT)).max(limit.min);
            // Points are named above, lines below: LH and PF1 can start at the same place.
            let above = if m.cross { 1.6 } else { -1.0 - TEXT_HEIGHT };
            let at = (at + Point2::new(1.6, above)).clamp(limit.min, highest);
            texts.push(Text {
                layer: m.layer,
                at,
                text: m.label,
                height: TEXT_HEIGHT,
            });
        }
        let frame = Rect2 {
            min: place(drawing.window.min),
            max: place(drawing.window.max),
        };
        let layers = Layer::ALL
            .into_iter()
            .filter(|l| keep(*l))
            .map(|l| (l, options.styles.of(l)))
            .collect();
        Ok(Self {
            size,
            frame,
            scale,
            strokes,
            texts,
            layers,
        })
    }

    /// The four sides of the frame.
    pub(crate) fn frame_sides(&self) -> [[Point2; 2]; 4] {
        let r = &self.frame;
        let c = [r.min, r.min.with_x(r.max.x), r.max, r.max.with_x(r.min.x)];
        std::array::from_fn(|i| [c[i], c[(i + 1) % 4]])
    }
}
