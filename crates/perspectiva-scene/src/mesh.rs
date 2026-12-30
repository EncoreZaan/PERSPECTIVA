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

/// Merges points less than about `tolerance` apart: those left, and the one each point became.
pub fn weld(points: &[Point3], tolerance: f64) -> (Vec<Point3>, Vec<u32>) {
    /// How near the side of its cell a point is looked for in the next one too: computed twice,
    /// the same corner may fall on either side.
    const EDGE: f64 = 0.01;
    let mut index: HashMap<_, u32> = HashMap::new();
    let mut kept: Vec<Point3> = Vec::new();
    let map = points
        .iter()
        .map(|p| {
            let q = *p / tolerance;
            let cell = q.round();
            let off = q - cell;
            let next = Point3::select(
                off.abs().cmpgt(Point3::splat(0.5 - EDGE)),
                off.signum(),
                Point3::ZERO,
            );
            let known = (0..8).find_map(|i| {
                let pick = |bit: usize, v: f64| if i >> bit & 1 == 1 { v } else { 0.0 };
                let step = Point3::new(pick(0, next.x), pick(1, next.y), pick(2, next.z));
                index.get(&(cell + step).as_i64vec3()).copied()
            });
            known.unwrap_or_else(|| {
                kept.push(*p);
                let i = kept.len() as u32 - 1;
                index.insert(cell.as_i64vec3(), i);
                i
            })
        })
        .collect();
    (kept, map)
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
        let (positions, map) = weld(&self.positions, tolerance);
        let mut out = Self {
            positions,
            ..Self::default()
        };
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

    /// Winds every triangle like its neighbours, and those of a closed body so that their front is
    /// outside. Programs where faces are drawn one by one leave them turned either way.
    pub fn outward(&mut self) {
        let mut sides: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (i, t) in self.triangles.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                sides.entry((a.min(b), a.max(b))).or_default().push(i);
            }
        }
        let volume = |t: [u32; 3], from: Point3| {
            let [a, b, c] = self.corners(t)?;
            Some((a - from).dot((b - from).cross(c - from)))
        };
        let mut turned: Vec<Option<bool>> = vec![None; self.triangles.len()];
        for start in 0..self.triangles.len() {
            if turned[start].is_some() {
                continue;
            }
            turned[start] = Some(false);
            let (mut body, mut next) = (vec![start], 0);
            let mut closed = true;
            while let Some(&i) = body.get(next) {
                next += 1;
                let (t, own) = (self.triangles[i], turned[i] == Some(true));
                for k in 0..3 {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    let around = sides.get(&(a.min(b), a.max(b))).map_or(&[][..], Vec::as_slice);
                    // Where more than two meet, nothing says which goes with which.
                    let [u, v] = around else {
                        closed = false;
                        continue;
                    };
                    let j = if *u == i { *v } else { *u };
                    let n = self.triangles[j];
                    let alike = (0..3).any(|k| (n[k], n[(k + 1) % 3]) == (a, b));
                    if turned[j].is_none() {
                        turned[j] = Some(alike != own);
                        body.push(j);
                    }
                }
            }
            let from = self.corners(self.triangles[start]).map_or(Point3::ZERO, |c| c[0]);
            let sum = |of: &dyn Fn(usize, bool) -> f64| -> f64 {
                body.iter().map(|&i| of(i, turned[i] == Some(true))).sum()
            };
            let inside_out = if closed {
                sum(&|i, back| volume(self.triangles[i], from).unwrap_or(0.0) * if back { -1.0 } else { 1.0 })
                    < 0.0
            } else {
                // A sheet has no outside: the side most of it was drawn on is kept.
                sum(&|_, back| if back { -1.0 } else { 1.0 }) < 0.0
            };
            if inside_out {
                for &i in &body {
                    turned[i] = turned[i].map(|t| !t);
                }
            }
        }
        for (t, back) in self.triangles.iter_mut().zip(turned) {
            if back == Some(true) {
                t.swap(1, 2);
            }
        }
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
