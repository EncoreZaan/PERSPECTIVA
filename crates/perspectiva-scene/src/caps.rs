//! The faces a cutting plane gives to the solids it goes through. Models are made of surfaces:
//! without them, one would look into a wall cut open and see its far side.
//!
//! The outline an object leaves on the plane is a set of segments. The plane is divided in bands
//! between the heights of their ends; in a band no segment begins or ends, so that across it one is
//! by turns out of the solid and in it. A band where the count is odd is that of a surface which
//! encloses nothing: it is left open. No outline has to be put in order, and faces two solids share,
//! met twice, change nothing. Parts of an object that do not touch are filled each on its own, for one
//! put in another not to be taken for a hole.

use crate::{Object, Scene, weld};
use perspectiva_geometry::{LENGTH_TOLERANCE, Plane3, Point2, Point3, clip_polygon};
use std::collections::BTreeMap;

/// Ends nearer than this are at one height, metres.
const SAME: f64 = 1e-7;

/// Which part of the mesh each triangle belongs to: those joined by corners are one.
fn parts(triangles: &[[u32; 3]], corners: usize) -> Vec<usize> {
    let mut above: Vec<usize> = (0..corners).collect();
    fn top(above: &mut [usize], mut i: usize) -> usize {
        while above[i] != i {
            above[i] = above[above[i]];
            i = above[i];
        }
        i
    }
    for [a, b, c] in triangles.iter().map(|t| t.map(|i| i as usize)) {
        let a = top(&mut above, a);
        for other in [b, c] {
            let other = top(&mut above, other);
            above[other] = a;
        }
    }
    triangles.iter().map(|t| top(&mut above, t[0] as usize)).collect()
}

/// Two directions of a plane, at right angles.
fn axes(p: &Plane3) -> [Point3; 2] {
    // Bands then follow the floors, which are what a building has most of.
    let u = Point3::Z.cross(p.normal).try_normalize().unwrap_or(Point3::X);
    [u, p.normal.cross(u)]
}

/// The inside of an outline, in triangles.
fn fill(segments: &[[Point2; 2]]) -> Vec<[Point2; 3]> {
    let mut heights: Vec<f64> = segments.iter().flatten().map(|p| p.y).collect();
    heights.sort_by(f64::total_cmp);
    heights.dedup_by(|b, a| *b - *a < SAME);
    let mut upright: Vec<[Point2; 2]> = segments
        .iter()
        .map(|[a, b]| if a.y < b.y { [*a, *b] } else { [*b, *a] })
        .filter(|[a, b]| b.y - a.y > SAME)
        .collect();
    upright.sort_by(|a, b| a[0].y.total_cmp(&b[0].y));
    let across = |s: [Point2; 2], y: f64| {
        let t = ((y - s[0].y) / (s[1].y - s[0].y)).clamp(0.0, 1.0);
        s[0].lerp(s[1], t)
    };
    let mut out = Vec::new();
    let mut close = |[left, right]: [usize; 2], from: f64, to: f64, upright: &[[Point2; 2]]| {
        let [a, b] = [left, right].map(|i| across(upright[i], from));
        let [c, d] = [right, left].map(|i| across(upright[i], to));
        out.extend([[a, b, c], [a, c, d]]);
    };
    // Between which two segments the solid is, and from which height on.
    let mut open: BTreeMap<[usize; 2], f64> = BTreeMap::new();
    let mut here: Vec<usize> = Vec::new();
    let mut next = 0;
    for band in heights.windows(2) {
        let [low, high] = [band[0], band[1]];
        let middle = (low + high) / 2.0;
        while next < upright.len() && upright[next][0].y < middle {
            here.push(next);
            next += 1;
        }
        here.retain(|i| upright[*i][1].y > middle);
        here.sort_by(|a, b| {
            let at = |i: usize| across(upright[i], middle).x;
            at(*a).total_cmp(&at(*b)).then(a.cmp(b))
        });
        let now: Vec<[usize; 2]> = if here.len().is_multiple_of(2) {
            here.as_chunks().0.to_vec()
        } else {
            Vec::new()
        };
        open.retain(|pair, from| {
            let on = now.contains(pair);
            if !on {
                close(*pair, *from, low, &upright);
            }
            on
        });
        for pair in now {
            open.entry(pair).or_insert(low);
        }
    }
    if let Some(top) = heights.last() {
        for (pair, from) in open {
            close(pair, from, *top, &upright);
        }
    }
    out
}

impl Object {
    /// The faces these planes give it, each kept to what the others leave.
    fn caps(&self, planes: &[&Plane3]) -> Vec<[Point3; 3]> {
        let (corners, renamed) = weld(&self.mesh.positions, 10.0 * LENGTH_TOLERANCE);
        let triangles: Vec<[u32; 3]> = self
            .mesh
            .triangles
            .iter()
            .map(|t| t.map(|i| renamed.get(i as usize).copied().unwrap_or_default()))
            .collect();
        let parts = parts(&triangles, corners.len());
        let mut out = Vec::new();
        for (k, plane) in planes.iter().enumerate() {
            let [u, v] = axes(plane);
            let origin = plane.normal * plane.signed_distance(Point3::ZERO) * -1.0;
            let flat = |p: Point3| Point2::new((p - origin).dot(u), (p - origin).dot(v));
            let distance: Vec<f64> = corners.iter().map(|c| plane.signed_distance(*c)).collect();
            let mut outlines: BTreeMap<usize, Vec<[Point2; 2]>> = BTreeMap::new();
            for (t, part) in triangles.iter().zip(&parts) {
                let t = t.map(|i| i as usize);
                let mut through = Vec::with_capacity(2);
                for i in 0..3 {
                    // Always from the same end, for two faces to find the same point on their edge.
                    let (a, b) = (t[i].min(t[(i + 1) % 3]), t[i].max(t[(i + 1) % 3]));
                    let (da, db) = (distance[a], distance[b]);
                    if (da >= 0.0) != (db >= 0.0) {
                        through.push(flat(corners[a].lerp(corners[b], da / (da - db))));
                    }
                }
                if let [a, b] = through[..] {
                    outlines.entry(*part).or_default().push([a, b]);
                }
            }
            for triangle in outlines.values().flat_map(|o| fill(o)) {
                let mut polygon: Vec<Point3> = triangle.iter().map(|p| origin + u * p.x + v * p.y).collect();
                for (_, other) in planes.iter().enumerate().filter(|(j, _)| *j != k) {
                    polygon = clip_polygon(&polygon, |q| other.signed_distance(q));
                }
                out.extend((2..polygon.len()).map(|i| [polygon[0], polygon[i - 1], polygon[i]]));
            }
        }
        out
    }
}

impl Scene {
    /// The faces [`Scene::cut`] leaves open in the solids, with the object each belongs to.
    pub fn caps(&self, planes: &[Plane3]) -> Vec<(usize, [Point3; 3])> {
        let mut out = Vec::new();
        for (i, o) in self.visible() {
            let side = |p: &Plane3| {
                let [lo, hi] = o.bounds;
                let along = p.normal.cmpge(Point3::ZERO);
                let (most, least) = (Point3::select(along, hi, lo), Point3::select(along, lo, hi));
                [least, most].map(|c| p.signed_distance(c))
            };
            if planes.iter().any(|p| side(p)[1] <= LENGTH_TOLERANCE) {
                continue;
            }
            let crossing: Vec<&Plane3> = planes.iter().filter(|p| side(p)[0] < -LENGTH_TOLERANCE).collect();
            if !crossing.is_empty() {
                out.extend(o.caps(&crossing).into_iter().map(|t| (i, t)));
            }
        }
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_surface_that_encloses_nothing_is_left_open() {
        // Three sides of a square, seen on the plane.
        let p = |x, y| Point2::new(x, y);
        let open = [[p(0.0, 0.0), p(0.0, 1.0)], [p(0.0, 1.0), p(1.0, 1.0)]];
        assert!(fill(&open).is_empty());
        let whole = [
            [p(0.0, 0.0), p(0.0, 1.0)],
            [p(0.0, 1.0), p(1.0, 1.0)],
            [p(1.0, 1.0), p(1.0, 0.0)],
            [p(1.0, 0.0), p(0.0, 0.0)],
        ];
        let area = |t: &[Point2; 3]| (t[1] - t[0]).perp_dot(t[2] - t[0]).abs() / 2.0;
        assert!((fill(&whole).iter().map(area).sum::<f64>() - 1.0).abs() < 1e-12);
    }
}
