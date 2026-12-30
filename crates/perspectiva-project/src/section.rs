use crate::{Document, ProjectError, invalid, within};
use perspectiva_geometry::{Plane3, Point2, Point3, Vector3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Nearer than this to a cut, the eye is on neither side, metres.
const ON: f64 = 0.01;

/// A plane a view is cut open by, wherever the person wants it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Section {
    /// Identifier of the view it cuts.
    pub view: String,
    /// A point of the plane, metres.
    pub through: [f64; 3],
    /// Square to the plane, towards the part kept.
    pub kept: [f64; 3],
}

impl Section {
    pub fn plane(&self) -> Option<Plane3> {
        Plane3::through(Point3::from_array(self.through), Vector3::from_array(self.kept))
    }

    /// Whether it is level, as the floors are.
    pub fn is_level(&self) -> bool {
        let n = Vector3::from_array(self.kept).normalize_or(Vector3::Z);
        n.z.abs() > 1.0 - 1e-9
    }

    /// Keeps the other part.
    pub fn turn(&mut self) {
        self.kept = self.kept.map(|v| 0.0 - v);
    }

    /// Moves it square to itself, towards the part kept.
    pub fn slide(&mut self, by: f64) {
        let n = Vector3::from_array(self.kept).normalize_or_zero();
        self.through = (Point3::from_array(self.through) + n * by).to_array();
    }

    /// Moves it square to itself up to a point.
    pub fn slide_to(&mut self, p: Point3) {
        if let Some(plane) = self.plane() {
            self.slide(plane.signed_distance(p));
        }
    }

    pub(crate) fn check(&self) -> Result<(), ProjectError> {
        for v in self.through.iter().chain(&self.kept) {
            within("a cut", *v, -60_000.0, 60_000.0)?;
        }
        if self.plane().is_none() {
            return invalid("a cut has no direction to keep");
        }
        Ok(())
    }
}

impl Document {
    /// The cuts of the view drawn, with their rank in the project.
    pub fn cuts(&self) -> impl Iterator<Item = (usize, &Section)> {
        self.sections
            .iter()
            .enumerate()
            .filter(|(_, s)| self.is_on(&s.view))
    }

    /// Cuts the view drawn along a line of the plan, from floor to roof. What lies beyond, seen from
    /// the eye, is kept.
    pub fn cut_along(&mut self, a: Point2, b: Point2) -> Result<(), ProjectError> {
        let section = self.section_along(a, b)?;
        self.sections.push(section);
        Ok(())
    }

    /// The cut [`Document::cut_along`] adds.
    pub fn section_along(&self, a: Point2, b: Point2) -> Result<Section, ProjectError> {
        let Some(n) = (b - a).perp().try_normalize() else {
            return invalid("a cut needs two different points");
        };
        let o = &self.observer;
        let (eye, target) = ((o.eye() - a).dot(n), (o.target() - a).dot(n));
        // On the line, one looks at what is to be kept.
        let away = if eye.abs() > ON { -eye } else { target };
        let kept = if away < 0.0 { -n } else { n };
        Ok(Section {
            view: self.view.clone(),
            through: a.extend(o.floor).to_array(),
            // Nothing is added but the sign of a zero.
            kept: (kept.extend(0.0) + Vector3::ZERO).to_array(),
        })
    }

    /// Cuts the view drawn at a height, metres. What is above goes, as in a plan.
    pub fn cut_at_height(&mut self, height: f64) {
        let o = &self.observer;
        self.sections.push(Section {
            view: self.view.clone(),
            through: [o.x, o.y, height],
            kept: [0.0, 0.0, -1.0],
        });
    }
}
