use crate::{Point2, clip_linear};
use glam::DVec2;

/// An axis-aligned rectangle of a drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect2 {
    pub min: Point2,
    pub max: Point2,
}

/// An infinite line of a drawing; `direction` is a unit vector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line2 {
    pub point: Point2,
    pub direction: DVec2,
}

impl Line2 {
    pub fn through(a: Point2, b: Point2) -> Option<Self> {
        Some(Self {
            point: a,
            direction: (b - a).try_normalize()?,
        })
    }

    pub fn distance(&self, p: Point2) -> f64 {
        self.direction.perp_dot(p - self.point).abs()
    }

    /// The part of the line inside `rect`.
    pub fn clip(&self, rect: &Rect2) -> Option<[Point2; 2]> {
        // Long enough to cross the rectangle from the line's point nearest to its centre.
        let centre = self.point + self.direction * self.direction.dot(rect.center() - self.point);
        let reach = rect.size().length() + 1.0;
        rect.clip_segment([centre - self.direction * reach, centre + self.direction * reach])
    }
}

impl Rect2 {
    pub fn centered(center: Point2, size: DVec2) -> Self {
        Self {
            min: center - size / 2.0,
            max: center + size / 2.0,
        }
    }

    pub fn size(&self) -> DVec2 {
        self.max - self.min
    }

    pub fn center(&self) -> Point2 {
        (self.min + self.max) / 2.0
    }

    pub fn contains(&self, p: Point2) -> bool {
        p.cmpge(self.min).all() && p.cmple(self.max).all()
    }

    pub fn including(&self, p: Point2) -> Self {
        Self {
            min: self.min.min(p),
            max: self.max.max(p),
        }
    }

    pub fn grown(&self, by: f64) -> Self {
        Self {
            min: self.min - by,
            max: self.max + by,
        }
    }

    pub fn overlaps(&self, o: &Self) -> bool {
        self.min.cmple(o.max).all() && o.min.cmple(self.max).all()
    }

    /// The part of a segment inside the rectangle (Liang–Barsky).
    pub fn clip_segment(&self, [a, b]: [Point2; 2]) -> Option<[Point2; 2]> {
        let mut r = [0.0, 1.0];
        r = clip_linear(r, a.x - self.min.x, b.x - self.min.x)?;
        r = clip_linear(r, self.max.x - a.x, self.max.x - b.x)?;
        r = clip_linear(r, a.y - self.min.y, b.y - self.min.y)?;
        r = clip_linear(r, self.max.y - a.y, self.max.y - b.y)?;
        Some([a.lerp(b, r[0]), a.lerp(b, r[1])])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNIT: Rect2 = Rect2 {
        min: DVec2::ZERO,
        max: DVec2::ONE,
    };

    #[test]
    fn segments_are_clipped() {
        let p = |x, y| Point2::new(x, y);
        assert_eq!(
            UNIT.clip_segment([p(-1.0, 0.5), p(3.0, 0.5)]),
            Some([p(0.0, 0.5), p(1.0, 0.5)])
        );
        assert_eq!(UNIT.clip_segment([p(-1.0, 2.0), p(3.0, 2.0)]), None);
        // Crosses both bands but misses the corner.
        assert_eq!(UNIT.clip_segment([p(-1.0, 0.5), p(0.5, 2.0)]), None);
        assert_eq!(
            UNIT.clip_segment([p(0.2, 0.2), p(0.3, 0.4)]),
            Some([p(0.2, 0.2), p(0.3, 0.4)])
        );
    }

    #[test]
    fn far_away_line_points_still_clip() {
        let line = Line2 {
            point: Point2::new(-1e6, 0.25),
            direction: DVec2::X,
        };
        let [a, b] = line.clip(&UNIT).unwrap();
        assert!((a - Point2::new(0.0, 0.25)).length() < 1e-9 && (b - Point2::new(1.0, 0.25)).length() < 1e-9);
    }
}
