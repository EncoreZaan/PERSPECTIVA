//! The method of squares: the floor is cut in squares, whose diagonals run to the points at 45° on
//! the horizon, and where they cross the lines going away gives the
//! depth of every row. See `docs/CONSTRUCTION.md`.

use crate::Layer;
use crate::build::{Builder, NEAR, walls_faced};
use perspectiva_geometry::{DVec2, Line2, Point3, UprightBox, Vector3};
use perspectiva_projection::VanishingPoint;

/// Most squares along a side: beyond, the side asked for is a mistake of scale.
const MOST_CELLS: f64 = 60.0;
/// Most squares along the short side when nothing was asked for.
const MOST_CHOSEN: usize = 4;
/// How much of a square left over is accepted to have one row fewer or more than two.
const AWAY_FROM_TWO: f64 = 0.15;
/// The same for each row beyond this many along the long side.
const LONG: f64 = 6.0;
const BEYOND_LONG: f64 = 0.05;
/// A strip thinner than this part of a square is left with the one before it.
const SLIVER: f64 = 0.1;

/// The squares the volume is cut in, from its first corner. They are true squares, for their diagonals
/// to be the lines at 45° of the room; where a length does not hold a whole number of them, the last
/// row is narrower.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cells {
    /// Metres.
    pub side: f64,
    pub across: usize,
    pub deep: usize,
    pub high: usize,
}

impl Cells {
    /// Squares of `side` metres, or those that fit best with few rows.
    pub fn of(size: Vector3, side: Option<f64>) -> Self {
        let (short, long) = (size.x.min(size.y), size.x.max(size.y));
        let side = side.filter(|s| *s > 0.0).unwrap_or_else(|| {
            let badness = |n: usize| {
                let rows = long * n as f64 / short;
                let off = (rows - rows.round()).abs();
                off + AWAY_FROM_TWO * n.abs_diff(2) as f64 + BEYOND_LONG * (rows - LONG).max(0.0)
            };
            let best = (1..=MOST_CHOSEN).min_by(|a, b| badness(*a).total_cmp(&badness(*b)));
            short / best.unwrap_or(1) as f64
        });
        let side = side.max(long.max(size.z) / MOST_CELLS);
        let count = |length: f64| cuts(length, side).len() - 1;
        Self {
            side,
            across: count(size.x),
            deep: count(size.y),
            high: count(size.z),
        }
    }

    /// Whether whole squares fill the floor.
    pub fn whole(&self, size: Vector3) -> bool {
        let off = |length: f64, n: usize| (length - self.side * n as f64).abs() < 1e-6;
        off(size.x, self.across) && off(size.y, self.deep)
    }
}

/// Where the squares end along a length, both ends included.
pub(crate) fn cuts(length: f64, side: f64) -> Vec<f64> {
    let whole = (length / side).floor() as usize;
    let mut all: Vec<f64> = (0..=whole).map(|i| i as f64 * side).collect();
    while all.len() > 1 && all.last().is_some_and(|l| length - l < SLIVER * side) {
        all.pop();
    }
    all.push(length);
    all
}

/// The lines between the squares of a face, its outline included.
pub(crate) fn between(face: DVec2, side: f64) -> Vec<[DVec2; 2]> {
    let ups = cuts(face.x, side).into_iter();
    let ups = ups.map(|x| [DVec2::new(x, 0.0), DVec2::new(x, face.y)]);
    let levels = cuts(face.y, side).into_iter();
    let levels = levels.map(|y| [DVec2::new(0.0, y), DVec2::new(face.x, y)]);
    ups.chain(levels).collect()
}

/// The diagonals of all of them, those that follow each other in one line: one way, then the other.
pub(crate) fn across_cells(face: DVec2, side: f64) -> [Vec<[DVec2; 2]>; 2] {
    let long = |s: &[DVec2; 2]| s[1].x - s[0].x > SLIVER * side;
    let below = (face.y / side).ceil() as i32;
    let right = (face.x / side).ceil() as i32;
    let rising = (-below..=right).map(|k| f64::from(k) * side).map(|x| {
        let (from, to) = (x.max(0.0), face.x.min(x + face.y));
        [DVec2::new(from, from - x), DVec2::new(to, to - x)]
    });
    let falling = (0..=below + right).map(|k| f64::from(k) * side).map(|x| {
        let (from, to) = ((x - face.y).max(0.0), face.x.min(x));
        [DVec2::new(from, x - from), DVec2::new(to, x - to)]
    });
    [rising.filter(long).collect(), falling.filter(long).collect()]
}

impl Builder<'_> {
    /// A line of the floor or of the ceiling, carried to its vanishing point when that is within
    /// `reach` of the picture, and across the whole picture otherwise.
    fn carried(&mut self, layer: Layer, p: Point3, q: Point3, reach: f64) {
        if let Some(VanishingPoint::Finite(v)) = self.projector.vanishing_point(q - p)
            && v.distance(self.window.center()) <= reach
        {
            self.run_to_vanishing_point(layer, p, q);
            return;
        }
        let line = self.projector.project_segment(p, q);
        let line = line.and_then(|[a, b]| Line2::through(a, b));
        if let Some(s) = line.and_then(|l| l.clip(&self.window)) {
            self.line(layer, s, None);
        }
    }

    pub fn squares(
        &mut self,
        volume: &UprightBox,
        interior: bool,
        cells: Cells,
        vanishing: &[VanishingPoint; 3],
    ) {
        let size = volume.size;
        let eye = self.projector.eye();
        let centre = self.window.center();
        // No farther than the sheet already goes, or than a large sheet would.
        let reach = vanishing[..2]
            .iter()
            .filter_map(|v| v.finite())
            .map(|v| v.distance(centre))
            .fold(NEAR * self.window.size().x, f64::max);

        let mut faces = vec![0.0];
        if (eye.z > volume.origin.z + size.z) != interior {
            faces.push(size.z);
        }
        for z in faces {
            let floor = size.truncate();
            let place = |s: [DVec2; 2]| s.map(|c| volume.point(c.extend(z)));
            for [p, q] in between(floor, cells.side).into_iter().map(place) {
                self.carried(Layer::Squares, p, q, reach);
            }
            for [p, q] in across_cells(floor, cells.side).into_iter().flatten().map(place) {
                self.carried(Layer::SquareDiagonals, p, q, reach);
            }
        }
        for (origin, along) in walls_faced(volume, interior, eye) {
            let wall = DVec2::new(along.length(), size.z);
            let along = along.normalize_or_zero();
            let place = |s: [DVec2; 2]| s.map(|c| volume.point(origin + along * c.x + Vector3::Z * c.y));
            for [p, q] in between(wall, cells.side).into_iter().map(place) {
                self.segment(Layer::Squares, p, q, None);
            }
            for [p, q] in across_cells(wall, cells.side).into_iter().flatten().map(place) {
                self.segment(Layer::SquareDiagonals, p, q, None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_are_few_and_fit() {
        let of = |x, y, z, side| {
            let c = Cells::of(Vector3::new(x, y, z), side);
            (c.side, [c.across, c.deep, c.high])
        };
        // The room of the usual example, 8 m by 6 m under 4.80 m; the one a project starts with.
        assert_eq!(of(8.0, 6.0, 4.8, None), (2.0, [4, 3, 3]));
        assert_eq!(of(6.0, 8.0, 4.8, None), (2.0, [3, 4, 3]));
        assert_eq!(of(5.0, 4.0, 2.5, None), (1.0, [5, 4, 3]));
        assert_eq!(of(1.0, 1.0, 1.0, None), (0.5, [2, 2, 2]));
        assert_eq!(of(4.0, 3.5, 2.5, Some(1.0)), (1.0, [4, 4, 3]));
        assert_eq!(of(4.0, 3.0, 2.5, Some(100.0)), (100.0, [1, 1, 1]));
        // Five centimetres over are left with the last row.
        assert_eq!(of(3.05, 2.0, 2.0, Some(1.0)).1, [3, 2, 2]);
        // A corridor keeps few squares across however long it is.
        assert_eq!(of(1.0, 12.0, 2.5, None).1[..2], [1, 12]);
        // A side of a millimetre is a mistake.
        assert_eq!(of(6.0, 3.0, 2.0, Some(1e-3)).1[0], 60);
    }

    #[test]
    fn diagonals_go_through_every_square_once_each_way() {
        for (w, h) in [
            (1.0, 1.0),
            (3.0, 2.0),
            (2.0, 3.0),
            (5.0, 5.0),
            (1.0, 7.0),
            (2.5, 3.0),
            (4.2, 1.6),
        ] {
            let ways = across_cells(DVec2::new(w, h), 1.0);
            // Where they cut the middle of every square, known without them: once each way.
            let lines = between(DVec2::new(w, h), 1.0);
            assert!(lines.iter().flatten().all(|p| p.x <= w && p.y <= h));
            for (i, j) in (0..w as usize).flat_map(|i| (0..h as usize).map(move |j| (i, j))) {
                let middle = DVec2::new(i as f64 + 0.5, j as f64 + 0.5);
                for way in &ways {
                    let through = |s: &&[DVec2; 2]| (s[1] - s[0]).perp_dot(middle - s[0]).abs() < 1e-9;
                    assert_eq!(way.iter().filter(through).count(), 1, "{w} {h}: {middle}");
                }
            }
            for [a, b] in ways.iter().flatten() {
                assert!(((b.x - a.x).abs() - (b.y - a.y).abs()).abs() < 1e-12);
                for p in [a, b] {
                    assert!((0.0..=w).contains(&p.x) && (-1e-12..=h + 1e-12).contains(&p.y));
                }
            }
        }
    }
}
