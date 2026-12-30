//! The box one would first draw to put an object in a picture: upright, turned as the object is.

use crate::Object;
use perspectiva_geometry::{Point2, Point3, UprightBox, Vector3};
use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;

/// Directions tried, those with the longest edges first.
const MOST_WAYS: usize = 8;
/// A box turned otherwise than the walls has to be smaller than the straight one by this much.
const WORTH: f64 = 0.99;
/// Added to its sides to compare them, metres.
const THIN: f64 = 0.01;

impl Object {
    /// The smallest upright box around the object with its sides along the walls, at `yaw`, or along
    /// edges of the object itself.
    pub fn enclosing(&self, yaw: f64) -> UprightBox {
        let mut ways: BTreeMap<i64, (f64, f64)> = BTreeMap::new();
        for e in self.edges.iter().filter(|e| e.is_crease()) {
            let d = (e.b - e.a).truncate();
            let length = d.length();
            if length > 0.02 && (e.b.z - e.a.z).abs() < 1e-3 * length {
                let turned = (d.y.atan2(d.x) - yaw).rem_euclid(FRAC_PI_2);
                let way = ways.entry((turned * 1e4).round() as i64).or_insert((turned, 0.0));
                way.1 += length;
            }
        }
        let mut ways: Vec<(f64, f64)> = ways.into_values().collect();
        ways.sort_by(|a, b| b.1.total_cmp(&a.1));
        let straight = self.around(yaw);
        // What is flat has no area in any direction along it.
        let area = |b: &UprightBox| (b.size.x + THIN) * (b.size.y + THIN);
        ways.into_iter()
            .take(MOST_WAYS)
            .map(|w| self.around(yaw + w.0))
            .filter(|b| area(b) < area(&straight) * WORTH)
            .min_by(|a, b| area(a).total_cmp(&area(b)))
            .unwrap_or(straight)
    }

    fn around(&self, yaw: f64) -> UprightBox {
        let turn = UprightBox {
            origin: Point3::ZERO,
            yaw,
            size: Vector3::ONE,
        };
        let [x, y, _] = turn.axes().map(|a| a.truncate());
        let (mut lo, mut hi) = (Point2::splat(f64::INFINITY), Point2::splat(f64::NEG_INFINITY));
        for p in &self.mesh.positions {
            let p = p.truncate();
            let q = Point2::new(p.dot(x), p.dot(y));
            (lo, hi) = (lo.min(q), hi.max(q));
        }
        if !lo.is_finite() {
            return UprightBox {
                origin: self.bounds[0],
                size: Vector3::ZERO,
                ..turn
            };
        }
        UprightBox {
            origin: (x * lo.x + y * lo.y).extend(self.bounds[0].z),
            size: (hi - lo).extend(self.bounds[1].z - self.bounds[0].z),
            ..turn
        }
    }
}
