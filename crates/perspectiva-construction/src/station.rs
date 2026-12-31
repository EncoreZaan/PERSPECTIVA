//! Constructions that bring space onto the sheet: the eye folded about the horizon, measuring points,
//! heights on the picture plane, and the plan laid above the picture. See `docs/CONSTRUCTION.md`.

use crate::build::Builder;
use crate::{Layer, Place};
use perspectiva_geometry::{DVec2, Point2, Point3, QuickSet, UprightBox, Vector3, trig};
use perspectiva_projection::VanishingPoint;
use perspectiva_scene::{Plan, Scene};
use perspectiva_visibility::DrawnEdge;
use std::f64::consts::PI;

/// Strokes for half a turn: at 96, a stroke is within a 7000th of the radius from the curve.
const HALF_TURN: usize = 96;

/// Points of an arc, its ends included, turning from `from` by `turn` radians about `center`.
pub(crate) fn arc(center: Point2, from: Point2, turn: f64) -> Vec<Point2> {
    // A hair less, for an exact number of strokes not to depend on rounding.
    let count = ((turn.abs() / PI * HALF_TURN as f64 - 1e-6).ceil() as usize).max(1);
    (0..=count)
        .map(|i| {
            let (s, c) = trig::sin_cos(turn * i as f64 / count as f64);
            center + DVec2::new(c, s).rotate(from - center)
        })
        .collect()
}

/// `2,50 m`.
pub fn metres(length: f64) -> String {
    format!("{length:.2} m").replace('.', ",")
}

impl Builder<'_> {
    /// The eye turned about the horizon into the picture: every level direction is seen from there at
    /// its true angle.
    fn folded_eye(&self) -> Option<Point2> {
        let h = self.projector.horizon()?;
        let down = if h.direction.x > 0.0 {
            -h.direction.perp()
        } else {
            h.direction.perp()
        };
        Some(h.point + down * h.point.length().hypot(self.projector.focal()))
    }

    fn level_points(&self, volume: &UprightBox) -> Vec<Point2> {
        let [x, y, _] = volume.axes();
        let finite = |d| self.projector.vanishing_point(d)?.finite();
        let mut points: Vec<Point2> = [x, y].into_iter().filter_map(finite).collect();
        points.sort_by(|a, b| a.x.total_cmp(&b.x));
        points
    }

    pub fn station(&mut self, volume: &UprightBox) {
        let (Some(eye), Some(h)) = (self.folded_eye(), self.projector.horizon()) else {
            return;
        };
        self.line(Layer::Station, [eye, h.point], None);
        self.mark(Layer::Station, eye, "O", Place::Below);
        let ends = match self.level_points(volume)[..] {
            [a, b] => vec![a, b],
            // Square to a wall, the lines at 45° play the part of the walls.
            _ => {
                let [x, y, _] = volume.axes();
                let finite = |d| self.projector.vanishing_point(d)?.finite();
                [x + y, x - y].into_iter().filter_map(finite).collect()
            }
        };
        for p in &ends {
            self.line(Layer::Station, [eye, *p], None);
        }
        if let [a, b] = ends[..] {
            // The right angle at the eye stands in half a circle (Thales).
            let (a, b) = if a.x < b.x { (a, b) } else { (b, a) };
            let curve = arc((a + b) / 2.0, a, PI);
            for w in curve.windows(2) {
                self.line(Layer::Station, [w[0], w[1]], None);
            }
        }
    }

    /// Lengths are marked on the ground line from `corner`, and lines to a measuring point carry them
    /// onto the edge that starts there: edge, ground line and carrier make a triangle with two equal
    /// sides, whose third runs to M.
    pub fn measuring(&mut self, volume: &UprightBox, corner: Point3) {
        let right = self.projector.basis().right;
        let eye = self.folded_eye();
        let mut found = Vec::new();
        let axes = volume.axes();
        for (axis, d) in axes.into_iter().enumerate().take(2) {
            let Some(VanishingPoint::Finite(v)) = self.projector.vanishing_point(d) else {
                continue;
            };
            let inward = if d.dot(volume.center() - corner) < 0.0 {
                -d
            } else {
                d
            };
            let side = if inward.dot(right) < -1e-9 { -right } else { right };
            let Some(VanishingPoint::Finite(m)) = self.projector.vanishing_point(inward - side) else {
                continue;
            };
            found.push((v, m));
            let length = volume.size[axis];
            let whole = length.floor().min(200.0) as usize;
            let marks = (1..=whole)
                .map(|i| i as f64)
                .filter(|l| length - l > 1e-6)
                .chain([length]);
            for l in marks {
                self.run_to_vanishing_point(Layer::Measuring, corner + inward * l, corner + side * l);
            }
        }
        found.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
        for ((v, m), label) in found.into_iter().zip(["M1", "M2"]) {
            self.mark(Layer::Measuring, m, label, Place::Below);
            if let Some(eye) = eye {
                let turn = (eye - v).angle_to(m - v);
                for w in arc(v, eye, turn).windows(2) {
                    self.line(Layer::Measuring, [w[0], w[1]], None);
                }
            }
        }
    }

    /// Heights ticked on the upright of the picture plane, and the numbers of the metres on LT.
    pub fn height_scale(&mut self, volume: &UprightBox, corner: Point3, [least, most]: [f64; 2]) {
        let height = volume.size.z;
        self.segment(Layer::HeightScale, corner, corner + Vector3::Z * height, None);
        let halves = (height * 2.0 + 1e-9).floor().min(400.0) as usize;
        let mark = |b: &mut Self, h: f64, whole: bool| {
            let Some(p) = b
                .projector
                .project(corner + Vector3::Z * h)
                .filter(|p| b.window.contains(*p))
            else {
                return;
            };
            let half = Point2::X * if whole { 0.5 } else { 0.25 };
            b.line(Layer::HeightScale, [p - half, p + half], None);
            if whole {
                b.scale_name(p + half * 0.7, metres(h));
            }
        };
        for i in 1..=halves {
            mark(self, i as f64 / 2.0, i % 2 == 0);
        }
        if height - (halves as f64 / 2.0) > 1e-6 || halves % 2 == 1 {
            mark(self, height, true);
        }
        let right = self.projector.basis().right;
        for k in (-200i32..=200).filter(|k| *k != 0) {
            let p = self.projector.project(corner + right * f64::from(k));
            let shown = |p: &Point2| {
                self.window.contains(p.with_x(self.window.min.x)) && (least..=most).contains(&p.x)
            };
            if let Some(p) = p.filter(shown) {
                self.scale_name(p, format!("{}", k.abs()));
            }
        }
    }

    fn scale_name(&mut self, at: Point2, text: String) {
        self.mark(Layer::HeightScale, at, text, Place::Line);
        if let Some(m) = self.marks.last_mut() {
            m.height = 2.0;
        }
    }

    /// The plan above the picture, at the scale that puts the picture plane as far from the eye as the
    /// picture is: sight lines then cross its trace straight above what they show. A picture that leans
    /// is traced where it cuts the height of the eye, which is the horizon: sight lines are brought
    /// down to it, and from there to what they show along the uprights, which run to PF3.
    pub fn plan(&mut self, scene: &Scene, plan: &Plan, edges: &[DrawnEdge], distance: f64) {
        let p = self.projector;
        let tilted = p.basis().forward.z.abs() > 1e-12;
        let forward = p.basis().forward.truncate();
        let (f, k) = (p.focal() / forward.length(), p.focal() / distance);
        let (forward, right) = (forward.normalize_or(Point2::Y), p.basis().right.truncate());
        let volume = &scene.volume;
        let flat = |q: Point3| {
            let q = (q - p.eye()).truncate();
            Point2::new(q.dot(right), q.dot(forward)) * k
        };
        let level = p.horizon().map_or(0.0, |h| h.point.y);
        let top = self.window.max.y.max(if tilted { level } else { f64::MIN });
        let lowest = (0..4).map(|i| flat(volume.corner(i)).y).fold(0.0, f64::min);
        let eye = Point2::new(0.0, top + self.window.size().y * 0.2 - lowest);
        let trace = eye.y + f;
        let at = |q: Point3| eye + flat(q);

        let mut reach = [self.window.min.x, self.window.max.x];
        let mut draw = |b: &mut Self, ends: [Point3; 2]| {
            let [u, v] = ends.map(at);
            reach = [reach[0].min(u.x).min(v.x), reach[1].max(u.x).max(v.x)];
            b.line(Layer::PlanView, [u, v], None);
        };
        for i in 0..2 {
            for [a, b] in volume
                .edges_along(i)
                .into_iter()
                .filter(|e| e[0].z == volume.origin.z)
            {
                draw(self, [a, b]);
            }
        }
        for s in plan.cut.iter().chain(&plan.below) {
            draw(self, *s);
        }
        self.line(
            Layer::PlanView,
            [Point2::new(reach[0], trace), Point2::new(reach[1], trace)],
            None,
        );
        self.mark(Layer::PlanView, Point2::new(reach[1], trace), "T", Place::Line);
        self.mark(Layer::PlanView, eye, "O", Place::Below);

        let mut known = QuickSet::default();
        let uprights = edges.iter().filter(|e| e.visible && e.crease).filter_map(|e| {
            let d = e.b - e.a;
            let upright = d.truncate().length() < 1e-3 * d.length();
            upright.then_some(if d.z > 0.0 { [e.b, e.a] } else { [e.a, e.b] })
        });
        let corners = volume.edges_along(2).into_iter().map(|e| [e[1], e[0]]);
        for ends in corners.chain(uprights).collect::<Vec<_>>() {
            let window = self.window;
            let mut images = ends.into_iter().filter_map(|q| p.project(q));
            let seen = if tilted {
                images.find(|i| window.contains(*i))
            } else {
                images
                    .next()
                    .filter(|i| i.x >= window.min.x && i.x <= window.max.x)
            };
            let Some(image) = seen else { continue };
            if !known.insert((ends[0].truncate() * 1e3).round().as_i64vec2()) {
                continue;
            }
            let foot = at(ends[0]);
            let ray = foot - eye;
            let crossing = Point2::new(if tilted { ray.x * f / ray.y } else { image.x }, trace);
            let far = if foot.y > trace { foot } else { crossing };
            self.line(Layer::SightLines, [eye, far], None);
            if tilted {
                let below = crossing.with_y(level);
                self.line(Layer::SightLines, [crossing, below], None);
                self.line(Layer::SightLines, [below, image], None);
            } else {
                let down = Point2::new(image.x, image.y.min(window.max.y));
                self.line(Layer::SightLines, [crossing, down], None);
            }
        }
        // Parallels to the walls from the eye lead to the vanishing points.
        for v in self.level_points(volume) {
            let crossing = Point2::new(v.x, trace);
            self.line(Layer::SightLines, [eye, crossing], None);
            self.line(Layer::SightLines, [crossing, v], None);
        }
    }
}
