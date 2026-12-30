use crate::{Mesh, Object, Scene, TopoEdge};
use perspectiva_geometry::{
    LENGTH_TOLERANCE, Plane3, Point3, clip_linear, clip_polygon, spread, triangle_normal,
};

/// The part of a segment on the positive side of every plane.
fn keep(planes: &[&Plane3], a: Point3, b: Point3) -> Option<[Point3; 2]> {
    let range = planes.iter().try_fold([0.0, 1.0], |r, p| {
        clip_linear(r, p.signed_distance(a), p.signed_distance(b))
    })?;
    let ends = range.map(|t| a.lerp(b, t));
    (ends[0].distance(ends[1]) > LENGTH_TOLERANCE).then_some(ends)
}

impl Scene {
    /// The scene cut open: only what is on the positive side of every plane is left, and
    /// `section` holds the lines the planes draw through the objects. Objects keep their places in
    /// the list, emptied when nothing is left of them.
    pub fn cut(&self, planes: &[Plane3]) -> Self {
        let mut out = self.clone();
        let mut through = Vec::new();
        for (i, o) in out.objects.iter_mut().enumerate() {
            let (mut crossing, mut gone) = (Vec::new(), false);
            for p in planes {
                let [lo, hi] = o.bounds;
                // The corners of the bounding box farthest along the plane's normal, and against it.
                let along = p.normal.cmpge(Point3::ZERO);
                let (most, least) = (Point3::select(along, hi, lo), Point3::select(along, lo, hi));
                gone |= p.signed_distance(most) <= LENGTH_TOLERANCE;
                if p.signed_distance(least) < -LENGTH_TOLERANCE {
                    crossing.push(p);
                }
            }
            if gone {
                *o = Object {
                    visible: o.visible,
                    ..Object::new(&*o.id, &*o.name, o.category, Mesh::default())
                };
            } else if !crossing.is_empty() {
                through.push((i, o.clone(), crossing));
            }
        }
        let cuts = spread(&through, |(_, o, crossing)| o.cut(crossing));
        for ((i, ..), (cut, lines)) in through.iter().zip(cuts) {
            out.section.extend(lines.into_iter().map(|l| (*i, l)));
            if let Some(o) = out.objects.get_mut(*i) {
                *o = cut;
            }
        }
        out
    }
}

impl Object {
    fn cut(&self, planes: &[&Plane3]) -> (Self, Vec<[Point3; 2]>) {
        let mut mesh = Mesh::default();
        let mut lines = Vec::new();
        for t in self.mesh.faces() {
            if planes
                .iter()
                .all(|p| t.iter().all(|c| p.signed_distance(*c) >= 0.0))
            {
                let i = mesh.positions.len() as u32;
                mesh.positions.extend(t);
                mesh.triangles.push([i, i + 1, i + 2]);
                continue;
            }
            let mut polygon = t.to_vec();
            for p in planes {
                polygon = clip_polygon(&polygon, |q| p.signed_distance(q));
            }
            // A fan from one corner: the polygon is convex.
            let i = mesh.positions.len() as u32;
            for k in 2..polygon.len() as u32 {
                mesh.triangles.push([i, i + k - 1, i + k]);
            }
            mesh.positions.extend(polygon);

            for (k, p) in planes.iter().enumerate() {
                let d = t.map(|c| p.signed_distance(c));
                let mut through = Vec::with_capacity(2);
                for a in 0..3 {
                    let b = (a + 1) % 3;
                    if (d[a] >= 0.0) != (d[b] >= 0.0) {
                        through.push(t[a].lerp(t[b], d[a] / (d[a] - d[b])));
                    }
                }
                // A face lying nearly in the plane would give a line of noise.
                let square = triangle_normal(t).is_some_and(|n| n.dot(p.normal).abs() < 1.0 - 1e-6);
                if let ([a, b], true) = (&through[..], square) {
                    let others: Vec<&Plane3> = planes
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| *j != k)
                        .map(|(_, q)| *q)
                        .collect();
                    lines.extend(keep(&others, *a, *b));
                }
            }
        }
        // The edges are those of the whole object, shortened: found again on the pieces, every side
        // of the cut would be one.
        let edges = self
            .edges
            .iter()
            .filter_map(|e| {
                let [a, b] = keep(planes, e.a, e.b)?;
                Some(TopoEdge { a, b, ..*e })
            })
            .collect();
        let bounds = mesh.bounds();
        let opaque = self.opaque.as_ref().map(|m| {
            let whole = Self {
                mesh: m.clone(),
                edges: Vec::new().into(),
                opaque: None,
                ..self.clone()
            };
            whole.cut(planes).0.mesh
        });
        let object = Self {
            mesh: mesh.into(),
            edges,
            bounds,
            opaque,
            ..self.clone()
        };
        (object, lines)
    }
}
