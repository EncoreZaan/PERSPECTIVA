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
    let away = |i: usize, from: usize, to: usize| distance(points[i], [points[from], points[to]]);
    kept(points, tolerance, away)
}

/// Those of `points` farther than `tolerance` from what stands between the two kept around them. `away`
/// tells how far one is, from its rank and those of the two.
fn kept<T: Copy>(points: &[T], tolerance: f64, away: impl Fn(usize, usize, usize) -> f64) -> Vec<T> {
    let mut keep = vec![false; points.len()];
    let mut spans = Vec::new();
    if let Some(last) = points.len().checked_sub(1) {
        (keep[0], keep[last]) = (true, true);
        spans.push((0, last));
    }
    while let Some((from, to)) = spans.pop() {
        let far = (from + 1..to)
            .map(|i| (away(i, from, to), i))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, i)) = far.filter(|f| f.0 > tolerance) {
            keep[i] = true;
            spans.extend([(from, i), (i, to)]);
        }
    }
    let kept = points.iter().zip(keep).filter(|(_, k)| *k);
    kept.map(|(p, _)| *p).collect()
}

/// A stroke as the hand made it, from the places a screen told, each with its width. A screen tells a
/// few dozen places a second: joined by straight lines, a quick curve would have corners. Those told
/// are kept, and joined by a centripetal Catmull-Rom curve, which makes no loop between them. The
/// points returned are those that matter, to within `tolerance` and a twentieth of the width.
pub fn flowing(told: &[(Point2, f64)], tolerance: f64) -> Vec<(Point2, f64)> {
    let mut told = told.to_vec();
    told.dedup_by(|b, a| a.0.distance(b.0) < 1e-9);
    let mut curve: Vec<(Point2, f64)> = told.first().copied().into_iter().collect();
    for (i, w) in told.windows(2).enumerate() {
        let (b, c) = (w[0].0, w[1].0);
        // Beyond the ends, the stroke goes on as it came.
        let a = i.checked_sub(1).map_or(b * 2.0 - c, |i| told[i].0);
        let d = told.get(i + 2).map_or(c * 2.0 - b, |p| p.0);
        let step = |p: Point2, q: Point2| p.distance(q).sqrt();
        let (ab, bc, cd) = (step(a, b), step(b, c), step(c, d));
        let pieces = (b.distance(c) / (4.0 * tolerance)).ceil().clamp(1.0, 24.0) as usize;
        for n in 1..=pieces {
            let part = n as f64 / pieces as f64;
            let t = bc * part;
            // Each line goes through two of the points, at the times they were passed.
            let (p, q, r) = (
                a.lerp(b, (t + ab) / ab),
                b.lerp(c, part),
                c.lerp(d, (t - bc) / cd),
            );
            let (s, u) = (p.lerp(q, (t + ab) / (ab + bc)), q.lerp(r, t / (bc + cd)));
            curve.push((s.lerp(u, part), w[0].1 + (w[1].1 - w[0].1) * part));
        }
    }
    let away = |i: usize, from: usize, to: usize| {
        let ((p, w), (a, v), (b, u)) = (curve[i], curve[from], curve[to]);
        let whole = (b - a).length_squared();
        let t = if whole > 0.0 {
            ((p - a).dot(b - a) / whole).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let width = v + (u - v) * t;
        let thicker = (w - width).abs() / (0.05 * width.max(1e-9)) * tolerance;
        distance(p, [a, b]).max(thicker)
    };
    kept(&curve, tolerance, away)
}
