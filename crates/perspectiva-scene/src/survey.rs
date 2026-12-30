//! Finding, in a model nobody described, what a perspective needs: the directions of its walls, its
//! floors, and the room around a point.

use crate::{Category, Object, Scene};
use perspectiva_geometry::{Plane3, Point3, UprightBox, Vector3, spread, triangle_normal, trig};
use std::f64::consts::TAU;

/// Steps of a quarter turn directions are first counted in: half a degree.
const STEPS: usize = 180;
/// Rooms larger than this are not rooms, metres.
const FARTHEST: f64 = 60.0;
/// Floors nearer to each other than this are layers of one floor, metres.
const STOREY: f64 = 0.60;
/// Walls thicker than this are something else.
const THICKEST: f64 = 0.80;

/// What holds for a whole model.
#[derive(Clone, Debug, PartialEq)]
pub struct Survey {
    /// Direction of the walls, radians from world X, in a quarter turn centred on zero.
    pub yaw: f64,
    /// Heights of the floors, from the lowest.
    pub floors: Vec<f64>,
}

/// A room as a box: the walls met around a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub volume: UprightBox,
    /// Thickness of the walls towards local +X, +Y, −X and −Y.
    pub walls: [f64; 4],
    /// Whether there is something overhead.
    pub covered: bool,
    /// Whether the ceiling is flat. The height of the volume is then its height, and otherwise that
    /// of its highest point.
    pub flat: bool,
    /// Share of the box seen from the point the room was found from: 1 for a room that is a
    /// rectangle, much less for a crossing of corridors.
    pub open: f64,
    /// Share of the box with a floor modelled at its height: none in a pit or an unfinished basement.
    pub floored: f64,
}

/// Distances along `direction` to every face met, nearest first, and whether each is horizontal.
fn hits(objects: &[&Object], origin: Point3, direction: Vector3) -> Vec<(f64, bool)> {
    let mut out: Vec<(f64, bool)> = objects
        .iter()
        .filter(|o| {
            let (a, b) = (
                (o.bounds[0] - origin) / direction,
                (o.bounds[1] - origin) / direction,
            );
            // A NaN comes from a ray gliding on a side of the box: let it through.
            let (enter, leave) = (a.min(b).max_element(), a.max(b).min_element());
            !(enter > leave + 1e-9 || leave < 0.0)
        })
        .flat_map(|o| o.mesh.faces())
        .filter_map(|[a, b, c]| {
            // Möller–Trumbore.
            let (u, v) = (b - a, c - a);
            let p = direction.cross(v);
            let det = u.dot(p);
            if det.abs() < 1e-12 {
                return None;
            }
            let s = origin - a;
            let x = s.dot(p) / det;
            let q = s.cross(u);
            let y = direction.dot(q) / det;
            let t = v.dot(q) / det;
            let met = x >= -1e-9 && y >= -1e-9 && x + y <= 1.0 + 1e-9 && t > 1e-6;
            let level = || {
                let n = u.cross(v);
                n.z.abs() > 0.999 * n.length()
            };
            met.then(|| (t, level()))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// Distance to the first face met, in lengths of `direction`.
fn first_of(objects: &[&Object], origin: Point3, direction: Vector3) -> Option<f64> {
    hits(objects, origin, direction).first().map(|h| h.0)
}

fn area([a, b, c]: [Point3; 3]) -> f64 {
    (b - a).cross(c - a).length() / 2.0
}

/// The direction most upright faces are square or parallel to.
fn main_direction<'a>(objects: impl Iterator<Item = &'a Object>) -> f64 {
    let mut faces = Vec::new();
    let mut count = [0.0; STEPS];
    for t in objects.flat_map(|o| o.mesh.faces()) {
        let Some(n) = triangle_normal(t).filter(|n| n.z.abs() < 0.01) else {
            continue;
        };
        // A quarter turn becomes a whole one, so that the four directions of a room are one.
        let angle = (4.0 * trig::atan2(n.y, n.x)).rem_euclid(TAU);
        let weight = area(t);
        if let Some(c) = count.get_mut((angle / TAU * STEPS as f64) as usize % STEPS) {
            *c += weight;
        }
        faces.push((angle, weight));
    }
    let score = |i: usize| count[(i + STEPS - 1) % STEPS] + count[i] + count[(i + 1) % STEPS];
    let Some(best) = (0..STEPS).max_by(|a, b| score(*a).total_cmp(&score(*b))) else {
        return 0.0;
    };
    let middle = (best as f64 + 0.5) / STEPS as f64 * TAU;
    // Among the directions around the best one, the one half of the surface is on each side of: that
    // of most walls exactly, where a mean would be drawn aside by the few that are a little askew.
    let mut near: Vec<(f64, f64)> = faces
        .into_iter()
        .map(|(angle, weight)| {
            let (s, c) = trig::sin_cos(angle - middle);
            (trig::atan2(s, c), weight)
        })
        .filter(|(turn, _)| turn.abs() < 0.1)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = near.iter().map(|n| n.1).sum::<f64>() / 2.0;
    let mut sum = 0.0;
    let median = near.iter().find(|n| {
        sum += n.1;
        sum >= half
    });
    let Some((turn, _)) = median else { return 0.0 };
    let (s, c) = trig::sin_cos(middle + turn);
    let yaw = trig::atan2(s, c) / 4.0;
    // Under a tenth of a millimetre in ten metres it is the axis itself, plus rounding.
    if yaw.abs() < 1e-5 { 0.0 } else { yaw }
}

impl Survey {
    pub fn of(objects: &[Object]) -> Self {
        let has = |c: Category| objects.iter().any(|o| o.category == c);
        let only = |c: Category| objects.iter().filter(move |o| !has(c) || o.category == c);
        let yaw = main_direction(only(Category::Wall));

        // Horizontal faces turned upwards, by height to the centimetre.
        let mut heights: Vec<(f64, f64)> = Vec::new();
        for o in only(Category::Floor) {
            // A sheet is a floor whichever way it was drawn; a slab is one on its upper face.
            let sheet = o.edges.iter().any(|e| e.normals[1].is_none());
            for t in o.mesh.faces() {
                if triangle_normal(t).is_some_and(|n| n.z > 0.999 || sheet && n.z < -0.999) {
                    heights.push((t[0].z, area(t)));
                }
            }
        }
        heights.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut levels: Vec<(f64, f64)> = Vec::new();
        for (z, a) in heights {
            match levels.last_mut() {
                Some(l) if z - l.0 < 0.005 => l.1 += a,
                _ => levels.push((z, a)),
            }
        }
        let most = levels.iter().map(|l| l.1).fold(0.0, f64::max);
        let mut floors: Vec<(f64, f64)> = Vec::new();
        for l in levels.into_iter().filter(|l| l.1 > 0.08 * most) {
            match floors.last_mut() {
                // The finish lies on its slab: the upper face is the one walked on.
                Some(f) if l.0 - f.0 < STOREY => *f = if l.1 > 0.3 * f.1 { l } else { *f },
                _ => floors.push(l),
            }
        }
        let mut floors: Vec<f64> = floors
            .into_iter()
            // To the micrometre: a file in f32 with axes to turn leaves dust after it.
            .map(|f| (f.0 * 1e6).round() / 1e6 + 0.0)
            .collect();
        if floors.is_empty() {
            let lowest = objects
                .iter()
                .map(|o| o.bounds[0].z)
                .fold(f64::INFINITY, f64::min);
            floors.push(if lowest.is_finite() { lowest } else { 0.0 });
        }
        Self { yaw, floors }
    }

    /// The storey a height belongs to.
    pub fn floor_under(&self, z: f64) -> f64 {
        let lowest = self.floors.first().copied().unwrap_or(0.0);
        self.floors
            .iter()
            .copied()
            .filter(|f| *f <= z + 0.3)
            .fold(lowest, f64::max)
    }
}

impl Scene {
    /// The room around `at`, on the storey whose floor is near `floor`; `None` in the open. A room
    /// that is not a rectangle gives the box of the walls faced from `at`.
    pub fn room_around(&self, at: Point3, floor: f64, yaw: f64) -> Option<Room> {
        let sides = self.bounding(Category::is_side);
        let levels = self.bounding(Category::is_level);
        let above = |z: f64| Point3::new(at.x, at.y, z);
        let first = |origin, direction| hits(&levels, origin, direction).first().copied();
        // A finish or a step may be a little over or under the storey's floor.
        let floor = first(above(floor + 0.8), -Vector3::Z)
            .filter(|d| d.0 < 1.6)
            .map(|d| floor + 0.8 - d.0)
            // The same height, but for the dust of the calculation.
            .filter(|z| (z - floor).abs() > 1e-9)
            .unwrap_or(floor);
        let ceiling = |p: Point3| {
            first(p.with_z(floor + 1.0), Vector3::Z)
                .map(|(d, level)| (d + 1.0, level))
                .filter(|h| (1.5..20.0).contains(&h.0))
        };
        let over = ceiling(at);
        // Under the sky, walls end where the model does.
        let top = sides.iter().map(|o| o.bounds[1].z - floor).fold(0.0, f64::max);
        let open = if (1.5..=4.5).contains(&top) { top } else { 2.5 };
        let height = over.map_or(open, |o| o.0);

        let frame = UprightBox {
            origin: above(floor),
            yaw,
            size: Vector3::ONE,
        };
        let [x, y, _] = frame.axes();
        // Above doors, at mid-height and under the ceiling; and a little aside, to pass by a post.
        let heights = [0.55, 0.88, 0.97].map(|k| floor + k * height);
        let walls: Vec<&Object> = sides
            .iter()
            .copied()
            .filter(|o| o.category == Category::Wall)
            .collect();
        let mut met = [(0.0, 0.0); 4];
        for (k, side) in met.iter_mut().enumerate() {
            let direction = [x, y, -x, -y][k];
            let aside = [y, x, y, x][k];
            // Distance, thickness behind, and weight.
            let mut found: Vec<(f64, f64, usize)> = Vec::new();
            for z in heights {
                for step in [-0.15, 0.0, 0.15] {
                    let from = above(z) + aside * step;
                    let all = hits(&sides, from, direction);
                    let Some(near) = all.first().map(|d| d.0).filter(|d| *d < FARTHEST) else {
                        continue;
                    };
                    let back = all
                        .iter()
                        .map(|d| d.0 - near)
                        .filter(|t| *t > 0.02 && *t < THICKEST);
                    // In front of a window most rays end on its glass, back from the face of the wall.
                    let wall = first_of(&walls, from, direction).is_some_and(|d| d - near < 1e-6);
                    found.push((near, back.fold(0.0, f64::max), if wall { 3 } else { 1 }));
                }
            }
            // The distance most rays agree on: an opening or a beam only stops a few.
            let agree = |d: f64| -> usize {
                let same = found.iter().filter(|f| (f.0 - d).abs() < 0.01);
                same.map(|f| f.2).sum()
            };
            *side = found
                .iter()
                .max_by(|a, b| agree(a.0).cmp(&agree(b.0)).then(b.0.total_cmp(&a.0)))
                .map(|f| (f.0, f.1))?;
        }
        let [east, north, west, south] = met.map(|s| s.0);
        let (width, depth) = (east + west, north + south);
        if width < 0.3 || depth < 0.3 {
            return None;
        }
        let corner = above(floor) - x * west - y * south;

        const RAYS: u32 = 5;
        let step = |i: u32| (f64::from(i) + 0.5) / f64::from(RAYS);
        let spots: Vec<Point3> = (0..RAYS * RAYS)
            .map(|i| corner + x * (step(i % RAYS) * width) + y * (step(i / RAYS) * depth))
            .collect();
        // What is walked on under most of the box, when nothing is at this height: the point is in the
        // upper part of a room that stands lower.
        let under: Vec<f64> = spots
            .iter()
            .filter_map(|p| Some(floor + 0.8 - first(p.with_z(floor + 0.8), -Vector3::Z)?.0))
            .collect();
        let here = under.iter().filter(|z| **z > floor - 0.8).count();
        if here * 10 <= spots.len() && under.len() * 2 > spots.len() {
            let lower = under.iter().copied().filter(|z| *z <= floor - 0.8);
            return self.room_around(at, lower.fold(f64::NEG_INFINITY, f64::max), yaw);
        }
        // One ray does not tell a ceiling: it may meet a beam or go up a stairwell. A ceiling is flat
        // when most of it is, at the height most of that is at; under a slope, the highest counts.
        let all: Vec<(f64, bool)> = spots.iter().filter_map(|p| ceiling(*p)).collect();
        let of = |level: bool| all.iter().filter(move |h| h.1 == level).map(|h| h.0);
        let agree = |h: f64| of(true).filter(|a| (a - h).abs() < 0.05).count();
        let flat = of(true)
            .max_by(|a, b| agree(*a).cmp(&agree(*b)).then(b.total_cmp(a)))
            .filter(|_| of(true).count() * 2 >= all.len());
        let height = flat.unwrap_or_else(|| of(false).fold(height, f64::max));
        let eye = above(floor + 0.55 * height);
        let seen = spots
            .iter()
            .filter(|p| {
                let to = p.with_z(eye.z) - eye;
                first_of(&sides, eye, to).is_none_or(|t| t > 1.0)
            })
            .count();
        Some(Room {
            volume: UprightBox {
                origin: corner,
                yaw,
                size: Vector3::new(width, depth, height),
            },
            walls: met.map(|s| s.1),
            covered: over.is_some(),
            flat: flat.is_some(),
            open: seen as f64 / spots.len() as f64,
            floored: here as f64 / spots.len() as f64,
        })
    }

    /// What closes rooms, among the objects that `known` picks; everything when the model does not
    /// say what its objects are.
    fn bounding(&self, known: fn(Category) -> bool) -> Vec<&Object> {
        let named = self.objects.iter().any(|o| o.category == Category::Wall);
        self.objects
            .iter()
            .filter(|o| {
                if named {
                    known(o.category)
                } else {
                    !o.category.is_loose()
                }
            })
            .collect()
    }

    /// The covered rooms of the storey whose floor is at `floor`, the roomiest first,
    /// each with the point it was found from.
    pub fn rooms(&self, floor: f64, yaw: f64) -> Vec<(Point3, Room)> {
        /// Smaller ones are cupboards and shafts, metres.
        const NARROWEST: f64 = 1.2;
        const TRIES: u32 = 12;
        /// Points measured at the same time. Some for nothing, when the first of them finds the room
        /// of the others: a browser, which has one thread, takes them one by one.
        const TOGETHER: usize = if cfg!(target_family = "wasm") { 1 } else { 16 };
        let mut points: Vec<Point3> = Vec::new();
        // On both sides of each wall there may be a room.
        for o in self.objects.iter().filter(|o| o.category == Category::Wall) {
            let [lo, hi] = o.bounds;
            if lo.z < floor + 1.5 && hi.z > floor + 0.5 {
                let (m, half) = ((lo + hi) / 2.0, (hi - lo) / 2.0);
                let away = Vector3::new(half.x.min(0.5) + 0.7, half.y.min(0.5) + 0.7, 0.0);
                if half.x > half.y {
                    points.extend([m + away.with_x(0.0), m - away.with_x(0.0)]);
                } else {
                    points.extend([m + away.with_y(0.0), m - away.with_y(0.0)]);
                }
            }
        }
        if let Some(b) = self.box_around(yaw) {
            let step = |i: u32| (f64::from(i) + 0.5) / f64::from(TRIES);
            points.extend((0..TRIES * TRIES).map(|i| {
                b.point(Vector3::new(
                    step(i % TRIES) * b.size.x,
                    step(i / TRIES) * b.size.y,
                    0.0,
                ))
            }));
        }
        let mut found: Vec<(Point3, Room)> = Vec::new();
        let mut points = points.into_iter();
        loop {
            // What is known already is not measured again.
            let known =
                |found: &[(Point3, Room)], p: Point3| found.iter().any(|(_, r)| r.volume.contains_in_plan(p));
            let some: Vec<Point3> = points
                .by_ref()
                .filter(|p| !known(&found, *p))
                .take(TOGETHER)
                .collect();
            if some.is_empty() {
                break;
            }
            let around = spread(&some, |p| self.room_around(*p, floor, yaw));
            for (p, room) in some.into_iter().zip(around) {
                let Some(room) = room.filter(|_| !known(&found, p)) else {
                    continue;
                };
                let s = room.volume.size;
                // From a corner of a room that is no rectangle, one sees a part of it only.
                let again = found.iter().any(|(q, _)| room.volume.contains_in_plan(*q));
                let here = room.volume.floor_z() > floor - 0.8;
                if here && room.covered && s.x.min(s.y) > NARROWEST && room.open > 0.4 && !again {
                    found.push((p.with_z(floor), room));
                }
            }
        }
        let area = |r: &Room| {
            let (long, short) = (
                r.volume.size.x.max(r.volume.size.y),
                r.volume.size.x.min(r.volume.size.y),
            );
            // A corridor is less of a room than a square one of the same area.
            long * short * r.open * r.open * (short / long).sqrt() * r.floored.max(0.05)
        };
        found.sort_by(|a, b| area(&b.1).total_cmp(&area(&a.1)));
        found
    }

    /// The first place from `eye` towards `target`, in plan, where nothing stands right before the
    /// eye: the corner of a room is often a cupboard. `eye` itself when there is none.
    pub fn clear_place(&self, eye: Point3, target: Point3) -> Point3 {
        const STEP: f64 = 0.25;
        const NEAREST: f64 = 0.8;
        let to = (target - eye).with_z(0.0);
        let (length, ahead) = (to.length(), to.normalize_or_zero());
        let objects: Vec<&Object> = self.visible().map(|(_, o)| o).collect();
        let aside = Vector3::new(-ahead.y, ahead.x, 0.0);
        let free = |p: Point3| {
            [-0.7, -0.35, 0.0, 0.35, 0.7]
                .iter()
                .filter(|k| {
                    first_of(&objects, p, (ahead + aside * **k).normalize_or_zero())
                        .is_none_or(|t| t > NEAREST)
                })
                .count()
                >= 4
        };
        (0..)
            .map(|i| f64::from(i) * STEP)
            .take_while(|d| *d < length * 0.7)
            .map(|d| eye + ahead * d)
            .find(|p| free(*p))
            .unwrap_or(eye)
    }

    /// The box around everything visible, turned as the walls are.
    pub fn box_around(&self, yaw: f64) -> Option<UprightBox> {
        let frame = UprightBox {
            origin: Point3::ZERO,
            yaw,
            size: Vector3::ONE,
        };
        let axes = frame.axes();
        let buildings = self
            .visible()
            .any(|(_, o)| o.category != Category::Site && !o.mesh.positions.is_empty());
        let [lo, hi] = self
            .visible()
            .filter(|(_, o)| !buildings || o.category != Category::Site)
            .flat_map(|(_, o)| &o.mesh.positions)
            .map(|p| Vector3::from_array(axes.map(|a| a.dot(*p))))
            .fold(None, |r: Option<[Vector3; 2]>, p| {
                Some(r.map_or([p; 2], |[lo, hi]| [lo.min(p), hi.max(p)]))
            })?;
        Some(UprightBox {
            origin: frame.point(lo),
            yaw,
            size: (hi - lo).max(Vector3::splat(0.05)),
        })
    }
}

impl Room {
    /// The planes that open the room to an eye outside it: those of the sides turned to the eye, at
    /// their inner face, and those of the other sides, behind their thickness, so that neighbouring
    /// rooms do not show around. The floor and a flat ceiling are kept without what is under or over
    /// them. None when the eye is within.
    pub fn opened_to(&self, eye: Point3) -> Vec<Plane3> {
        /// Past the inner face, so that a face lying in the plane is not cut in slivers.
        const INSIDE: f64 = 0.01;
        /// Behind the outer face, for the same reason; thinner than any line drawn.
        const BEHIND: f64 = 0.002;
        let b = &self.volume;
        let [x, y, z] = b.axes();
        let (low, high) = (b.origin, b.corner(7));
        let sides = [
            (high, -x, self.walls[0]),
            (high, -y, self.walls[1]),
            (low, x, self.walls[2]),
            (low, y, self.walls[3]),
            (high, -z, if self.flat && self.covered { 0.0 } else { THICKEST }),
            (low, z, 0.0),
        ];
        let faces = |(at, inward, _): &(Point3, Vector3, f64)| (eye - *at).dot(*inward) < 0.0;
        if !sides.iter().any(faces) {
            return Vec::new();
        }
        sides
            .iter()
            .filter_map(|s| {
                let (at, inward, wall) = *s;
                let shift = if faces(s) { INSIDE } else { -(wall + BEHIND) };
                Plane3::through(at + inward * shift, inward)
            })
            .collect()
    }
}
