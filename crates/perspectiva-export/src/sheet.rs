use crate::{ExportError, font};
use perspectiva_construction::{Drawing, Layer, LineStyle, Place};
use perspectiva_geometry::{Point2, Rect2, trig};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
    /// The picture's frame, with the plan over it and the sketch beside it if they are shown. The
    /// construction is cut at the frame, or at the edge of the sheet when the sketch is there.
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
    /// The part of the drawing that fills the sheet, picture millimetres, when it is not what `fit`
    /// says.
    pub area: Option<Rect2>,
    /// The layers drawn, and how.
    pub layers: BTreeMap<Layer, LineStyle>,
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

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub layer: Layer,
    /// Start of the line the text stands on.
    pub at: Point2,
    pub text: String,
    /// Of its capitals.
    pub height: f64,
    /// Radians, counter-clockwise.
    pub angle: f64,
}

impl Text {
    /// The outlines of its letters at their place, for programs that write nothing at an angle. Each is
    /// closed: its last point is its first.
    pub fn outlines(&self) -> Vec<Vec<Point2>> {
        let (s, c) = trig::sin_cos(self.angle);
        let along = Point2::new(c, s);
        let place = |p: Point2| self.at + along * p.x + along.perp() * p.y;
        let mut all = font::outlines(&self.text, self.height);
        for p in all.iter_mut().flatten() {
            *p = place(*p);
        }
        all
    }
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
    /// Strokes made by hand, each with its style.
    pub freehand: Vec<(Vec<Point2>, LineStyle)>,
    /// Frames of the other pictures of the same sheet.
    pub others: Vec<Rect2>,
}

/// Strokes that follow each other end to end, made into one line: it is dashed and joined as one.
fn chained(strokes: impl Iterator<Item = [Point2; 2]>) -> Vec<Vec<Point2>> {
    let mut out: Vec<Vec<Point2>> = Vec::new();
    for [a, b] in strokes {
        match out.last_mut() {
            Some(line) if line.last() == Some(&a) => line.push(b),
            _ => out.push(vec![a, b]),
        }
    }
    out
}

/// What of the drawing goes on the sheet.
fn shown_of(drawing: &Drawing, options: &SheetOptions) -> Rect2 {
    if let Some(area) = options.area {
        return area;
    }
    match options.fit {
        Fit::Frame => drawing.framed(|l| options.layers.contains_key(&l)),
        Fit::Construction => drawing.extent(|l| options.layers.contains_key(&l)),
    }
}

impl Sheet {
    /// The paper around the drawing, picture millimetres.
    pub fn paper_of(drawing: &Drawing, options: &SheetOptions) -> Rect2 {
        let size = options.paper.size() / Self::scale_of(drawing, options);
        Rect2::centered(shown_of(drawing, options).center(), size)
    }

    /// Paper millimetres a picture millimetre takes, without laying the sheet out.
    pub fn scale_of(drawing: &Drawing, options: &SheetOptions) -> f64 {
        let room = options.paper.size() - 2.0 * options.margin;
        (room / shown_of(drawing, options).size()).min_element()
    }

    pub fn lay_out(drawing: &Drawing, options: &SheetOptions) -> Result<Self, ExportError> {
        let size = options.paper.size();
        let room = Rect2 {
            min: Point2::ZERO + options.margin,
            max: size - options.margin,
        };
        if !(size.is_finite() && options.margin >= 0.0 && room.size().min_element() > 1.0) {
            return Err(ExportError::Paper);
        }
        let keep = |l: Layer| options.layers.contains_key(&l);
        let source = shown_of(drawing, options);
        let scale = (room.size() / source.size()).min_element();
        let place = |p: Point2| room.center() + (p - source.center()) * scale;
        let placed = |r: &Rect2| Rect2 {
            min: place(r.min),
            max: place(r.max),
        };
        // With the sketch, the sheet is one large drawing the construction goes across, as when it is
        // made by hand.
        let across = options.fit == Fit::Frame
            && options.area.is_none()
            && drawing.sketch.is_some()
            && keep(Layer::Sketch);
        let (whole, within) = (placed(&source).grown(1e-9), placed(&drawing.window).grown(1e-9));
        // Beside the frame, a framed drawing has the plan and nothing else.
        let area = |l: Layer| {
            if across && l.group().is_construction() {
                room
            } else if options.fit == Fit::Frame && !l.is_of_plan() {
                within
            } else {
                whole
            }
        };

        let mut strokes = Vec::with_capacity(drawing.lines.len());
        // From the bottom layer to the top one; within a layer, in the drawing's order.
        for layer in Layer::ALL.into_iter().filter(|l| keep(*l)) {
            let shown = area(layer);
            for l in drawing.layer(layer) {
                let ends = [place(l.a), place(l.b)];
                // Out of the frame, the horizon is still where the sight lines of the plan turn.
                let apart = || whole.clip_segment(ends).filter(|_| layer == Layer::Horizon);
                if let Some([a, b]) = shown.clip_segment(ends).or_else(apart) {
                    strokes.push(Stroke { layer, a, b });
                }
            }
        }
        let mut texts = Vec::new();
        for m in drawing.marks.iter().filter(|m| keep(m.layer)) {
            let mut shown = area(m.layer);
            let mut at = place(m.at);
            if m.layer == Layer::Horizon && !(shown.min.y..=shown.max.y).contains(&at.y) {
                shown = whole;
            }
            if !shown.contains(at) {
                // The label of a level line that is cut follows the line to the edge.
                let crosses = at.y >= shown.min.y && at.y <= shown.max.y;
                if !m.follows() || !crosses {
                    continue;
                }
                at = at.clamp(shown.min, shown.max);
            }
            if m.cross() {
                for d in [Point2::new(1.2, 1.2), Point2::new(1.2, -1.2)] {
                    strokes.push(Stroke {
                        layer: m.layer,
                        a: at - d,
                        b: at + d,
                    });
                }
            }
            let height = m.height_at(scale);
            let width = font::width(&m.label, height);
            if let Place::Along(angle) = m.place {
                let (s, c) = trig::sin_cos(angle);
                let way = Point2::new(c, s);
                texts.push(Text {
                    layer: m.layer,
                    at: at - way * (width / 2.0) + way.perp() * 0.8,
                    text: m.label.clone(),
                    height,
                    angle,
                });
                continue;
            }
            // Labels stay on the sheet even when their point is at its edge.
            let limit = if m.cross() {
                Rect2 {
                    min: Point2::ONE,
                    max: size - 1.0,
                }
            } else {
                shown.grown(-1.0)
            };
            let highest = (limit.max - Point2::new(width, height)).max(limit.min);
            // Points are named above, lines below: LH and PF1 can start at the same place.
            let offset = match m.place {
                Place::Above => Point2::splat(1.6),
                Place::Free => Point2::ZERO,
                _ => Point2::new(1.6, -1.0 - height),
            };
            texts.push(Text {
                layer: m.layer,
                at: (at + offset).clamp(limit.min, highest),
                text: m.label.clone(),
                height,
                angle: 0.0,
            });
        }
        // LT, brought back on the sheet, can land on the metres it carries.
        let over = |t: &Text| Rect2 {
            min: t.at,
            max: t.at + Point2::new(font::width(&t.text, t.height), t.height),
        };
        if let Some(name) = texts.iter().find(|t| t.layer == Layer::GroundLine).map(over) {
            texts.retain(|t| t.layer != Layer::HeightScale || !over(t).overlaps(&name));
        }
        // Vanishing points the sheet is too narrow for: which way they are, and how far from the frame.
        let points = keep(Layer::VanishingPoints) && across;
        let seen = Rect2 {
            min: source.center() + (room.min - room.center()) / scale,
            max: source.center() + (room.max - room.center()) / scale,
        };
        for (at, names) in points.then(|| drawing.beyond(&seen)).into_iter().flatten() {
            let (left, y) = (at.x < seen.min.x, place(at).y);
            let (edge, inward) = if left {
                (room.min.x, 1.0)
            } else {
                (room.max.x, -1.0)
            };
            let tip = Point2::new(edge, y);
            for up in [1.2, -1.2] {
                strokes.push(Stroke {
                    layer: Layer::VanishingPoints,
                    a: tip,
                    b: tip + Point2::new(2.0 * inward, up),
                });
            }
            let frame = drawing.window;
            let away = (frame.min.x - at.x).max(at.x - frame.max.x) * scale;
            let mut foot = y + 2.0;
            for (text, height) in [(format!("à {away:.0} mm du cadre"), 2.0), (names, 3.0)] {
                let start = if left {
                    edge
                } else {
                    edge - font::width(&text, height)
                };
                texts.push(Text {
                    layer: Layer::VanishingPoints,
                    at: Point2::new(start, foot),
                    text,
                    height,
                    angle: 0.0,
                });
                foot += height + 1.2;
            }
        }
        let hand = options.layers.get(&Layer::Retouch);
        let mut freehand = Vec::new();
        for (f, over) in drawing.freehand.iter().filter_map(|f| Some((f, hand?))) {
            let strokes = f
                .points
                .windows(2)
                .filter_map(|w| area(Layer::Retouch).clip_segment([place(w[0]), place(w[1])]));
            let style = LineStyle {
                opacity: f.style.opacity * over.opacity,
                ..f.style
            };
            freehand.extend(chained(strokes).into_iter().map(|p| (p, style)));
        }
        let frame = placed(&drawing.window);
        let layers = options.layers.iter().map(|(l, s)| (*l, *s)).collect();
        Ok(Self {
            size,
            frame,
            scale,
            strokes,
            texts,
            layers,
            freehand,
            others: Vec::new(),
        })
    }

    /// The lines of a layer, each from end to end.
    pub fn paths(&self, layer: Layer) -> Vec<Vec<Point2>> {
        let strokes = self.strokes.iter().filter(|l| l.layer == layer);
        chained(strokes.map(|l| [l.a, l.b]))
    }

    pub(crate) fn texts_of(&self, layer: Layer) -> impl Iterator<Item = &Text> {
        self.texts.iter().filter(move |t| t.layer == layer)
    }

    /// The four sides of each frame.
    pub(crate) fn frame_sides(&self) -> Vec<[Point2; 2]> {
        let sides = |r: &Rect2| -> [[Point2; 2]; 4] {
            let c = [r.min, r.min.with_x(r.max.x), r.max, r.max.with_x(r.min.x)];
            std::array::from_fn(|i| [c[i], c[(i + 1) % 4]])
        };
        std::iter::once(&self.frame)
            .chain(&self.others)
            .flat_map(sides)
            .collect()
    }
}
