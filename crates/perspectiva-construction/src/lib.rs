//! From a scene and an observer to a technical drawing: contours, vanishing points and the
//! construction lines that let someone redraw it by hand.
//!
//! Every line comes from projecting something that exists in space (an edge, a grid line on a wall,
//! a diagonal of the floor) or from a vanishing point calculated from its direction. Nothing is
//! placed for looks. The result is plain data in millimetres on the picture plane, which the
//! interface shows and the exporters write.

mod build;
mod layer;
mod viewport;

pub use build::{ConstructionOptions, build};
pub use layer::{Color, Layer, Level, LineStyle, Styles};
pub use viewport::observer_marks;

use perspectiva_geometry::{Point2, Rect2};
use perspectiva_projection::{PerspectiveKind, VanishingPoint};

/// A straight stroke, in picture millimetres (origin at the principal point, y up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub layer: Layer,
    pub a: Point2,
    pub b: Point2,
    /// The scene object it is an edge of, if any.
    pub object: Option<usize>,
}

/// A labelled point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub layer: Layer,
    pub at: Point2,
    pub label: &'static str,
    /// Whether to draw a cross: labels of lines have none.
    pub cross: bool,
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
    /// Distance from the eye to the plane whose measurements are true, metres.
    pub picture_plane: f64,
    /// Picture millimetres for a metre on that plane.
    pub scale: f64,
}

impl Drawing {
    pub fn layer(&self, layer: Layer) -> impl Iterator<Item = &Line> {
        self.lines.iter().filter(move |l| l.layer == layer)
    }

    pub fn mark(&self, label: &str) -> Option<&Mark> {
        self.marks.iter().find(|m| m.label == label)
    }

    /// The smallest rectangle holding the frame and the lines and marks on the layers kept.
    pub fn extent(&self, keep: impl Fn(Layer) -> bool) -> Rect2 {
        let ends = self
            .lines
            .iter()
            .filter(|l| keep(l.layer))
            .flat_map(|l| [l.a, l.b]);
        let marks = self.marks.iter().filter(|m| keep(m.layer)).map(|m| m.at);
        ends.chain(marks).fold(self.window, |r, p| r.including(p))
    }
}
