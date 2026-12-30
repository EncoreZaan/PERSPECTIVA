use perspectiva_geometry::{Point3, Vector3, triangle_normal};
use std::collections::HashMap;

/// Triangles over shared vertices, counter-clockwise seen from their front.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<Point3>,
    pub triangles: Vec<[u32; 3]>,
}

/// An edge of a mesh with the outward normals of the one or two faces it borders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TopoEdge {
    pub a: Point3,
    pub b: Point3,
    pub normals: [Option<Vector3>; 2],
    /// More than two faces meet there, or they are wound against each other: always drawn.
    pub irregular: bool,
}

/// Cosine under which two faces make a visible crease (20°); flatter ones are one smooth surface.
const CREASE_COSINE: f64 = 0.939_692_620_785_908_4;

impl TopoEdge {
    /// Whether the edge shows whatever the point of view.
    pub fn is_crease(&self) -> bool {
        match self.normals {
            [Some(m), Some(n)] => self.irregular || m.dot(n) < CREASE_COSINE,
            _ => true,
        }
    }

    /// Whether, seen from `eye`, one of its faces is turned to the eye and the other away, or it
    /// borders a single face: the edge is then on the outline of its object.
    pub fn is_outline(&self, eye: Point3) -> bool {
        match self.normals {
            [Some(m), Some(n)] => {
                let d = eye - self.a;
                (m.dot(d) > 0.0) != (n.dot(d) > 0.0)
            }
            _ => true,
        }
    }
}

impl Mesh {
    /// Lowest and highest corners; both at the origin for an empty mesh.
    pub fn bounds(&self) -> [Point3; 2] {
        let mut points = self.positions.iter();
        let first = points.next().copied().unwrap_or_default();
        points.fold([first; 2], |[lo, hi], p| [lo.min(*p), hi.max(*p)])
    }

    pub fn corners(&self, [a, b, c]: [u32; 3]) -> Option<[Point3; 3]> {
        let at = |i: u32| self.positions.get(i as usize).copied();
        Some([at(a)?, at(b)?, at(c)?])
    }

    pub fn faces(&self) -> impl Iterator<Item = [Point3; 3]> + '_ {
        self.triangles.iter().filter_map(|t| self.corners(*t))
    }

    /// Adds a quadrilateral given counter-clockwise seen from its front.
    pub fn add_quad(&mut self, corners: [Point3; 4]) {
        let i = self.positions.len() as u32;
        self.positions.extend(corners);
        self.triangles.extend([[i, i + 1, i + 2], [i, i + 2, i + 3]]);
    }

    pub fn append(&mut self, other: &Mesh) {
        let i = self.positions.len() as u32;
        self.positions.extend(&other.positions);
        self.triangles
            .extend(other.triangles.iter().map(|t| t.map(|v| v + i)));
    }

    /// Merges vertices less than about `tolerance` apart, which formats that repeat the vertices
    /// of every face need before their edges can be found.
    pub fn welded(&self, tolerance: f64) -> Self {
        let mut index = HashMap::new();
        let mut out = Self::default();
        let map: Vec<u32> = self
            .positions
            .iter()
            .map(|p| {
                *index
                    .entry((*p / tolerance).round().as_i64vec3())
                    .or_insert_with(|| {
                        out.positions.push(*p);
                        out.positions.len() as u32 - 1
                    })
            })
            .collect();
        out.triangles = self
            .triangles
            .iter()
            .filter_map(|t| {
                Some([
                    *map.get(t[0] as usize)?,
                    *map.get(t[1] as usize)?,
                    *map.get(t[2] as usize)?,
                ])
            })
            .filter(|[a, b, c]| a != b && b != c && c != a)
            .collect();
        out
    }

    /// The edges that can show: those between coplanar triangles are left out. Order is that of
    /// the triangles, so the same mesh always gives the same list.
    pub fn edges(&self) -> Vec<TopoEdge> {
        let mut index: HashMap<(u32, u32), usize> = HashMap::new();
        let mut edges: Vec<(TopoEdge, bool)> = Vec::new();
        for t in &self.triangles {
            let Some(corners) = self.corners(*t) else { continue };
            let Some(normal) = triangle_normal(corners) else {
                continue;
            };
            for k in 0..3 {
                let (i, j) = (t[k], t[(k + 1) % 3]);
                let forward = i < j;
                let known = index.get(&(i.min(j), i.max(j))).and_then(|&n| edges.get_mut(n));
                match known {
                    None => {
                        index.insert((i.min(j), i.max(j)), edges.len());
                        let (a, b) = (corners[k], corners[(k + 1) % 3]);
                        edges.push((
                            TopoEdge {
                                a,
                                b,
                                normals: [Some(normal), None],
                                irregular: false,
                            },
                            forward,
                        ));
                    }
                    Some((e, first_forward)) if e.normals[1].is_none() => {
                        // Neighbours wound alike run along their common edge in opposite senses.
                        e.irregular = *first_forward == forward;
                        e.normals[1] = Some(if e.irregular { -normal } else { normal });
                    }
                    Some((e, _)) => e.irregular = true,
                }
            }
        }
        let flat =
            |e: &TopoEdge| matches!(e.normals, [Some(m), Some(n)] if !e.irregular && m.dot(n) > 1.0 - 1e-9);
        edges.into_iter().map(|(e, _)| e).filter(|e| !flat(e)).collect()
    }
}
