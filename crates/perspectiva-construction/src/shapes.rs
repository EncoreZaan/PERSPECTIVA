//! Slopes and circles: the vanishing points of what is neither level nor upright, and the square
//! each circle is drawn from.

use crate::build::Builder;
use crate::station::arc;
use crate::{Layer, Place};
use perspectiva_geometry::{Line2, Point2, Point3, UprightBox, Vector3, gather};
use perspectiva_projection::{Projector, VanishingPoint};
use perspectiva_scene::{Category, Circle, Scene};
use perspectiva_visibility::{DrawnEdge, Sight};
use std::f64::consts::{FRAC_1_SQRT_2, TAU};

/// Slopes drawn at most, the largest first: more would no longer be read.
const MOST_SLOPES: usize = 12;
/// Metres of inclined edges a direction must have to get its vanishing point.
const LEAST_LENGTH: f64 = 1.0;

/// A direction, whichever way it is given.
fn parallel(a: Vector3, b: Vector3) -> bool {
    a.dot(b).abs() > 1.0 - 1e-6
}

impl Builder<'_> {
    pub fn slopes(&mut self, scene: &Scene, edges: &[DrawnEdge], vanishing: &[VanishingPoint; 3]) {
        // Only what is seen counts.
        let mut seen = vec![false; scene.objects.len()];
        for e in edges.iter().filter(|e| e.visible) {
            if let Some(s) = seen.get_mut(e.object) {
                *s = true;
            }
        }
        let shown = |i: usize| seen.get(i).is_some_and(|s| *s);
        let built = scene
            .visible()
            .filter(|(i, o)| shown(*i) && o.category != Category::Site);

        let mut planes: Vec<(Vector3, f64)> = Vec::new();
        // Directions, the length or the weight they have, and segments that follow them.
        let mut ways: Vec<(Vector3, f64, Vec<[Point3; 2]>)> = Vec::new();
        let add = |ways: &mut Vec<(Vector3, f64, Vec<[Point3; 2]>)>,
                   d: Vector3,
                   weight: f64,
                   s: Option<[Point3; 2]>| {
            let d = if d.z < 0.0 { -d } else { d };
            match ways.iter_mut().find(|w| parallel(w.0, d)) {
                Some(w) => {
                    w.1 += weight;
                    w.2.extend(s);
                }
                None => ways.push((d, weight, s.into_iter().collect())),
            }
        };
        for (_, o) in built {
            for s in &o.features.slopes {
                match planes.iter_mut().find(|p| parallel(p.0, s.normal)) {
                    Some(p) => p.1 += s.area,
                    None => planes.push((s.normal, s.area)),
                }
            }
            for f in &o.features.flights {
                for i in 0..2 {
                    let (a, b) = (f.first[i], f.last[i]);
                    add(&mut ways, (b - a).normalize(), 10.0, Some([a, b]));
                }
            }
        }
        planes.sort_by(|a, b| b.1.total_cmp(&a.1));
        planes.truncate(MOST_SLOPES);
        for (n, area) in &planes {
            let steepest = Vector3::new(-n.x * n.z, -n.y * n.z, n.x * n.x + n.y * n.y);
            add(&mut ways, steepest.normalize(), *area, None);
        }
        for e in edges.iter().filter(|e| e.visible && e.crease) {
            let d = e.b - e.a;
            let length = d.length();
            let site = scene
                .objects
                .get(e.object)
                .is_none_or(|o| o.category == Category::Site);
            // Within a degree of level or upright it is drawn as such.
            if site || length < 0.05 || d.z.abs() < 0.0175 * length || d.truncate().length() < 0.0175 * length
            {
                continue;
            }
            add(&mut ways, d / length, length, Some([e.a, e.b]));
        }
        ways.retain(|w| w.1 >= LEAST_LENGTH);
        ways.sort_by(|a, b| b.1.total_cmp(&a.1));
        ways.truncate(MOST_SLOPES);

        let level = |p: Point2| -> f64 { self.projector.horizon().map_or(0.0, |h| p.y - h.point.y) };
        let mut points: Vec<(Point2, Vector3)> = Vec::new();
        for (d, _, _) in &ways {
            if let Some(VanishingPoint::Finite(v)) = self.projector.vanishing_point(*d) {
                points.push((v, *d));
            }
        }
        // Slopes that rise away from the observer vanish in the air, those that fall, in the ground.
        let (mut above, mut below) = (0, 0);
        for (v, d) in points {
            let name = if level(v) > 0.0 {
                above += 1;
                format!("PFA{above}")
            } else {
                below += 1;
                format!("PFT{below}")
            };
            self.mark(Layer::Slopes, v, name, Place::Above);
            // It is straight above or below the point of the same direction taken level.
            let flat = self.projector.vanishing_point(d.with_z(0.0));
            if let Some(VanishingPoint::Finite(foot)) = flat {
                self.line(Layer::Slopes, [v, foot], None);
            }
        }
        for (_, _, segments) in &ways {
            for [a, b] in segments {
                self.run_to_vanishing_point(Layer::Slopes, *a, *b);
            }
        }
        for (n, _) in &planes {
            self.vanishing_line(*n, vanishing);
        }
    }

    /// The line where all directions of a plane vanish, drawn between the points it holds.
    fn vanishing_line(&mut self, normal: Vector3, vanishing: &[VanishingPoint; 3]) {
        let steepest = Vector3::new(
            -normal.x * normal.z,
            -normal.y * normal.z,
            normal.x * normal.x + normal.y * normal.y,
        );
        let level = Vector3::Z.cross(normal);
        let point = |d| self.projector.vanishing_point(d);
        let (Some(s), Some(l)) = (point(steepest), point(level)) else {
            return;
        };
        let line = match (s, l) {
            (VanishingPoint::Finite(a), VanishingPoint::Finite(b)) => Line2::through(a, b),
            (VanishingPoint::Finite(point), VanishingPoint::Infinite(direction))
            | (VanishingPoint::Infinite(direction), VanishingPoint::Finite(point)) => {
                Some(Line2 { point, direction })
            }
            _ => None,
        };
        let known = vanishing.iter().filter_map(|v| v.finite());
        let area = known
            .filter(|p| line.is_some_and(|l| l.distance(*p) < 1e-6))
            .chain([s, l].into_iter().filter_map(VanishingPoint::finite))
            .fold(self.window, |r, p| r.including(p));
        if let Some(s) = line.and_then(|l| l.clip(&area)) {
            self.line(Layer::Slopes, s, None);
        }
    }

    /// Circles found on what is seen, with what they are drawn from, then those drawn by hand.
    pub fn circles(&mut self, scene: &Scene, sight: &Sight, own: &[Circle]) {
        // With the object it is of, or its rank among those drawn by hand.
        let found: Vec<_> = scene
            .visible()
            .filter(|(_, o)| sight.frame.may_show(o))
            .flat_map(|(i, o)| o.features.circles.iter().map(move |c| (i, o.bounds, c)))
            .collect();
        let mut all: Vec<(Circle, Result<usize, usize>)> = gather(&found, |(i, bounds, c), out| {
            // Those the volume was cut from, or that are hidden, are not drawn.
            let points = rim(c, &scene.volume, 16);
            let mut sides = points.windows(2);
            if sides.any(|w| scene_holds(*bounds, w[0]) && !sight.seen(w[0], w[1]).is_empty()) {
                out.push((**c, Ok(*i)));
            }
        });
        all.extend(own.iter().enumerate().map(|(rank, c)| (*c, Err(rank))));
        self.each(&all, |b, (c, of)| b.circle(c, *of, &scene.volume, sight));
    }

    fn circle(&mut self, c: &Circle, of: Result<usize, usize>, volume: &UprightBox, sight: &Sight) {
        let object = of.ok();
        let [u, v] = plane_axes(c.normal, volume);
        let corner = |a: f64, b: f64| c.center + (u * a + v * b) * c.radius;
        // The square around it, its diagonals and its middles.
        let mut guides = vec![
            (corner(-1., -1.), corner(1., -1.)),
            (corner(1., -1.), corner(1., 1.)),
            (corner(1., 1.), corner(-1., 1.)),
            (corner(-1., 1.), corner(-1., -1.)),
            (corner(-1., -1.), corner(1., 1.)),
            (corner(1., -1.), corner(-1., 1.)),
            (corner(-1., 0.), corner(1., 0.)),
            (corner(0., -1.), corner(0., 1.)),
        ];
        // The circle crosses the diagonals at 7/10 of the way, or exactly 1/√2.
        let k = FRAC_1_SQRT_2;
        guides.push((corner(-1., -k), corner(1., -k)));
        guides.push((corner(-1., k), corner(1., k)));
        for (a, b) in guides {
            self.segment(Layer::CircleGuides, a, b, object);
        }
        for (a, b) in [
            (1., 0.),
            (0., 1.),
            (-1., 0.),
            (0., -1.),
            (k, k),
            (-k, k),
            (-k, -k),
            (k, -k),
        ] {
            if let Some(p) = self
                .projector
                .project(corner(a, b))
                .filter(|p| self.window.contains(*p))
            {
                for d in [Point2::new(0.12, 0.12), Point2::new(0.12, -0.12)] {
                    self.line(Layer::CircleGuides, [p - d, p + d], object);
                }
            }
        }
        for w in rim(c, volume, 128).windows(2) {
            let Err(rank) = of else {
                self.segment(Layer::CircleGuides, w[0], w[1], object);
                continue;
            };
            for [a, b] in sight.seen(w[0], w[1]) {
                self.segment(Layer::Circles, a, b, Some(rank));
            }
        }
    }

    /// What is within 30° of the sight on every side.
    pub fn vision_cone(&mut self) {
        let radius = self.projector.focal() * perspectiva_geometry::trig::tan(TAU / 12.0);
        let circle = arc(Point2::ZERO, Point2::X * radius, TAU);
        for w in circle.windows(2) {
            self.line(Layer::VisionCone, [w[0], w[1]], None);
        }
    }
}

/// The image of a circle, before it is part of a drawing: the pieces of its curve in the frame.
pub fn outline(circle: &Circle, projector: &Projector) -> Vec<[Point2; 2]> {
    let window = projector.window();
    // Which way the points go round does not show.
    let any = UprightBox {
        origin: circle.center,
        size: Vector3::ONE,
        yaw: 0.0,
    };
    rim(circle, &any, 96)
        .windows(2)
        .filter_map(|w| window.clip_segment(projector.project_segment(w[0], w[1])?))
        .collect()
}

fn scene_holds([lo, hi]: [Point3; 2], p: Point3) -> bool {
    p.cmpge(lo - 1e-3).all() && p.cmple(hi + 1e-3).all()
}

/// The sides of the square: along the volume's when it lies flat, level and upright on a wall.
fn plane_axes(normal: Vector3, volume: &UprightBox) -> [Vector3; 2] {
    let u = match Vector3::Z.cross(normal).try_normalize() {
        Some(u) if normal.z.abs() < 1.0 - 1e-6 => u,
        _ => volume.axes()[0],
    };
    [u, normal.cross(u).normalize_or(Vector3::Y)]
}

/// Points of the circle itself, closed.
fn rim(c: &Circle, volume: &UprightBox, count: usize) -> Vec<Point3> {
    let [u, v] = plane_axes(c.normal, volume);
    (0..=count)
        .map(|i| {
            let (s, k) = perspectiva_geometry::trig::sin_cos(TAU * i as f64 / count as f64);
            c.center + (u * k + v * s) * c.radius
        })
        .collect()
}
