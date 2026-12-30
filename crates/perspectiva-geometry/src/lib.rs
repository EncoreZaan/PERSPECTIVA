//! Deterministic geometry kernel of PERSPECTIVA.
//!
//! Conventions (see `docs/GEOMETRY.md`): right-handed world, Z up, metres, `f64`.
//! This crate knows nothing about cameras, scenes or user interfaces.

mod plane;
mod quick;
mod rect;
mod spread;
mod transform;
pub mod trig;
mod upright_box;

pub use glam::{DAffine3, DMat3, DMat4, DVec2, DVec3, DVec4};
pub use plane::{Plane3, Ray3};
pub use quick::{QuickMap, QuickSet};
pub use rect::{Line2, Rect2};
pub use spread::{both, gather, spread};
pub use transform::{LengthUnit, UpAxis, source_to_world};
pub use upright_box::UprightBox;

/// A position in space, in metres.
pub type Point3 = DVec3;
/// A displacement or direction in space.
pub type Vector3 = DVec3;
/// A position in a 2D drawing.
pub type Point2 = DVec2;

/// Two points closer than this (in metres) are the same point: a hundredth of a millimetre.
pub const LENGTH_TOLERANCE: f64 = 1e-5;
/// Sine of the angle under which two directions are parallel.
pub const ANGLE_TOLERANCE: f64 = 1e-9;

/// The part `[t0, t1]` of the segment `a + t (b - a)`, `t` in `[0, 1]`, on which a function that is
/// linear along the segment, worth `fa` at `a` and `fb` at `b`, is at least zero.
pub fn clip_linear(range: [f64; 2], fa: f64, fb: f64) -> Option<[f64; 2]> {
    let [mut t0, mut t1] = range;
    if fa < 0.0 && fb < 0.0 {
        return None;
    }
    if fa < 0.0 {
        t0 = t0.max(fa / (fa - fb));
    } else if fb < 0.0 {
        t1 = t1.min(fa / (fa - fb));
    }
    (t0 <= t1).then_some([t0, t1])
}

/// Unit normal of a triangle by the right-hand rule, or `None` when it has no area.
pub fn triangle_normal([a, b, c]: [Point3; 3]) -> Option<Vector3> {
    let n = (b - a).cross(c - a);
    let longest = (b - a)
        .length_squared()
        .max((c - a).length_squared())
        .max((c - b).length_squared());
    // Twice the area over the square of the longest side: a scale-free thinness.
    (n.length() > 1e-12 * longest && longest > 0.0).then(|| n.normalize())
}

/// Clips a convex polygon to the half-space where `inside` (a signed distance) is at least zero
/// (Sutherland–Hodgman).
pub fn clip_polygon(polygon: &[Point3], inside: impl Fn(Point3) -> f64) -> Vec<Point3> {
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for (i, &a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        let (da, db) = (inside(a), inside(b));
        if da >= 0.0 {
            out.push(a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            out.push(a.lerp(b, da / (da - db)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_linear_keeps_the_positive_part() {
        assert_eq!(clip_linear([0.0, 1.0], 1.0, 1.0), Some([0.0, 1.0]));
        assert_eq!(clip_linear([0.0, 1.0], -1.0, -1.0), None);
        assert_eq!(clip_linear([0.0, 1.0], -1.0, 3.0), Some([0.25, 1.0]));
        assert_eq!(clip_linear([0.0, 1.0], 3.0, -1.0), Some([0.0, 0.75]));
        assert_eq!(clip_linear([0.0, 0.2], -1.0, 3.0), None);
    }

    #[test]
    fn degenerate_triangles_have_no_normal() {
        let o = Point3::ZERO;
        assert_eq!(triangle_normal([o, o, o]), None);
        assert_eq!(triangle_normal([o, Point3::X, Point3::X * 2.0]), None);
        assert_eq!(triangle_normal([o, Point3::X, Point3::Y]), Some(Vector3::Z));
        // A tiny but well-shaped triangle is not degenerate.
        assert_eq!(
            triangle_normal([o, Point3::X * 1e-7, Point3::Y * 1e-7]),
            Some(Vector3::Z)
        );
    }

    #[test]
    fn polygon_clipping_cuts_a_corner() {
        let tri = [Point3::ZERO, Point3::X * 2.0, Point3::Y * 2.0];
        let cut = clip_polygon(&tri, |p| p.x - 1.0);
        assert_eq!(cut.len(), 3);
        assert!(cut.iter().all(|p| p.x >= 1.0 - 1e-12));
        assert!(clip_polygon(&tri, |p| p.x - 5.0).is_empty());
        assert_eq!(clip_polygon(&tri, |p| p.x + 5.0), tri);
    }
}
