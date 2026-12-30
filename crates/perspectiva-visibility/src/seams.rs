//! Where two objects go through each other: a wall sunk in a floor, a beam in a post. No edge of either
//! mesh is there, yet one is seen. The lines are those where a face of one crosses a face of the
//! other, calculated from the two planes. Objects that only touch have none: the edges in contact
//! are theirs already. See `docs/GEOMETRY.md`.

use perspectiva_geometry::{Point3, Vector3, gather, triangle_normal};
use perspectiva_scene::{Object, weld};
use std::collections::BTreeMap;

/// Objects no deeper than this in each other only touch, metres. Above what files in single
/// precision lose on a building a hundred metres away from its origin.
const DEPTH: f64 = 1e-4;
/// Ends of the pieces of a line closer than this are the same point.
const SAME: f64 = 1e-3;
/// Sine under which two faces are parallel, and cross along no line that could be told.
const PARALLEL: f64 = 1e-4;

type Box3 = [Point3; 2];

fn meet([a, b]: &Box3, [c, d]: &Box3) -> bool {
    a.cmple(*d).all() && c.cmple(*b).all()
}

struct Face {
    corners: [Point3; 3],
    normal: Vector3,
    around: Box3,
}

/// The faces of an object that reach into a box.
fn faces_in(o: &Object, room: &Box3) -> Vec<Face> {
    let one = |corners: [Point3; 3]| {
        let [a, b, c] = corners;
        let around = [a.min(b).min(c), a.max(b).max(c)];
        if !meet(&around, room) {
            return None;
        }
        Some(Face {
            corners,
            normal: triangle_normal(corners)?,
            around,
        })
    };
    o.mesh.faces().filter_map(one).collect()
}

/// On which sides of the other object's face an object was found.
#[derive(Clone, Copy, Debug, Default)]
struct Sides {
    front: bool,
    back: bool,
}

impl Sides {
    fn through(self) -> bool {
        self.front && self.back
    }

    fn and(self, other: Self) -> Self {
        Self {
            front: self.front || other.front,
            back: self.back || other.back,
        }
    }
}

/// Where a face meets the plane of another, and on which sides of it the face is. One that has a side
/// in the plane is on one side only: its neighbour tells whether the object goes on beyond.
fn trace(face: &Face, plane: &Face) -> Option<([Point3; 2], Sides)> {
    let heights = face.corners.map(|p| {
        let d = plane.normal.dot(p - plane.corners[0]);
        if d.abs() <= DEPTH { 0.0 } else { d }
    });
    let sides = Sides {
        front: heights.iter().any(|h| *h > 0.0),
        back: heights.iter().any(|h| *h < 0.0),
    };
    let mut ends = Vec::with_capacity(3);
    for i in 0..3 {
        let j = (i + 1) % 3;
        let (h, k) = (heights[i], heights[j]);
        if h == 0.0 {
            ends.push(face.corners[i]);
        } else if h * k < 0.0 {
            ends.push(face.corners[i].lerp(face.corners[j], h / (h - k)));
        }
    }
    match ends[..] {
        [a, b] => Some(([a, b], sides)),
        _ => None,
    }
}

/// The segment two faces have in common, and the sides of each.
fn crossing(f: &Face, g: &Face) -> Option<([Point3; 2], [Sides; 2])> {
    let along = f.normal.cross(g.normal);
    if along.length() < PARALLEL {
        return None;
    }
    let along = along.normalize();
    let ([a, b], of_f) = trace(f, g)?;
    let ([c, d], of_g) = trace(g, f)?;
    // Both are on the line where the planes meet: what they share of it.
    let place = |p: Point3| along.dot(p - a);
    let (own, other) = (place(b), [place(c), place(d)]);
    let from = other[0].min(other[1]).max(own.min(0.0));
    let to = other[0].max(other[1]).min(own.max(0.0));
    if to - from <= DEPTH || own == 0.0 {
        return None;
    }
    Some(([from, to].map(|t| a.lerp(b, t / own)), [of_f, of_g]))
}

/// Whether a segment lies on an edge its object shows anyway.
fn on_crease(o: &Object, [a, b]: [Point3; 2]) -> bool {
    let near = |p: Point3, from: Point3, to: Point3| {
        let way = to - from;
        let t = (way.dot(p - from) / way.length_squared()).clamp(0.0, 1.0);
        from.lerp(to, t).distance(p) <= 2.0 * DEPTH
    };
    let on = |e: &perspectiva_scene::TopoEdge| near(a, e.a, e.b) && near(b, e.a, e.b);
    o.edges.iter().any(|e| on(e) && e.is_crease())
}

/// The lines where two objects cross, each as a run of points.
fn between(o: &Object, p: &Object) -> Vec<Vec<Point3>> {
    let grown = |[a, b]: Box3| [a - DEPTH, b + DEPTH];
    let (one, two) = (grown(o.bounds), grown(p.bounds));
    let room = [one[0].max(two[0]), one[1].min(two[1])];
    let mut left = faces_in(o, &room);
    if left.is_empty() {
        return Vec::new();
    }
    let mut right = faces_in(p, &room);
    // Swept along the longest side of what they share.
    let axis = (room[1] - room[0]).max_position();
    let start = |f: &Face| f.around[0][axis];
    left.sort_by(|a, b| start(a).total_cmp(&start(b)));
    right.sort_by(|a, b| start(a).total_cmp(&start(b)));
    let longest = right
        .iter()
        .map(|f| f.around[1][axis] - f.around[0][axis])
        .fold(0.0, f64::max);
    let mut ends = Vec::new();
    let mut sides = Vec::new();
    for f in &left {
        let first = right.partition_point(|g| start(g) < f.around[0][axis] - longest - DEPTH);
        for g in right.iter().skip(first) {
            if start(g) > f.around[1][axis] + DEPTH {
                break;
            }
            if meet(&grown(f.around), &g.around)
                && let Some((s, of)) = crossing(f, g)
            {
                ends.extend(s);
                sides.push(of);
            }
        }
    }
    let (points, places) = weld(&ends, SAME);
    // The pieces found from both sides of an edge are one, and tell together whether each object goes
    // through the other there.
    let mut pieces: BTreeMap<(u32, u32), ([Sides; 2], [Point3; 2])> = BTreeMap::new();
    let found = places.as_chunks::<2>().0.iter().zip(ends.as_chunks::<2>().0);
    for (([i, j], own), of) in found.zip(sides) {
        if i != j {
            let (all, _) = pieces
                .entry((*i.min(j), *i.max(j)))
                .or_insert(([Sides::default(); 2], *own));
            *all = [all[0].and(of[0]), all[1].and(of[1])];
        }
    }
    let at = |i: u32| points.get(i as usize).copied().unwrap_or_default();
    pieces
        .retain(|_, (of, own)| of.iter().all(|s| s.through()) && !on_crease(o, *own) && !on_crease(p, *own));
    runs(pieces.into_keys().collect(), &at)
}

/// Pieces that follow each other made into runs, and those in line into one.
fn runs(pieces: Vec<(u32, u32)>, at: &impl Fn(u32) -> Point3) -> Vec<Vec<Point3>> {
    let mut around: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (i, (a, b)) in pieces.iter().enumerate() {
        around.entry(*a).or_default().push(i);
        around.entry(*b).or_default().push(i);
    }
    let mut taken = vec![false; pieces.len()];
    let mut follow = |from: u32| {
        let mut run = vec![from];
        let mut here = from;
        while let Some(i) = around
            .get(&here)
            .and_then(|all| all.iter().copied().find(|i| !taken[*i]))
        {
            taken[i] = true;
            let (a, b) = pieces[i];
            here = if a == here { b } else { a };
            run.push(here);
            // Where three meet, each goes its own way.
            if around.get(&here).is_none_or(|all| all.len() != 2) {
                break;
            }
        }
        run
    };
    // From the loose ends and the forks first; what is left goes round.
    let forks: Vec<u32> = around
        .iter()
        .filter(|(_, a)| a.len() != 2)
        .map(|(p, _)| *p)
        .collect();
    let mut all = Vec::new();
    for from in forks.into_iter().chain(around.keys().copied()) {
        loop {
            let run = follow(from);
            if run.len() < 2 {
                break;
            }
            all.push(run);
        }
    }
    // Off by less than the pieces are known to.
    let in_line = |a: Point3, b: Point3, c: Point3| {
        let (u, v) = ((b - a).normalize_or_zero(), (c - b).normalize_or_zero());
        u.dot(v) > 0.0 && u.cross(c - a).length() <= DEPTH
    };
    let straight = |run: Vec<u32>| {
        let mut out: Vec<Point3> = Vec::with_capacity(run.len());
        for p in run.into_iter().map(at) {
            if let [.., a, b] = out[..]
                && in_line(a, b, p)
            {
                out.pop();
            }
            out.push(p);
        }
        // One that goes round may have been begun in the middle of a side.
        if let [first, second, .., before, last] = out[..]
            && first == last
            && in_line(before, last, second)
        {
            out.remove(0);
            out.pop();
            out.push(second);
        }
        out
    };
    all.into_iter().map(straight).collect()
}

/// The lines where the objects given cross each other, each with the one it is drawn with: the
/// one that stands in the building rather than the building itself.
pub fn seams<'a>(objects: impl IntoIterator<Item = (usize, &'a Object)>) -> Vec<(usize, Vec<Point3>)> {
    let mut all: Vec<(usize, &Object)> = objects
        .into_iter()
        .filter(|(_, o)| !o.mesh.triangles.is_empty())
        .collect();
    let start = |o: &Object| o.bounds[0].x;
    all.sort_by(|a, b| start(a.1).total_cmp(&start(b.1)).then(a.0.cmp(&b.0)));
    let ranks: Vec<usize> = (0..all.len()).collect();
    let mut pairs = gather(&ranks, |i, pairs| {
        let Some((a, after)) = all.get(*i..).and_then(|l| l.split_first()) else {
            return;
        };
        for b in after.iter().take_while(|b| start(b.1) <= a.1.bounds[1].x) {
            if meet(&a.1.bounds, &b.1.bounds) {
                pairs.push(if a.0 < b.0 { (*a, *b) } else { (*b, *a) });
            }
        }
    });
    pairs.sort_by_key(|(a, b)| (a.0, b.0));
    gather(&pairs, |((i, a), (j, b)), out| {
        let owner = if a.category.is_structure() && !b.category.is_structure() {
            *j
        } else {
            *i
        };
        out.extend(between(a, b).into_iter().map(|r| (owner, r)));
    })
}
