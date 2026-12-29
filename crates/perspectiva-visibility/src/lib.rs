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
use perspectiva_scene::Scene;

/// Slack of the pyramid's sides, metres. A line running exactly behind the common edge of two faces
/// must be hidden by them, so the sides are inclusive.
const SIDE_SLACK: f64 = 1e-7;

struct Occluder {
    /// Inward normals of planes through the eye and each side.
    sides: Vec<Vector3>,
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
        Self {
            projector: *projector,
            faces,
        }
    }

    /// Every face of the scene's visible objects.
    pub fn of_scene(projector: &Projector, scene: &Scene) -> Self {
        Self::new(projector, scene.visible().flat_map(|(_, o)| o.mesh.faces()))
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
        let sides = (0..polygon.len())
            .filter_map(|i| {
                let n = (polygon[i] - eye)
                    .cross(polygon[(i + 1) % polygon.len()] - eye)
                    .try_normalize()?;
                Some(if n.dot(middle) < 0.0 { -n } else { n })
            })
            .collect();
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

        let mut hidden: Vec<[f64; 2]> = self
            .faces
            .iter()
            .filter(|f| f.nearest < farthest && f.image.overlaps(&image))
            .filter_map(|f| {
                let depth = f.distance + LENGTH_TOLERANCE;
                let start = clip_linear(range, f.beyond.dot(da) - depth, f.beyond.dot(db) - depth)?;
                f.sides.iter().try_fold(start, |r, n| {
                    clip_linear(r, n.dot(da) + SIDE_SLACK, n.dot(db) + SIDE_SLACK)
                })
            })
            .collect();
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

/// Every edge of the scene that shows from the observer's place, cut into visible and hidden parts.
pub fn drawn_edges(projector: &Projector, scene: &Scene) -> Vec<DrawnEdge> {
    let occluders = Occluders::of_scene(projector, scene);
    let eye = projector.eye();
    let mut out = Vec::new();
    for (object, o) in scene.visible() {
        for e in o.mesh.edges() {
            let outline = e.is_outline(eye);
            if !outline && !e.is_crease() {
                continue;
            }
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
