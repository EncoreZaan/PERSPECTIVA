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
    /// Millimetres on paper.
    pub height: f64,
    /// For a dimension or a note, its rank in the list it was given in.
    pub object: Option<usize>,
}

impl Mark {
    /// Whether a cross marks the point.
    pub fn cross(&self) -> bool {
        matches!(self.place, Place::Above | Place::Below)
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

    /// The frame, and the plan over it if there is one among the layers shown.
    pub fn framed(&self, shown: impl Fn(Layer) -> bool) -> Rect2 {
        self.extent(|l| l == Layer::PlanView && shown(l))
    }

    /// The smallest rectangle holding the frame and the lines and marks on the layers kept.
    pub fn extent(&self, keep: impl Fn(Layer) -> bool) -> Rect2 {
        let ends = self
            .lines
            .iter()
            .filter(|l| keep(l.layer))
            .flat_map(|l| [l.a, l.b]);
        let marks = self.marks.iter().filter(|m| keep(m.layer)).map(|m| m.at);
        let hand = self.freehand.iter().filter(|_| keep(Layer::Retouch));
        let hand = hand.flat_map(|f| f.points.iter().copied());
        ends.chain(marks)
            .chain(hand)
            .fold(self.window, |r, p| r.including(p))
    }
}
