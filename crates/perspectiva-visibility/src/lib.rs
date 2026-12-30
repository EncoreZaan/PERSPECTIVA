//! Hidden-line removal in central projection, computed on the geometry and not on pixels.
//!
//! The points a convex face hides from an eye are those inside the pyramid of the eye and the face,
//! beyond the face's plane. That region is an intersection of half-spaces, so what it hides of a
//! segment is a single interval, found exactly by clipping. The hidden part of an edge is the union
//! of these intervals over all faces. See `docs/GEOMETRY.md` for tolerances and limits.

use perspectiva_geometry::{
    LENGTH_TOLERANCE, Point2, Point3, Rect2, Vector3, clip_linear, clip_polygon, triangle_normal,
};
use perspectiva_projection::Projector;
use perspectiva_scene::{Object, Scene, TopoEdge};

/// Slack of the pyramid's sides, metres. A line running exactly behind the common edge of two faces
/// must be hidden by them, so the sides are inclusive.
const SIDE_SLACK: f64 = 1e-7;

/// A triangle cut by the cutting plane has four sides at most.
const MAX_SIDES: usize = 4;

struct Occluder {
    /// Inward normals of planes through the eye and each side. Those not used are null: every
    /// point is inside them.
    sides: [Vector3; MAX_SIDES],
    /// Unit normal of the face, away from the eye, and its distance from the eye.
    beyond: Vector3,
    distance: f64,
    image: Rect2,
    nearest: f64,
}

/// The faces that can hide something from an observer.
pub struct Occluders {
    projector: Projector,
    faces: Vec<Occluder>,
    index: Index,
}

/// The faces by where their images are, so that an edge is only compared with those it can meet. A
/// tree of boxes, halved again and again across their longer side; it is laid flat, the first child
/// of a node following it.
#[derive(Default)]
struct Index {
    nodes: Vec<Node>,
    /// Faces in the order of the leaves.
    order: Vec<u32>,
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

    fn new(faces: &[Occluder]) -> Self {
        let mut out = Self {
            nodes: Vec::new(),
            order: (0..faces.len() as u32).collect(),
        };
        let mut order = std::mem::take(&mut out.order);
        if !order.is_empty() {
            out.grow(faces, &mut order, 0);
        }
        out.order = order;
        out
    }

    fn grow(&mut self, faces: &[Occluder], part: &mut [u32], start: usize) {
        let all = part.iter().filter_map(|i| faces.get(*i as usize));
        let (image, nearest) = all.fold(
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
        let at = self.nodes.len();
        let leaf = part.len() <= Self::LEAF;
        self.nodes.push(Node {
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
        let middle = |i: &u32| {
            let sum = faces
                .get(*i as usize)
                .map_or(Point2::ZERO, |f| f.image.min + f.image.max);
            if wide { sum.x } else { sum.y }
        };
        let half = part.len() / 2;
        part.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
        let (left, right) = part.split_at_mut(half);
        self.grow(faces, left, start);
        let second = self.nodes.len() as u32;
        if let Some(n) = self.nodes.get_mut(at) {
            n.first = second;
        }
        self.grow(faces, right, start + half);
    }

    /// Calls `each` with the faces whose image may meet `image`, nearer than `farthest`.
    fn search(&self, image: &Rect2, farthest: f64, mut each: impl FnMut(usize)) {
        let mut todo = vec![0];
        while let Some(at) = todo.pop() {
            let Some(n) = self.nodes.get(at) else { continue };
            if n.nearest >= farthest || !n.image.overlaps(image) {
                continue;
            }
            if n.count == 0 {
                todo.extend([at + 1, n.first as usize]);
                continue;
            }
            let part = n.first as usize..(n.first + n.count) as usize;
            for i in self.order.get(part).unwrap_or_default() {
                each(*i as usize);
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

impl Occluders {
    pub fn new(projector: &Projector, faces: impl IntoIterator<Item = [Point3; 3]>) -> Self {
        let near = projector.near();
        let faces = faces
            .into_iter()
            .filter_map(|t| Self::occluder(projector, near, t))
            .collect();
        Self::indexed(projector, faces)
    }

    fn indexed(projector: &Projector, faces: Vec<Occluder>) -> Self {
        Self {
            projector: *projector,
            index: Index::new(&faces),
            faces,
        }
    }

    /// Every face of the scene's visible objects.
    pub fn of_scene(projector: &Projector, scene: &Scene) -> Self {
        Self::new(projector, scene.visible().flat_map(|(_, o)| o.mesh.faces()))
    }

    /// Only the faces that can hide something in the frame.
    fn in_frame(projector: &Projector, scene: &Scene, frame: &Frame) -> Self {
        let near = projector.near();
        let window = projector.window().grown(1e-3);
        let faces = scene
            .visible()
            .filter(|(_, o)| frame.may_show(o))
            .flat_map(|(_, o)| o.mesh.faces())
            .filter_map(|t| Self::occluder(projector, near, t))
            .filter(|f| f.image.overlaps(&window))
            .collect();
        Self::indexed(projector, faces)
    }

    fn occluder(projector: &Projector, near: f64, triangle: [Point3; 3]) -> Option<Occluder> {
        let eye = projector.eye();
        let mut beyond = triangle_normal(triangle)?;
        let mut distance = beyond.dot(triangle[0] - eye);
        if distance < 0.0 {
            (beyond, distance) = (-beyond, -distance);
        }
        // Seen edge-on, a face hides nothing.
        if distance <= LENGTH_TOLERANCE {
            return None;
        }
        // What the cutting plane removes hides nothing either.
        let polygon = clip_polygon(&triangle, |p| projector.depth(p) - near);
        if polygon.len() < 3 {
            return None;
        }
        let image = image_of(polygon.iter().filter_map(|p| projector.project(*p)))?;
        let nearest = polygon
            .iter()
            .map(|p| projector.depth(*p))
            .fold(f64::INFINITY, f64::min);
        let middle = polygon.iter().sum::<Point3>() / polygon.len() as f64 - eye;
        let mut sides = [Vector3::ZERO; MAX_SIDES];
        for (i, side) in sides.iter_mut().enumerate().take(polygon.len()) {
            let n = (polygon[i] - eye).cross(polygon[(i + 1) % polygon.len()] - eye);
            if let Some(n) = n.try_normalize() {
                *side = if n.dot(middle) < 0.0 { -n } else { n };
            }
        }
        Some(Occluder {
            sides,
            beyond,
            distance,
            image,
            nearest,
        })
    }

    /// Cuts the segment from `a` to `b` where it goes in and out of sight. Only the part beyond the
    /// cutting plane is returned, in order from `a` to `b`.
    pub fn split(&self, a: Point3, b: Point3) -> Vec<Span> {
        let Some(range) = self.projector.clip_near(a, b) else {
            return Vec::new();
        };
        let ends = range.map(|t| a.lerp(b, t));
        let farthest = ends.map(|p| self.projector.depth(p));
        let farthest = farthest[0].max(farthest[1]);
        let Some(image) = image_of(ends.into_iter().filter_map(|p| self.projector.project(p))) else {
            return Vec::new();
        };
        let image = image.grown(1e-6);
        let eye = self.projector.eye();
        let (da, db) = (a - eye, b - eye);

        let mut hidden: Vec<[f64; 2]> = Vec::new();
        self.index.search(&image, farthest, |i| {
            let Some(f) = self
                .faces
                .get(i)
                .filter(|f| f.nearest < farthest && f.image.overlaps(&image))
            else {
                return;
            };
            let depth = f.distance + LENGTH_TOLERANCE;
            let start = clip_linear(range, f.beyond.dot(da) - depth, f.beyond.dot(db) - depth);
            hidden.extend(start.and_then(|start| {
                f.sides.iter().try_fold(start, |r, n| {
                    clip_linear(r, n.dot(da) + SIDE_SLACK, n.dot(db) + SIDE_SLACK)
                })
            }));
        });
        hidden.sort_by(|x, y| x[0].total_cmp(&y[0]));

        // Pieces shorter than the tolerance are noise where faces touch.
        let shortest = 2.0 * LENGTH_TOLERANCE / (b - a).length().max(LENGTH_TOLERANCE);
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
}

/// The pyramid of what the window shows, a little enlarged.
struct Frame {
    eye: Point3,
    /// Inward normals of its four sides, and of the plane through the eye square to the sight.
    sides: [Vector3; 5],
}

impl Frame {
    fn new(projector: &Projector) -> Self {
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
    fn may_show(&self, o: &Object) -> bool {
        let [lo, hi] = o.bounds;
        self.sides.iter().all(|n| {
            let most = Point3::select(n.cmpge(Point3::ZERO), hi, lo);
            n.dot(most - self.eye) >= 0.0
        })
    }

    /// The part of a segment in the picture.
    fn keep(&self, a: Point3, b: Point3) -> Option<[f64; 2]> {
        let (da, db) = (a - self.eye, b - self.eye);
        self.sides
            .iter()
            .try_fold([0.0, 1.0], |r, n| clip_linear(r, n.dot(da), n.dot(db)))
    }
}

/// Every edge of the scene in the picture, cut into visible and hidden parts.
pub fn drawn_edges(projector: &Projector, scene: &Scene) -> Vec<DrawnEdge> {
    let frame = Frame::new(projector);
    let occluders = Occluders::in_frame(projector, scene, &frame);
    let eye = projector.eye();
    let mut out = Vec::new();
    for (object, o) in scene.visible().filter(|(_, o)| frame.may_show(o)) {
        for e in o.edges.iter() {
            let outline = e.is_outline(eye);
            if !outline && !e.is_crease() {
                continue;
            }
            let Some([t0, t1]) = frame.keep(e.a, e.b) else {
                continue;
            };
            let e = TopoEdge {
                a: e.a.lerp(e.b, t0),
                b: e.a.lerp(e.b, t1),
                ..*e
            };
            let role = if outline || o.category.is_structure() {
                EdgeRole::Primary
            } else {
                EdgeRole::Secondary
            };
            out.extend(occluders.split(e.a, e.b).into_iter().map(|s| DrawnEdge {
                a: e.a.lerp(e.b, s.range[0]),
                b: e.a.lerp(e.b, s.range[1]),
                object,
                role,
                visible: s.visible,
            }));
        }
    }
    out
}
