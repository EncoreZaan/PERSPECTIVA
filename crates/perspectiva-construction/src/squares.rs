//! The method of squares: the floor is cut in cells as square as its sides allow, the diagonals of the
//! cells run to points of their own on the horizon, and where they cross the lines going away gives the
//! depth of every row. See `docs/CONSTRUCTION.md`.

use crate::build::{Builder, NEAR, walls_faced};
use crate::{Layer, Place};
use perspectiva_geometry::{DVec2, Line2, Point2, Point3, UprightBox, Vector3};
use perspectiva_projection::VanishingPoint;

/// Most cells along a side: beyond, the side asked for is a mistake of scale.
const MOST_CELLS: f64 = 60.0;
/// Most cells along the short side when nothing was asked for.
const MOST_CHOSEN: usize = 4;
/// How much squareness is given up to have one row fewer or more than two.
const AWAY_FROM_TWO: f64 = 0.15;
/// The same for each row beyond this many along the long side.
const LONG: usize = 6;
const BEYOND_LONG: f64 = 0.05;

/// How many cells each side of the volume is cut in. All cells of a face are the same, for their
/// diagonals to share one vanishing point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cells {
    pub across: usize,
    pub deep: usize,
    pub high: usize,
}

fn count(length: f64, side: f64) -> usize {
    (length / side).round().clamp(1.0, MOST_CELLS) as usize
}

impl Cells {
    /// Cells of about `side` metres, or the squarest ones that make few rows.
    pub fn of(size: Vector3, side: Option<f64>) -> Self {
        let side = side.filter(|s| *s > 0.0).unwrap_or_else(|| {
            let (short, long) = (size.x.min(size.y), size.x.max(size.y));
            let badness = |n: usize| {
                let side = short / n as f64;
                let rows = count(long, side);
                let off = (long / rows as f64 / side).ln().abs();
                off + AWAY_FROM_TWO * n.abs_diff(2) as f64 + BEYOND_LONG * rows.saturating_sub(LONG) as f64
            };
            let best = (1..=MOST_CHOSEN).min_by(|a, b| badness(*a).total_cmp(&badness(*b)));
            short / best.unwrap_or(1) as f64
        });
        Self {
            across: count(size.x, side),
            deep: count(size.y, side),
            high: count(size.z, side),
        }
    }
}

/// The lines between `m` by `n` cells, their outline included; a cell is one unit.
pub(crate) fn between(m: usize, n: usize) -> Vec<[DVec2; 2]> {
    let (w, h) = (m as f64, n as f64);
    let ups = (0..=m).map(|i| [DVec2::new(i as f64, 0.0), DVec2::new(i as f64, h)]);
    let levels = (0..=n).map(|j| [DVec2::new(0.0, j as f64), DVec2::new(w, j as f64)]);
    ups.chain(levels).collect()
}

/// The diagonals of all of them, those that follow each other in one line: one way, then the other.
pub(crate) fn across_cells(m: usize, n: usize) -> [Vec<[DVec2; 2]>; 2] {
    let starts = (0..m).map(|i| (i, 0)).chain((1..n).map(|j| (0, j)));
    let rising: Vec<[DVec2; 2]> = starts
        .map(|(i, j)| {
            let from = DVec2::new(i as f64, j as f64);
            [from, from + (m - i).min(n - j) as f64]
        })
        .collect();
    let mirrored = |p: DVec2| DVec2::new(m as f64 - p.x, p.y);
    let falling = rising.iter().map(|s| s.map(mirrored)).collect();
    [rising, falling]
}

impl Builder<'_> {
    /// A line of the floor or of the ceiling, carried to its vanishing point when that is within
    /// `reach` of the picture, and across the whole picture otherwise. Tells which.
    fn carried(&mut self, layer: Layer, p: Point3, q: Point3, reach: f64) -> Option<Point2> {
        if let Some(VanishingPoint::Finite(v)) = self.projector.vanishing_point(q - p)
            && v.distance(self.window.center()) <= reach
        {
            self.run_to_vanishing_point(layer, p, q);
            return Some(v);
        }
        let line = self.projector.project_segment(p, q);
        let line = line.and_then(|[a, b]| Line2::through(a, b));
        if let Some(s) = line.and_then(|l| l.clip(&self.window)) {
            self.line(layer, s, None);
        }
        None
    }

    pub fn squares(
        &mut self,
        volume: &UprightBox,
        interior: bool,
        cells: Cells,
        vanishing: &[VanishingPoint; 3],
    ) {
        let size = volume.size;
        let (m, n) = (cells.across, cells.deep);
        let cell = Vector3::new(size.x / m as f64, size.y / n as f64, size.z / cells.high as f64);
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
        let mut points: Vec<Point2> = Vec::new();
        for z in faces {
            let place = |s: [DVec2; 2]| s.map(|c| volume.point(Vector3::new(c.x * cell.x, c.y * cell.y, z)));
            for [p, q] in between(m, n).into_iter().map(place) {
                self.carried(Layer::Squares, p, q, reach);
            }
            for way in across_cells(m, n) {
                let mut found = None;
                for [p, q] in way.into_iter().map(place) {
                    found = self.carried(Layer::SquareDiagonals, p, q, reach).or(found);
                }
                points.extend(found.filter(|_| z == 0.0));
            }
        }
        for (origin, along) in walls_faced(volume, interior, eye) {
            let wide = if along.x > along.y { m } else { n };
            let (u, v) = (along / wide as f64, Vector3::Z * cell.z);
            let place = |s: [DVec2; 2]| s.map(|c| volume.point(origin + u * c.x + v * c.y));
            for [p, q] in between(wide, cells.high).into_iter().map(place) {
                self.segment(Layer::Squares, p, q, None);
            }
            for [p, q] in across_cells(wide, cells.high).into_iter().flatten().map(place) {
                self.segment(Layer::SquareDiagonals, p, q, None);
            }
        }
        points.sort_by(|a, b| a.x.total_cmp(&b.x));
        for (p, label) in points.into_iter().zip(["Dc1", "Dc2"]) {
            self.mark(Layer::SquareDiagonals, p, label, Place::Below);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_nearly_square_and_few() {
        let of = |x, y, z, side| {
            let c = Cells::of(Vector3::new(x, y, z), side);
            [c.across, c.deep, c.high]
        };
        // The room of the usual example: 8 m by 6 m under 4.80 m.
        assert_eq!(of(8.0, 6.0, 4.8, None), [3, 2, 2]);
        assert_eq!(of(6.0, 8.0, 4.8, None), [2, 3, 2]);
        assert_eq!(of(1.0, 1.0, 1.0, None), [2, 2, 2]);
        assert_eq!(of(4.0, 3.0, 2.5, Some(1.0)), [4, 3, 3]);
        assert_eq!(of(4.0, 3.0, 2.5, Some(100.0)), [1, 1, 1]);
        // A corridor keeps square cells however long it is.
        assert_eq!(of(1.0, 12.0, 2.5, None)[..2], [1, 12]);
    }

    #[test]
    fn diagonals_go_through_every_cell_once_each_way() {
        for (m, n) in [(1, 1), (3, 2), (2, 3), (5, 5), (1, 7)] {
            let ways = across_cells(m, n);
            for way in &ways {
                let cells: f64 = way.iter().map(|[a, b]| (b.y - a.y).abs()).sum();
                assert!((cells - (m * n) as f64).abs() < 1e-12);
            }
            for [a, b] in ways.iter().flatten() {
                assert!(((b.x - a.x).abs() - (b.y - a.y).abs()).abs() < 1e-12);
                for p in [a, b] {
                    assert!((0.0..=m as f64).contains(&p.x) && (0.0..=n as f64).contains(&p.y));
                }
            }
        }
    }
}
