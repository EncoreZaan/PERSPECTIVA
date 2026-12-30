//! What a finger or a pointer meets on a drawing.

use crate::{Drawing, Layer};
use perspectiva_geometry::{Point2, Point3, trig};
use perspectiva_projection::VanishingPoint;

/// Something of a drawing under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Touched {
    pub layer: Layer,
    /// The scene object, or for what was drawn by hand its rank in the list it was given in.
    pub object: Option<usize>,
}

fn distance(p: Point2, [a, b]: [Point2; 2]) -> f64 {
    let d = b - a;
    let k = d.length_squared();
    let t = if k > 0.0 {
        ((p - a).dot(d) / k).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + d * t)
}

impl Drawing {
    /// What is nearest to `at` on the layers shown, no farther than `within` picture millimetres.
    /// What was added by hand comes first, as it lies over the rest.
    pub fn touched(&self, at: Point2, within: f64, shown: impl Fn(Layer) -> bool) -> Option<Touched> {
        let hand = self
            .freehand
            .iter()
            .rev()
            .filter(|_| shown(Layer::Retouch))
            .find(|f| {
                let half = f64::from(f.style.width) / self.paper_scale() / 2.0;
                f.points
                    .windows(2)
                    .any(|w| distance(at, [w[0], w[1]]) <= within + half)
            });
        if let Some(f) = hand {
            return Some(Touched {
                layer: Layer::Retouch,
                object: Some(f.rank),
            });
        }
        let mut best: Option<(bool, f64, Touched)> = None;
        for l in self.lines.iter().filter(|l| shown(l.layer)) {
            let far = distance(at, [l.a, l.b]);
            if far > within {
                continue;
            }
            let added = matches!(l.layer, Layer::Dimensions | Layer::Notes | Layer::Circles);
            // At the same distance, the line on top is the one seen.
            let nearer = best.is_none_or(|(a, d, t)| match (added, a) {
                (true, false) => true,
                (false, true) => false,
                _ => far < d - 1e-9 || (far < d + 1e-9 && l.layer > t.layer),
            });
            if nearer {
                let touched = Touched {
                    layer: l.layer,
                    object: l.object,
                };
                best = Some((added, far, touched));
            }
        }
        best.map(|b| b.2)
    }

    /// Paper millimetres for a picture millimetre on a landscape A4: enough to judge a touch by.
    fn paper_scale(&self) -> f64 {
        277.0 / self.window.size().x
    }

    /// The corner seen nearest to `at`, no farther than `within` picture millimetres.
    pub fn corner_near(&self, at: Point2, within: f64) -> Option<(Point2, Point3)> {
        let near = self.corners.iter().map(|c| (c.0.distance(at), c));
        near.filter(|(d, _)| *d <= within)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, c)| *c)
    }

    /// `to` brought where the line from `from` is level, upright, or runs to a vanishing point, when
    /// it is within `most` radians of it. With the name of what it then runs to.
    pub fn aimed(&self, from: Point2, to: Point2, most: f64) -> (Point2, Option<String>) {
        let Some(way) = (to - from).try_normalize() else {
            return (to, None);
        };
        let named = self.marks.iter().filter(|m| m.cross());
        let points = named
            .filter(|m| {
                matches!(
                    m.layer,
                    Layer::VanishingPoints | Layer::Slopes | Layer::ProjectionGuides
                )
            })
            .filter_map(|m| Some(((m.at - from).try_normalize()?, m.label.clone())));
        let parallels = self.vanishing.iter().filter_map(|v| match v {
            VanishingPoint::Infinite(d) => d.try_normalize(),
            VanishingPoint::Finite(_) => None,
        });
        let plain = parallels
            .chain([Point2::X, Point2::Y])
            .map(|d| (d, String::new()));
        let nearest = points
            .chain(plain)
            .map(|(d, name)| {
                let d = if d.dot(way) < 0.0 { -d } else { d };
                (trig::atan2(d.perp_dot(way).abs(), d.dot(way)), d, name)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match nearest.filter(|n| n.0 <= most) {
            Some((_, d, name)) => (
                from + d * (to - from).dot(d),
                Some(name).filter(|n| !n.is_empty()),
            ),
            None => (to, None),
        }
    }
}

/// The points of a stroke that matter: those left out are within `tolerance` of the line drawn
/// between the others.
pub fn simplified(points: &[Point2], tolerance: f64) -> Vec<Point2> {
    let mut keep = vec![false; points.len()];
    let mut spans = Vec::new();
    if let Some(last) = points.len().checked_sub(1) {
        (keep[0], keep[last]) = (true, true);
        spans.push((0, last));
    }
    while let Some((from, to)) = spans.pop() {
        let line = [points[from], points[to]];
        let far = (from + 1..to)
            .map(|i| (distance(points[i], line), i))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, i)) = far.filter(|f| f.0 > tolerance) {
            keep[i] = true;
            spans.extend([(from, i), (i, to)]);
        }
    }
    let kept = points.iter().zip(keep).filter(|(_, k)| *k);
    kept.map(|(p, _)| *p).collect()
}
