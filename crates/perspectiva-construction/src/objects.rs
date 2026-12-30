//! How each object is set up in the picture by hand: its box is placed on the floor from lengths marked
//! on the ground line, raised to heights marked on the upright of the picture plane, halved by its
//! diagonals, and each of its edges is carried on to where it vanishes. See `docs/CONSTRUCTION.md`.

use crate::build::Builder;
use crate::{Layer, Place};
use perspectiva_geometry::{Point3, QuickMap, QuickSet, UprightBox};
use perspectiva_projection::VanishingPoint;
use perspectiva_scene::{Category, Object, Scene};
use perspectiva_visibility::{DrawnEdge, Sight};
use std::collections::{BTreeMap, BTreeSet};

/// Shorter edges are the facets of something round, unless they follow the sides of the object.
const SHORT: f64 = 0.05;
const LEAST: f64 = 0.01;
/// Heights carried for an object, those with the longest edges first.
const MOST_HEIGHTS: usize = 24;

/// Places met before, each with its rank. Two nearer than `reach` are one, wherever they fall.
struct Places {
    reach: f64,
    /// Cells many times larger than the reach: most places are only looked for in their own.
    cells: QuickMap<[i64; 3], Vec<(Point3, usize)>>,
    count: usize,
}

impl Places {
    fn new(reach: f64) -> Self {
        Self {
            reach,
            cells: QuickMap::default(),
            count: 0,
        }
    }

    /// The rank of a place, and whether it is new.
    fn rank(&mut self, p: Point3) -> (usize, bool) {
        const LARGER: f64 = 16.0;
        let cell = |q: Point3| (q / (self.reach * LARGER)).floor().as_i64vec3();
        let (from, to) = (cell(p - self.reach), cell(p + self.reach));
        // Where several are near enough, always the same one: by place, then by rank.
        let order = |q: Point3, rank: usize| {
            let [x, y, z] = (q / self.reach).floor().as_i64vec3().to_array();
            ([z, y, x], rank)
        };
        let mut found: Option<([i64; 3], usize)> = None;
        for x in from.x..=to.x {
            for y in from.y..=to.y {
                for z in from.z..=to.z {
                    for (q, rank) in self.cells.get(&[x, y, z]).into_iter().flatten() {
                        if q.distance(p) < self.reach {
                            let one = order(*q, *rank);
                            found = Some(found.map_or(one, |f| f.min(one)));
                        }
                    }
                }
            }
        }
        if let Some((_, rank)) = found {
            return (rank, false);
        }
        self.cells
            .entry(cell(p).to_array())
            .or_default()
            .push((p, self.count));
        self.count += 1;
        (self.count - 1, true)
    }
}

/// What was already drawn, for lines many edges share to be drawn once.
struct Known {
    places: Places,
    segments: QuickSet<(Layer, [usize; 2])>,
    vanishing: Places,
    /// The angles lines have at their vanishing point.
    angles: Places,
    lines: QuickSet<[usize; 2]>,
    /// The points objects have of their own.
    own: Places,
}

impl Known {
    fn new() -> Self {
        Self {
            places: Places::new(5e-4),
            segments: QuickSet::default(),
            vanishing: Places::new(1e-2),
            angles: Places::new(1e-4),
            lines: QuickSet::default(),
            own: Places::new(1e-2),
        }
    }
}

/// What one reads off to set an object up, metres.
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    /// Distances of the corners of its box from the true upright, along the two walls.
    pub lengths: [Vec<f64>; 2],
    /// Over the floor, from the lowest.
    pub heights: Vec<f64>,
    /// Width, depth and height of its box.
    pub size: [f64; 3],
    /// Whether it stands at an angle to the walls.
    pub turned: bool,
}

impl Setting {
    /// `corner` is the foot of the true upright.
    pub fn of(scene: &Scene, rank: usize, corner: Point3) -> Option<Self> {
        let object = scene.objects.get(rank)?;
        let volume = &scene.volume;
        let b = object.enclosing(volume.yaw);
        let sorted = |mut all: Vec<f64>| {
            all.sort_by(f64::total_cmp);
            all.dedup_by(|a, b| (*a - *b).abs() < 5e-3);
            all
        };
        let [x, y, _] = volume.axes();
        let lengths = [x, y].map(|d| sorted((0..4).map(|i| (b.corner(i) - corner).dot(d).abs()).collect()));
        Some(Self {
            lengths,
            heights: sorted(
                heights(object, corner.z)
                    .into_iter()
                    .map(|z| z - corner.z)
                    .collect(),
            ),
            size: b.size.to_array(),
            turned: b.yaw != volume.yaw,
        })
    }
}

/// The levels of an object worth bringing to it, those with the longest edges first.
fn heights(object: &Object, floor: f64) -> Vec<f64> {
    let mut found: BTreeMap<i64, (f64, f64)> = BTreeMap::new();
    for e in object.edges.iter().filter(|e| e.is_crease()) {
        let d = e.b - e.a;
        if d.z.abs() < 1e-3 * d.length() {
            let at = found.entry((e.a.z * 1e3).round() as i64).or_insert((e.a.z, 0.0));
            at.1 += d.length();
        }
    }
    for z in object.bounds.map(|b| b.z) {
        found.insert((z * 1e3).round() as i64, (z, f64::INFINITY));
    }
    let mut found: Vec<(f64, f64)> = found
        .into_values()
        .filter(|h| h.1 >= SHORT && (h.0 - floor).abs() > 1e-3)
        .collect();
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    found.truncate(MOST_HEIGHTS);
    found.into_iter().map(|h| h.0).collect()
}

/// An object of the picture, with the box around it.
struct Placed<'a> {
    rank: usize,
    object: &'a Object,
    enclosing: UprightBox,
}

impl Builder<'_> {
    /// `corner` is the foot of the upright where heights read true. Gives back the objects set up, in the
    /// order one would.
    pub(crate) fn objects(
        &mut self,
        scene: &Scene,
        sight: &Sight,
        edges: &[DrawnEdge],
        corner: Option<Point3>,
        only: Option<&BTreeSet<usize>>,
    ) -> Vec<usize> {
        let mut seen = vec![false; scene.objects.len()];
        for e in edges.iter().filter(|e| e.visible) {
            if let Some(s) = seen.get_mut(e.object) {
                *s = true;
            }
        }
        let volume = &scene.volume;
        let mut known = Known::new();
        let mut done = Vec::new();
        for (rank, object) in scene.visible() {
            // What stands in the room is part of it even with something in front.
            let middle = (object.bounds[0] + object.bounds[1]) / 2.0;
            let height = volume.origin.z..=volume.origin.z + volume.size.z;
            let within = scene.interior && volume.contains_in_plan(middle) && height.contains(&middle.z);
            let shown = seen.get(rank).is_some_and(|s| *s) || within && sight.frame.may_show(object);
            if !shown || object.category == Category::Site || only.is_some_and(|o| !o.contains(&rank)) {
                continue;
            }
            if self.set_up_object(scene, rank, corner, &mut known) {
                done.push(rank);
            }
        }
        // Doors and windows first, then from the largest to the smallest: the order one works in.
        let first = |i: usize| scene.objects.get(i).is_some_and(|o| o.category.is_side());
        let size = |i: usize| {
            let o = scene.objects.get(i);
            o.map_or(0.0, |o| (o.bounds[1] - o.bounds[0]).length())
        };
        done.sort_by(|a, b| {
            let kinds = first(*b).cmp(&first(*a));
            kinds.then(size(*b).total_cmp(&size(*a)))
        });
        done
    }

    /// Everything that sets one object up. Whether it is more than edges carried on: walls and floors
    /// are what the rest is measured from.
    fn set_up_object(
        &mut self,
        scene: &Scene,
        rank: usize,
        corner: Option<Point3>,
        known: &mut Known,
    ) -> bool {
        let Some(object) = scene.objects.get(rank) else {
            return false;
        };
        let volume = &scene.volume;
        let placed = Placed {
            rank,
            object,
            enclosing: object.enclosing(volume.yaw),
        };
        let fixed = matches!(
            object.category,
            Category::Wall | Category::Floor | Category::Ceiling | Category::Roof
        );
        if !fixed {
            if let Some(corner) = corner {
                self.measure(&placed, volume, corner, known);
            }
            self.footprint(&placed, volume, known);
            if let Some(corner) = corner {
                self.raise(&placed, volume, corner, known);
            }
            self.set_up(&placed, volume, known);
        }
        self.carry_edges(&placed, volume, known);
        !fixed
    }

    /// The construction of one object, whatever others share of it.
    pub(crate) fn object_alone(&mut self, scene: &Scene, rank: usize, corner: Option<Point3>) {
        self.set_up_object(scene, rank, corner, &mut Known::new());
    }

    /// A segment, once whatever number of objects have it.
    fn once(&mut self, known: &mut Known, layer: Layer, a: Point3, b: Point3, rank: usize) {
        let (u, v) = (known.places.rank(a).0, known.places.rank(b).0);
        if u != v && known.segments.insert((layer, [u.min(v), u.max(v)])) {
            self.segment(layer, a, b, Some(rank));
        }
    }

    /// A line carried on to its vanishing point, once for all the edges that lie on it.
    fn carry(&mut self, known: &mut Known, a: Point3, b: Point3, rank: usize) {
        let Some(VanishingPoint::Finite(v)) = self.projector.vanishing_point(b - a) else {
            return;
        };
        // The vanishing point and the way of the line there, from either side, say which line it is.
        let from = self.projector.project(a).or_else(|| self.projector.project(b));
        let Some(way) = from.and_then(|p| (p - v).try_normalize()) else {
            return;
        };
        let line = [
            known.vanishing.rank(v.extend(0.0)).0,
            known.angles.rank(way.extend(0.0)).0,
        ];
        if known.lines.insert(line) {
            self.run_on(Layer::ObjectVanishing, a, b, Some(rank));
        }
    }

    /// Every edge of the object and of its box, seen or not.
    fn carry_edges(&mut self, p: &Placed, volume: &UprightBox, known: &mut Known) {
        let own = p.enclosing.axes();
        let house = volume.axes();
        for e in p.object.edges.iter().filter(|e| e.is_crease()) {
            let d = e.b - e.a;
            let length = d.length();
            let straight = own.iter().any(|a| a.dot(d).abs() > (1.0 - 1e-6) * length);
            if length >= if straight { LEAST } else { SHORT } {
                self.carry(known, e.a, e.b, p.rank);
            }
        }
        for axis in 0..3 {
            // What is flat has no direction across.
            if p.enclosing.size[axis] < LEAST {
                continue;
            }
            for [a, b] in p.enclosing.edges_along(axis) {
                self.carry(known, a, b, p.rank);
            }
        }
        // An object turned otherwise than the walls has its own points on the horizon.
        for d in own.iter().take(2) {
            if house.iter().any(|h| h.dot(*d).abs() > 1.0 - 1e-6) {
                continue;
            }
            let Some(VanishingPoint::Finite(v)) = self.projector.vanishing_point(*d) else {
                continue;
            };
            if known.own.rank(v.extend(0.0)).1 {
                let label = format!("F{}", known.own.count);
                self.mark(Layer::ObjectVanishing, v, label, Place::Above);
            }
        }
    }

    /// The box, and the diagonals that give the middles of its faces.
    fn set_up(&mut self, p: &Placed, volume: &UprightBox, known: &mut Known) {
        let b = &p.enclosing;
        for axis in 0..3 {
            for [u, v] in b.edges_along(axis) {
                self.once(known, Layer::ObjectBoxes, u, v, p.rank);
            }
        }
        // On the floor too, where the box stands.
        let floor = volume.floor_z();
        let base = [0, 1, 3, 2].map(|i| b.corner(i).with_z(floor));
        for i in 0..4 {
            self.once(known, Layer::ObjectFootprints, base[i], base[(i + 1) % 4], p.rank);
        }
        let eye = self.projector.eye();
        let [x, y, z] = b.axes();
        let far = |i: usize| b.corner(i);
        let faces = [
            ([0, 1, 3, 2], -z),
            ([4, 5, 7, 6], z),
            ([0, 1, 5, 4], -y),
            ([2, 3, 7, 6], y),
            ([0, 2, 6, 4], -x),
            ([1, 3, 7, 5], x),
        ];
        for (face, outward) in faces {
            let c = face.map(far);
            // The base is what the object is set up from, seen or not.
            if outward != -z && outward.dot(eye - c[0]) <= 0.0 {
                continue;
            }
            let middle = |i: usize| (c[i] + c[(i + 1) % 4]) / 2.0;
            for (u, v) in [
                (c[0], c[2]),
                (c[1], c[3]),
                (middle(0), middle(2)),
                (middle(1), middle(3)),
            ] {
                self.once(known, Layer::ObjectDiagonals, u, v, p.rank);
            }
        }
    }

    /// The plan of the object laid on the floor, and the uprights that bring it up to its place.
    fn footprint(&mut self, p: &Placed, volume: &UprightBox, known: &mut Known) {
        let floor = volume.floor_z();
        let mut plan = Vec::new();
        let mut uprights: BTreeMap<usize, (Point3, f64)> = BTreeMap::new();
        let places = &mut known.places;
        let mut rise = |q: Point3| {
            let foot = q.with_z(floor);
            let top = uprights.entry(places.rank(foot).0).or_insert((foot, q.z));
            top.1 = top.1.max(q.z);
        };
        for e in p.object.edges.iter().filter(|e| e.is_crease()) {
            let flat = (e.b - e.a).truncate().length();
            if (e.b - e.a).length() >= SHORT {
                rise(e.a);
                rise(e.b);
            }
            if flat >= LEAST {
                plan.push([e.a, e.b].map(|q| q.with_z(floor)));
            }
        }
        for i in 0..4 {
            rise(p.enclosing.corner(i | 4));
        }
        for [a, b] in plan {
            self.once(known, Layer::ObjectFootprints, a, b, p.rank);
        }
        for (at, top) in uprights.into_values() {
            self.once(known, Layer::ObjectFootprints, at, at.with_z(top), p.rank);
        }
    }

    /// The corners of the base, from lengths marked on the ground line: carried to M1 or M2 they give the
    /// lengths along the edges of the floor, from where parallels to the walls cross at the corner.
    fn measure(&mut self, p: &Placed, volume: &UprightBox, corner: Point3, known: &mut Known) {
        let right = self.projector.basis().right;
        let axes = volume.axes();
        for i in 0..4 {
            let foot = p.enclosing.corner(i).with_z(corner.z);
            for along in axes.into_iter().take(2) {
                let length = (foot - corner).dot(along);
                let on_edge = corner + along * length;
                self.once(known, Layer::ObjectMeasures, on_edge, foot, p.rank);
                self.once(known, Layer::ObjectMeasures, corner, on_edge, p.rank);
                // Along the picture, the edge is the ground line itself.
                if self
                    .projector
                    .vanishing_point(along)
                    .and_then(|v| v.finite())
                    .is_none()
                {
                    continue;
                }
                // As for the metres of the floor: towards the side the edge goes to.
                let inward = if along.dot(volume.center() - corner) < 0.0 {
                    -along
                } else {
                    along
                };
                let side = if inward.dot(right) < -1e-9 { -right } else { right };
                let mark = corner + side * (length * inward.dot(along));
                self.once(known, Layer::ObjectMeasures, corner, mark, p.rank);
                self.once(known, Layer::ObjectMeasures, mark, on_edge, p.rank);
            }
        }
    }

    /// The heights of the object, marked on the upright of the picture plane and brought to it along the
    /// walls: two lines that run to the same points as the walls do.
    fn raise(&mut self, p: &Placed, volume: &UprightBox, corner: Point3, known: &mut Known) {
        let heights = heights(p.object, corner.z);
        let [x, y, _] = volume.axes();
        let from_walls = |q: &Point3| (*q - corner).dot(x).abs() + (*q - corner).dot(y).abs();
        let feet = [0, 1, 2, 3].map(|i| p.enclosing.corner(i).with_z(corner.z));
        let Some(foot) = feet
            .into_iter()
            .min_by(|a, b| from_walls(a).total_cmp(&from_walls(b)))
        else {
            return;
        };
        let turning = corner + y * (foot - corner).dot(y);
        let top = heights.iter().copied().fold(corner.z, f64::max);
        for q in [corner, turning, foot] {
            self.once(known, Layer::ObjectHeights, q, q.with_z(top), p.rank);
        }
        for z in heights {
            let [a, b, c] = [corner, turning, foot].map(|q| q.with_z(z));
            self.once(known, Layer::ObjectHeights, a, b, p.rank);
            self.once(known, Layer::ObjectHeights, b, c, p.rank);
        }
        self.once(known, Layer::ObjectHeights, corner, turning, p.rank);
        self.once(known, Layer::ObjectHeights, turning, foot, p.rank);
    }
}
