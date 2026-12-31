//! From a scene and an observer to a technical drawing: contours, vanishing points and the
//! construction lines that let someone redraw it by hand.
//!
//! Every line comes from projecting something that exists in space (an edge, a grid line on a wall,
//! a diagonal of the floor) or from a vanishing point calculated from its direction. Nothing is
//! placed for looks. The result is plain data in millimetres on the picture plane, which the
//! interface shows and the exporters write.

mod annotate;
mod build;
mod layer;
mod names;
mod objects;
mod setup;
mod shadows;
mod shapes;
mod sketch;
mod squares;
mod stages;
mod station;
mod touch;
mod viewport;

pub use annotate::{Dimension, Note, Retouch, RetouchKind, by_width, natural_offset};
pub use build::{ConstructionOptions, build};
pub use layer::{Color, Group, Layer, Level, LineStyle, Palette, Styles};
pub use objects::Setting;
pub use perspectiva_scene::Circle;
pub use perspectiva_visibility::Light;
pub use setup::{Named, setup_plan, setup_profile};
pub use shadows::Lighting;
pub use shapes::outline;
pub use squares::Cells;
pub use stages::{MOST_OBJECTS, Part, Stage, Stages};
pub use station::metres;
pub use touch::{Touched, flowing, simplified};
pub use viewport::observer_marks;

use perspectiva_geometry::{Point2, Point3, Rect2};
use perspectiva_projection::{PerspectiveKind, VanishingPoint};

/// Height of the names of points and lines, millimetres on paper.
pub const TEXT_HEIGHT: f64 = 3.0;

/// A straight stroke, in picture millimetres (origin at the principal point, y up). Strokes of a
/// layer that follow each other end to end are one line: curves are drawn so.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub layer: Layer,
    pub a: Point2,
    pub b: Point2,
    /// The scene object it is an edge of, if any. For what was drawn by hand, its rank in the list it
    /// was given in.
    pub object: Option<usize>,
}

/// Where a text is, from its point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Names a point, marked with a cross.
    Above,
    /// The same, for a second name at a place where there is one already.
    Below,
    /// Names the line that starts there.
    Line,
    /// Written over a line, centred on the point, at this angle in radians.
    Along(f64),
    /// Starts at the point.
    Free,
}

/// A text at a point.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub layer: Layer,
    pub at: Point2,
    pub label: String,
    pub place: Place,
    /// Millimetres on paper; of the picture for the sketch, whose texts keep their place in it.
    pub height: f64,
    /// For a dimension or a note, its rank in the list it was given in.
    pub object: Option<usize>,
}

impl Mark {
    /// Whether a cross marks the point.
    pub fn cross(&self) -> bool {
        matches!(self.place, Place::Above | Place::Below)
    }

    /// Whether the edges of the walls run to it: PF1, PF2 and PF3, and not the points of their diagonals.
    pub fn of_walls(&self) -> bool {
        self.layer == Layer::VanishingPoints && ["PF1", "PF2", "PF3"].contains(&self.label.as_str())
    }

    /// Whether it names a line that goes on, and stays in sight when the end of the line is not.
    pub fn follows(&self) -> bool {
        self.place == Place::Line && self.layer != Layer::HeightScale
    }

    /// Its height on a sheet where a picture millimetre takes `scale`.
    pub fn height_at(&self, scale: f64) -> f64 {
        if self.layer.is_of_sketch() {
            self.height * scale
        } else {
            self.height
        }
    }
}

/// A stroke made by hand, with a style of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Freehand {
    pub points: Vec<Point2>,
    pub style: LineStyle,
    /// Rank of the retouch it comes from: a stroke rubbed through is in several pieces.
    pub rank: usize,
}

/// A finished drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    /// The picture's frame. Contours stop at it, construction lines may go on to their point.
    pub window: Rect2,
    /// What the sketch takes beside it, if there is one: no other line goes through it.
    pub sketch: Option<Rect2>,
    pub kind: PerspectiveKind,
    /// Vanishing points of the volume's width, depth and height.
    pub vanishing: [VanishingPoint; 3],
    pub lines: Vec<Line>,
    pub marks: Vec<Mark>,
    /// Strokes made by hand, over everything else.
    pub freehand: Vec<Freehand>,
    /// Corners seen in the picture, with their place in space: what a dimension can be taken from.
    pub corners: Vec<(Point2, Point3)>,
    /// Distance from the eye to the plane whose measurements are true, metres.
    pub picture_plane: f64,
    /// Picture millimetres for a metre on that plane.
    pub scale: f64,
    /// Foot of the upright on that plane, from which objects are measured.
    pub true_corner: Option<Point3>,
    /// The objects set up one by one, by rank in the scene, in the order one would.
    pub constructed: Vec<usize>,
}

impl Drawing {
    pub fn layer(&self, layer: Layer) -> impl Iterator<Item = &Line> {
        self.lines.iter().filter(move |l| l.layer == layer)
    }

    pub fn mark(&self, label: &str) -> Option<&Mark> {
        self.marks.iter().find(|m| m.label == label)
    }

    /// The vanishing points beyond the left and the right side of `area`, at a height that is in it: the
    /// nearest place of each side, with the names of what is there.
    pub fn beyond(&self, area: &Rect2) -> Vec<(Point2, String)> {
        let points = self.marks.iter().filter(|m| m.layer == Layer::VanishingPoints);
        let points = points.filter(|m| (area.min.y..=area.max.y).contains(&m.at.y));
        let points: Vec<&Mark> = points.collect();
        let side = |left: bool| {
            let out = |m: &&&Mark| {
                if left {
                    m.at.x < area.min.x
                } else {
                    m.at.x > area.max.x
                }
            };
            let out = points.iter().filter(out);
            let at = out
                .clone()
                .map(|m| m.at)
                .min_by(|a, b| a.x.abs().total_cmp(&b.x.abs()))?;
            let names: Vec<&str> = out
                .filter(|m| m.at.distance(at) < 1e-6)
                .map(|m| m.label.as_str())
                .collect();
            Some((at, names.join(" = ")))
        };
        [true, false].into_iter().filter_map(side).collect()
    }

    /// The frame, with the plan over it and the sketch beside it if they are among the layers shown.
    /// Not a sketch made large to be read among the vanishing points: the frame would be lost beside it.
    pub fn framed(&self, shown: impl Fn(Layer) -> bool) -> Rect2 {
        let width = self.window.size().x;
        let small = self.sketch.is_some_and(|r| r.size().x < 1.3 * width);
        self.extent(|l| (l == Layer::PlanView || l.is_of_sketch() && small) && shown(l))
    }

    /// The smallest rectangle holding the frame and the lines and marks on the layers kept. The horizon
    /// and the ground line go on as far as there is paper: they are held for their height alone. A point
    /// much farther than those of the volume, as that of an object hardly turned to the picture, is not
    /// gone to: everything else would be lost.
    pub fn extent(&self, keep: impl Fn(Layer) -> bool) -> Rect2 {
        let own = self.vanishing.iter().filter_map(|v| v.finite());
        let far = own.fold(self.window.grown(1.2 * self.window.size().x), |r, p| {
            r.including(p)
        });
        let held = |layer: Layer, p: Point2| match layer {
            Layer::Horizon | Layer::GroundLine => p.with_x(p.x.clamp(self.window.min.x, self.window.max.x)),
            Layer::ObjectVanishing | Layer::Slopes | Layer::ProjectionGuides | Layer::Measuring => {
                p.clamp(far.min, far.max)
            }
            _ => p,
        };
        let ends = self.lines.iter().filter(|l| keep(l.layer));
        let ends = ends.flat_map(|l| [l.a, l.b].map(|p| held(l.layer, p)));
        let marks = self.marks.iter().filter(|m| keep(m.layer));
        let marks = marks.map(|m| held(m.layer, m.at));
        let hand = self.freehand.iter().filter(|_| keep(Layer::Retouch));
        let hand = hand.flat_map(|f| f.points.iter().copied());
        let sketch = self.sketch.filter(|_| keep(Layer::Sketch));
        let sketch = sketch.into_iter().flat_map(|r| [r.min, r.max]);
        ends.chain(marks)
            .chain(hand)
            .chain(sketch)
            .fold(self.window, |r, p| r.including(p))
    }
}
