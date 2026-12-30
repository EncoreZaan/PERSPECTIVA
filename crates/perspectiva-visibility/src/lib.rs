//! Hidden-line removal in central projection, computed on the geometry and not on pixels.
//!
//! The points a convex face hides from an eye are those inside the pyramid of the eye and the face,
//! beyond the face's plane. That region is an intersection of half-spaces, so what it hides of a
//! segment is a single interval, found exactly by clipping. The hidden part of an edge is the union
//! of these intervals over all faces. See `docs/GEOMETRY.md` for tolerances and limits.

use perspectiva_geometry::{
    LENGTH_TOLERANCE, Point2, Point3, Rect2, Vector3, both, clip_linear, clip_polygon, gather, spread,
    triangle_normal,
};
use perspectiva_projection::Projector;
use perspectiva_scene::{Object, Scene};

mod light;
mod seams;

pub use light::{Light, Shadows};
pub use seams::seams;

/// Slack of the pyramid's sides, metres. A line running exactly behind the common edge of two faces
/// must be hidden by them, so the sides are inclusive.
const SIDE_SLACK: f64 = 1e-7;

/// A triangle cut by the cutting plane has four sides at most.
const MAX_SIDES: usize = 4;

struct Occluder {
    /// Inward planes through the source and each side: normals, and offsets from the source's origin.
    /// Those not used are null: every point is inside them.
    sides: [(Vector3, f64); MAX_SIDES],
    /// Unit normal of the face, away from the source, and its distance from the source's origin.
    beyond: Vector3,
    distance: f64,
    image: Rect2,
    nearest: f64,
}

/// What faces are seen from: the eye, or a light. Hiding from sight and casting a shadow are the
/// same geometry.
trait Source: Copy {
    /// Point coordinates are counted from, to keep digits.
    fn origin(&self) -> Point3;
    /// How far a point is from the source, along its sight.
    fn depth(&self, p: Point3) -> f64;
    fn image(&self, p: Point3) -> Option<Point2>;
    /// At least zero for the points that count.
    fn front(&self, p: Point3) -> f64;
    /// Inward plane through the source and the segment from `p` to `q`, `middle` being inside.
    fn side(&self, p: Point3, q: Point3, middle: Point3) -> (Vector3, f64);
    /// How much a unit normal at a point is turned away from the source: zero when edge-on.
    fn away(&self, normal: Vector3, p: Point3) -> f64;
}

impl Source for Projector {
    fn origin(&self) -> Point3 {
        self.eye()
    }

    fn depth(&self, p: Point3) -> f64 {
        Projector::depth(self, p)
    }

    fn image(&self, p: Point3) -> Option<Point2> {
        self.project(p)
    }

    fn front(&self, p: Point3) -> f64 {
        Projector::depth(self, p) - self.near()
    }

    fn side(&self, p: Point3, q: Point3, middle: Point3) -> (Vector3, f64) {
        let e = self.eye();
        let n = (p - e).cross(q - e).try_normalize().unwrap_or_default();
        (if n.dot(middle - e) < 0.0 { -n } else { n }, 0.0)
    }

    fn away(&self, normal: Vector3, p: Point3) -> f64 {
        let d = normal.dot(p - self.eye());
        // Seen edge-on, a face hides nothing.
        if d.abs() <= LENGTH_TOLERANCE { 0.0 } else { d }
    }
}

/// Parallel light.
#[derive(Clone, Copy)]
struct Beam {
    origin: Point3,
    /// The way the light goes, and two directions square to it.
    along: Vector3,
    axes: [Vector3; 2],
}

impl Source for Beam {
    fn origin(&self) -> Point3 {
        self.origin
    }

    fn depth(&self, p: Point3) -> f64 {
        self.along.dot(p - self.origin)
    }

    fn image(&self, p: Point3) -> Option<Point2> {
        Some(self.axes.map(|a| a.dot(p - self.origin)).into())
    }

    fn front(&self, _: Point3) -> f64 {
        1.0
    }

    fn side(&self, p: Point3, q: Point3, middle: Point3) -> (Vector3, f64) {
        let n = self.along.cross(q - p).try_normalize().unwrap_or_default();
        let n = if n.dot(middle - p) < 0.0 { -n } else { n };
        (n, -n.dot(p - self.origin))
    }

    fn away(&self, normal: Vector3, _: Point3) -> f64 {
        let d = normal.dot(self.along);
        if d.abs() <= 1e-6 { 0.0 } else { d }
    }
}

/// Faces found again by where a source sees them.
struct Faces<S> {
    source: S,
    faces: Vec<Occluder>,
    index: Index,
}

/// The faces that can hide something from an observer.
pub struct Occluders(Faces<Projector>);

/// The faces by where their images are, so that an edge is only compared with those it can meet. A
/// tree of boxes, halved again and again across their longer side; it is laid flat, the first child
/// of a node following it.
#[derive(Default)]
struct Index {
    nodes: Vec<Node>,
    /// Faces in the order of the leaves.
    order: Vec<Leaf>,
}

/// What a search needs to know of a face, kept beside its neighbours: the face itself is far in memory.
#[derive(Clone, Copy)]
struct Leaf {
    image: Rect2,
    nearest: f64,
    face: u32,
}

/// The image of what is looked for: a point or a segment. A box around a segment that runs aslant
/// holds many times more faces than the segment meets, so that boxes aside of it are left out too.
struct Trail {
    around: Rect2,
    /// Unit normal of the segment, null for a point, and its distance from the origin.
    normal: Point2,
    at: f64,
}

impl Trail {
    /// Far above the rounding of an image, in its units.
    const ASIDE: f64 = 1e-3;

    /// Of the points of `ends` that have an image, one at least.
    fn new(ends: [Option<Point2>; 2]) -> Option<Self> {
        let around = image_of(ends.into_iter().flatten())?.grown(1e-6);
        let normal = match ends {
            [Some(a), Some(b)] => (b - a).perp().try_normalize().unwrap_or_default(),
            _ => Point2::ZERO,
        };
        let at = normal.dot(ends.into_iter().flatten().next()?);
        Some(Self { around, normal, at })
    }

    fn meets(&self, image: &Rect2) -> bool {
        if !image.overlaps(&self.around) {
            return false;
        }
        let (middle, half) = ((image.min + image.max) / 2.0, (image.max - image.min) / 2.0);
        (self.normal.dot(middle) - self.at).abs() <= self.normal.abs().dot(half) + Self::ASIDE
    }
}

struct Node {
    image: Rect2,
    /// Depth of the nearest point of the faces under it.
    nearest: f64,
    /// For a leaf, its part of `order`; otherwise `first` is the second child and `count` is zero.
    first: u32,
    count: u32,
}

impl Index {
    const LEAF: usize = 8;

    /// Halves of this many faces are worth another processor.
    const LARGE: usize = 1024;

    fn new(faces: &[Occluder]) -> Self {
        let leaf = |(face, f): (u32, &Occluder)| Leaf {
            image: f.image,
            nearest: f.nearest,
            face,
        };
        let mut order: Vec<Leaf> = (0..).zip(faces).map(leaf).collect();
        let mut nodes = Vec::new();
        if !order.is_empty() {
            Self::grow(&mut nodes, &mut order, 0);
        }
        Self { nodes, order }
    }

    fn grow(nodes: &mut Vec<Node>, part: &mut [Leaf], start: usize) {
        let (image, nearest) = part.iter().fold(
            (
                Rect2 {
                    min: Point2::INFINITY,
                    max: Point2::NEG_INFINITY,
                },
                f64::INFINITY,
            ),
            |(r, n), f| {
                (
                    Rect2 {
                        min: r.min.min(f.image.min),
                        max: r.max.max(f.image.max),
                    },
                    n.min(f.nearest),
                )
            },
        );
        let at = nodes.len();
        let leaf = part.len() <= Self::LEAF;
        nodes.push(Node {
            image,
            nearest,
            first: start as u32,
            count: if leaf { part.len() as u32 } else { 0 },
        });
        if leaf {
            return;
        }
        let size = image.size();
        let wide = size.x > size.y;
        let middle = |f: &Leaf| {
            let sum = f.image.min + f.image.max;
            if wide { sum.x } else { sum.y }
        };
        let half = part.len() / 2;
        part.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
        let apart = (half >= Self::LARGE).then(|| {
            let grown = |part: &mut [Leaf], start| {
                let mut nodes = Vec::with_capacity(part.len() / 2);
                Self::grow(&mut nodes, part, start);
                nodes
            };
            let (left, right) = part.split_at_mut(half);
            both(|| grown(left, start), || grown(right, start + half))
        });
        let Some((left, right)) = apart else {
            let (left, right) = part.split_at_mut(half);
            Self::grow(nodes, left, start);
            let second = nodes.len() as u32;
            if let Some(n) = nodes.get_mut(at) {
                n.first = second;
            }
            Self::grow(nodes, right, start + half);
            return;
        };
        // Laid flat as if one had been grown after the other.
        let mut put = |grown: Vec<Node>| {
            let from = nodes.len() as u32;
            nodes.extend(grown.into_iter().map(|n| Node {
                first: if n.count == 0 { n.first + from } else { n.first },
                ..n
            }));
            from
        };
        put(left);
        let second = put(right);
        if let Some(n) = nodes.get_mut(at) {
            n.first = second;
        }
    }

    /// Calls `each` with the faces whose image may meet `trail`, nearer than `farthest`, until it
    /// answers that one is enough.
    fn search(&self, trail: &Trail, farthest: f64, mut each: impl FnMut(usize) -> bool) {
        // Halved each time, a tree of 2³² faces is not this deep.
        let mut todo = [0u32; 64];
        let mut left = 1;
        while left > 0 {
            left -= 1;
            let Some(n) = todo.get(left).and_then(|at| self.nodes.get(*at as usize)) else {
                continue;
            };
            if n.nearest >= farthest || !trail.meets(&n.image) {
                continue;
            }
            if n.count == 0 {
                // The first child is where its parent was in the list, the second above it.
                if let Some([one, two]) = todo.get_mut(left..left + 2) {
                    (*one, *two) = (*one + 1, n.first);
                    left += 2;
                }
                continue;
            }
            let part = n.first as usize..(n.first + n.count) as usize;
            for f in self.order.get(part).unwrap_or_default() {
                if f.nearest < farthest && trail.meets(&f.image) && each(f.face as usize) {
                    return;
                }
            }
        }
    }
}

/// A piece of an edge, all visible or all hidden.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub range: [f64; 2],
    pub visible: bool,
}

fn image_of(points: impl IntoIterator<Item = Point2>) -> Option<Rect2> {
    let mut points = points.into_iter();
    let first = points.next()?;
    Some(points.fold(
        Rect2 {
            min: first,
            max: first,
        },
        |r, p| r.including(p),
    ))
}

impl<S: Source> Faces<S> {
    fn new(source: S, faces: Vec<Occluder>) -> Self {
        Self {
            source,
            index: Index::new(&faces),
            faces,
        }
    }

    fn occluder(source: &S, triangle: [Point3; 3]) -> Option<Occluder> {
        let mut beyond = triangle_normal(triangle)?;
        let away = source.away(beyond, triangle[0]);
        if away == 0.0 {
            return None;
        }
        if away < 0.0 {
            beyond = -beyond;
        }
        // What the cutting plane removes hides nothing either.
        let polygon = clip_polygon(&triangle, |p| source.front(p));
        if polygon.len() < 3 {
            return None;
        }
        let image = image_of(polygon.iter().filter_map(|p| source.image(*p)))?;
        let nearest = polygon
            .iter()
            .map(|p| source.depth(*p))
            .fold(f64::INFINITY, f64::min);
        let middle = polygon.iter().sum::<Point3>() / polygon.len() as f64;
        let mut sides = [(Vector3::ZERO, 0.0); MAX_SIDES];
        for (i, side) in sides.iter_mut().enumerate().take(polygon.len()) {
            *side = source.side(polygon[i], polygon[(i + 1) % polygon.len()], middle);
        }
        Some(Occluder {
            sides,
            beyond,
            distance: beyond.dot(triangle[0] - source.origin()),
            image,
            nearest,
        })
    }

    /// Adds the parts of the segment, within `range`, that the faces hide. With a negative `slack`,
    /// what is seen along the very border of a face is not hidden by it.
    fn hidden(&self, range: [f64; 2], a: Point3, b: Point3, slack: f64, out: &mut Vec<[f64; 2]>) {
        let ends = range.map(|t| a.lerp(b, t));
        let farthest = ends.map(|p| self.source.depth(p));
        let farthest = farthest[0].max(farthest[1]);
        let Some(trail) = Trail::new(ends.map(|p| self.source.image(p))) else {
            return;
        };
        let origin = self.source.origin();
        let (da, db) = (a - origin, b - origin);
        self.index.search(&trail, farthest, |i| {
            let Some(f) = self.faces.get(i) else { return false };
            let depth = f.distance + LENGTH_TOLERANCE;
            let start = clip_linear(range, f.beyond.dot(da) - depth, f.beyond.dot(db) - depth);
            out.extend(start.and_then(|start| {
                f.sides.iter().try_fold(start, |r, (n, w)| {
                    let slack = if *n == Vector3::ZERO { 0.0 } else { w + slack };
                    clip_linear(r, n.dot(da) + slack, n.dot(db) + slack)
                })
            }));
            false
        });
    }

    /// Calls `each` with the faces that may be in line with the source and the segment.
    fn along(&self, a: Point3, b: Point3, each: &mut impl FnMut(usize)) {
        if let Some(trail) = Trail::new([a, b].map(|p| self.source.image(p))) {
            self.index.search(&trail, f64::INFINITY, |i| {
                each(i);
                false
            });
        }
    }

    /// Whether a face hides a point.
    fn hides(&self, p: Point3) -> bool {
        let Some(trail) = Trail::new([self.source.image(p), None]) else {
            return true;
        };
        let d = p - self.source.origin();
        let mut hidden = false;
        self.index.search(&trail, self.source.depth(p), |i| {
            hidden |= self.faces.get(i).is_some_and(|f| {
                f.beyond.dot(d) >= f.distance + LENGTH_TOLERANCE
                    && f.sides
                        .iter()
                        .all(|(n, w)| *n == Vector3::ZERO || n.dot(d) + w >= -SIDE_SLACK)
            });
            hidden
        });
        hidden
    }

    /// Whether a single face hides the whole of a convex figure given by its corners, and with it
    /// everything the figure itself could hide.
    fn covers(&self, corners: &[Point3]) -> bool {
        /// How far inside the border of the face the figure must be, metres.
        const INSIDE: f64 = 1e-6;
        let Some(trail) = Trail::new([corners.first().and_then(|p| self.source.image(*p)), None]) else {
            return false;
        };
        if corners.iter().any(|p| self.source.front(*p) < 0.0) {
            return false;
        }
        let origin = self.source.origin();
        let farthest = self.source.depth(corners[0]);
        let mut covered = false;
        self.index.search(&trail, farthest, |i| {
            covered = self.faces.get(i).is_some_and(|f| {
                corners.iter().all(|p| {
                    let d = *p - origin;
                    f.beyond.dot(d) > f.distance + 2.0 * LENGTH_TOLERANCE
                        && f.sides
                            .iter()
                            .all(|(n, w)| *n == Vector3::ZERO || n.dot(d) + w > INSIDE)
                })
            });
            covered
        });
        covered
    }

    /// The same faces without those another one covers: they hide nothing more.
    fn thinned(self, corners: impl Fn(usize) -> Option<[Point3; 3]> + Sync) -> Self
    where
        S: Sync,
    {
        let places: Vec<usize> = (0..self.faces.len()).collect();
        let kept = spread(&places, |i| !corners(*i).is_some_and(|c| self.covers(&c)));
        let faces = self.faces.into_iter().zip(kept);
        Self::new(self.source, faces.filter_map(|(f, k)| k.then_some(f)).collect())
    }
}

/// Cuts a segment of the given length into spans, from the parts of `range` that are hidden.
fn spans(range: [f64; 2], mut hidden: Vec<[f64; 2]>, length: f64) -> Vec<Span> {
    hidden.sort_by(|x, y| x[0].total_cmp(&y[0]));
    // Pieces shorter than the tolerance are noise where faces touch.
    let shortest = 2.0 * LENGTH_TOLERANCE / length.max(LENGTH_TOLERANCE);
    let mut spans: Vec<Span> = Vec::new();
    let mut push = |range: [f64; 2], visible: bool| match spans.last_mut() {
        Some(last) if last.visible == visible => last.range[1] = range[1],
        _ => spans.push(Span { range, visible }),
    };
    let mut at = range[0];
    for [t0, t1] in hidden {
        if t1 - t0.max(at) <= shortest {
            continue;
        }
        if t0 - at > shortest {
            push([at, t0], true);
            at = t0;
        }
        push([at, t1], false);
        at = t1;
    }
    if range[1] - at > shortest {
        push([at, range[1]], true);
    } else if let Some(last) = spans.last_mut() {
        last.range[1] = range[1];
    }
    spans
}

impl Occluders {
    pub fn new(projector: &Projector, faces: impl IntoIterator<Item = [Point3; 3]>) -> Self {
        let faces = faces
            .into_iter()
            .filter_map(|t| Faces::occluder(projector, t))
            .collect();
        Self(Faces::new(*projector, faces))
    }

    /// Every face of the scene's visible objects.
    pub fn of_scene(projector: &Projector, scene: &Scene) -> Self {
        let faces = scene.visible().flat_map(|(_, o)| o.mesh.faces());
        Self::new(projector, faces.chain(scene.shown_caps()))
    }

    /// Only the faces that can hide something in the frame.
    fn in_frame(projector: &Projector, scene: &Scene, frame: &Frame) -> Self {
        let window = projector.window().grown(1e-3);
        let shown: Vec<[Point3; 3]> = scene
            .visible()
            .filter(|(_, o)| frame.may_show(o))
            .flat_map(|(_, o)| o.mesh.faces())
            .chain(scene.shown_caps())
            .collect();
        let found = gather(&shown, |t, out| {
            let f = Faces::occluder(projector, *t);
            out.extend(f.filter(|f| f.image.overlaps(&window)).map(|f| (f, *t)));
        });
        let (faces, corners): (Vec<_>, Vec<_>) = found.into_iter().unzip();
        Self(Faces::new(*projector, faces).thinned(|i| corners.get(i).copied()))
    }

    /// Cuts the segment from `a` to `b` where it goes in and out of sight. Only the part beyond the
    /// cutting plane is returned, in order from `a` to `b`.
    pub fn split(&self, a: Point3, b: Point3) -> Vec<Span> {
        let Some(range) = self.0.source.clip_near(a, b) else {
            return Vec::new();
        };
        let mut hidden = Vec::new();
        self.0.hidden(range, a, b, SIDE_SLACK, &mut hidden);
        spans(range, hidden, (b - a).length())
    }

    /// Whether something stands between the eye and a point, or the point is not in front of it.
    pub fn hides(&self, p: Point3) -> bool {
        self.0.hides(p)
    }

    /// Whether a single face hides the whole of a convex figure given by its corners. When it does
    /// not, the figure may still be hidden by several.
    pub fn covers(&self, corners: &[Point3]) -> bool {
        self.0.covers(corners)
    }
}

/// How an edge weighs in the drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeRole {
    /// The outline of an object, or a meeting of walls, floor and ceiling.
    Primary,
    /// A fold within an object.
    Secondary,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnEdge {
    pub a: Point3,
    pub b: Point3,
    /// Index of its object in the scene.
    pub object: usize,
    pub role: EdgeRole,
    pub visible: bool,
    /// Whether two faces meet there at an angle, or one ends: an edge from any point of view.
    pub crease: bool,
    /// Whether `a` and `b` are ends of the edge itself, and not where it goes out of sight.
    pub whole: [bool; 2],
}

/// The pyramid of what the window shows, a little enlarged.
pub struct Frame {
    eye: Point3,
    /// Inward normals of its four sides, and of the plane through the eye square to the sight.
    sides: [Vector3; 5],
}

impl Frame {
    pub fn new(projector: &Projector) -> Self {
        let w = projector.window().grown(1e-3 * projector.focal());
        let (b, f) = (projector.basis(), projector.focal());
        Self {
            eye: projector.eye(),
            sides: [
                b.right * f - b.forward * w.min.x,
                b.forward * w.max.x - b.right * f,
                b.up * f - b.forward * w.min.y,
                b.forward * w.max.y - b.up * f,
                b.forward,
            ],
        }
    }

    /// `false` when the object is surely out of the picture.
    pub fn may_show(&self, o: &Object) -> bool {
        let [lo, hi] = o.bounds;
        self.sides.iter().all(|n| {
            let most = Point3::select(n.cmpge(Point3::ZERO), hi, lo);
            n.dot(most - self.eye) >= 0.0
        })
    }

    /// The part of a segment in the picture.
    pub fn keep(&self, a: Point3, b: Point3) -> Option<[f64; 2]> {
        let (da, db) = (a - self.eye, b - self.eye);
        self.sides
            .iter()
            .try_fold([0.0, 1.0], |r, n| clip_linear(r, n.dot(da), n.dot(db)))
    }
}

/// What an observer sees of a scene.
pub struct Sight {
    pub frame: Frame,
    pub occluders: Occluders,
}

impl Sight {
    pub fn new(projector: &Projector, scene: &Scene) -> Self {
        let frame = Frame::new(projector);
        let occluders = Occluders::in_frame(projector, scene, &frame);
        Self { frame, occluders }
    }

    /// The parts of a segment that are seen in the picture.
    pub fn seen(&self, a: Point3, b: Point3) -> Vec<[Point3; 2]> {
        let Some([t0, t1]) = self.frame.keep(a, b) else {
            return Vec::new();
        };
        let (a, b) = (a.lerp(b, t0), a.lerp(b, t1));
        let spans = self.occluders.split(a, b).into_iter();
        spans
            .filter(|s| s.visible)
            .map(|s| s.range.map(|t| a.lerp(b, t)))
            .collect()
    }

    /// Every edge of the scene in the picture, cut into visible and hidden parts.
    pub fn edges(&self, scene: &Scene) -> Vec<DrawnEdge> {
        let eye = self.occluders.0.source.eye();
        let edges: Vec<_> = scene
            .visible()
            .filter(|(_, o)| self.frame.may_show(o))
            .flat_map(|(object, o)| {
                o.edges
                    .iter()
                    .map(move |e| (object, o.category.is_structure(), e))
            })
            .collect();
        let mut all = gather(&edges, |(object, structure, e), out| {
            let (outline, crease) = (e.is_outline(eye), e.is_crease());
            if !outline && !crease {
                return;
            }
            let Some([t0, t1]) = self.frame.keep(e.a, e.b) else {
                return;
            };
            let (a, b) = (e.a.lerp(e.b, t0), e.a.lerp(e.b, t1));
            let role = if outline || *structure {
                EdgeRole::Primary
            } else {
                EdgeRole::Secondary
            };
            out.extend(self.occluders.split(a, b).into_iter().map(|s| DrawnEdge {
                a: a.lerp(b, s.range[0]),
                b: a.lerp(b, s.range[1]),
                object: *object,
                role,
                visible: s.visible,
                crease,
                whole: [t0 == 0.0 && s.range[0] == 0.0, t1 == 1.0 && s.range[1] == 1.0],
            }));
        });
        all.extend(self.seams(scene));
        all
    }

    /// The lines where objects go through each other: edges of what is seen, though of no mesh.
    fn seams(&self, scene: &Scene) -> Vec<DrawnEdge> {
        let lines = seams(scene.visible().filter(|(_, o)| self.frame.may_show(o)));
        let steps: Vec<_> = lines
            .iter()
            .flat_map(|(object, run)| run.windows(2).map(|w| (*object, [w[0], w[1]])))
            .collect();
        gather(&steps, |(object, [from, to]), out| {
            let Some([t0, t1]) = self.frame.keep(*from, *to) else {
                return;
            };
            let (a, b) = (from.lerp(*to, t0), from.lerp(*to, t1));
            out.extend(self.occluders.split(a, b).into_iter().map(|s| DrawnEdge {
                a: a.lerp(b, s.range[0]),
                b: a.lerp(b, s.range[1]),
                object: *object,
                role: EdgeRole::Primary,
                visible: s.visible,
                crease: true,
                whole: [t0 == 0.0 && s.range[0] == 0.0, t1 == 1.0 && s.range[1] == 1.0],
            }));
        })
    }
}

/// Every edge of the scene in the picture, cut into visible and hidden parts.
pub fn drawn_edges(projector: &Projector, scene: &Scene) -> Vec<DrawnEdge> {
    Sight::new(projector, scene).edges(scene)
}
