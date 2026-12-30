//! What readers of surface modellers have in common: faces drawn one by one, in groups within groups.
//! They become objects, then the bytes of a GLB file, which is how a project keeps any model.

use crate::category::word_for;
use crate::{ImportError, MAX_TRIANGLES, category_of};
use perspectiva_geometry::{LENGTH_TOLERANCE, LengthUnit, Point3, UpAxis, Vector3, source_to_world};
use perspectiva_scene::{Category, Mesh};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// A group, or a component where it stands.
#[derive(Clone, Debug, Default)]
pub struct Node {
    pub name: String,
    /// What it is, when the file says more than its name does: a layer, a class.
    pub kind: Option<String>,
    pub parent: Option<usize>,
    /// Kept from one version of the file to the next, when the format has such a thing.
    pub id: Option<String>,
}

/// Faces of one node, in metres, Z up.
#[derive(Clone, Debug, Default)]
pub struct Faces {
    pub solid: Mesh,
    pub glass: Mesh,
}

#[derive(Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
    /// By node; under `None`, those in no group.
    pub faces: HashMap<Option<usize>, Faces>,
    triangles: usize,
}

struct Part {
    id: String,
    name: String,
    category: Category,
    faces: Faces,
}

/// A polygon with holes, cut into triangles wound like its outline. It may be a little warped: it is
/// flattened along its mean normal to be cut only.
pub fn triangles(outline: &[Point3], holes: &[Vec<Point3>]) -> Vec<[Point3; 3]> {
    if let ([a, b, c], []) = (outline, holes) {
        return vec![[*a, *b, *c]];
    }
    // Newell's normal: twice the area of the outline seen along each axis.
    let next = outline.iter().skip(1).chain(outline.first());
    let sum: Vector3 = outline.iter().zip(next).map(|(a, b)| a.cross(*b)).sum();
    let Some(n) = sum.try_normalize() else {
        return Vec::new();
    };
    let u = n.any_orthonormal_vector();
    let v = n.cross(u);
    let mut points: Vec<Point3> = outline.to_vec();
    let mut starts = Vec::new();
    for h in holes.iter().filter(|h| h.len() > 2) {
        starts.push(points.len());
        points.extend(h);
    }
    let origin = outline.first().copied().unwrap_or_default();
    let flat: Vec<f64> = points
        .iter()
        .flat_map(|p| [u.dot(*p - origin), v.dot(*p - origin)])
        .collect();
    let cut = earcutr::earcut(&flat, &starts, 2).unwrap_or_default();
    let corners = cut.as_chunks::<3>().0.iter();
    corners
        .filter_map(|t| {
            let [a, b, c] = [points.get(t[0])?, points.get(t[1])?, points.get(t[2])?];
            let turned = (b - a).cross(c - a).dot(n) < 0.0;
            Some(if turned { [*a, *c, *b] } else { [*a, *b, *c] })
        })
        .collect()
}

fn add(mesh: &mut Mesh, triangle: [Point3; 3]) {
    let i = mesh.positions.len() as u32;
    mesh.positions.extend(triangle);
    mesh.triangles.push([i, i + 1, i + 2]);
}

/// The bodies of a mesh that touch nowhere.
fn apart(mesh: &Mesh) -> Vec<Mesh> {
    let mut root: Vec<u32> = (0..mesh.positions.len() as u32).collect();
    fn top(root: &mut [u32], mut i: u32) -> u32 {
        while root[i as usize] != i {
            root[i as usize] = root[root[i as usize] as usize];
            i = root[i as usize];
        }
        i
    }
    for t in &mesh.triangles {
        for j in [t[1], t[2]] {
            let (a, b) = (top(&mut root, t[0]), top(&mut root, j));
            root[a.max(b) as usize] = a.min(b);
        }
    }
    let mut places: HashMap<u32, usize> = HashMap::new();
    let mut out: Vec<Mesh> = Vec::new();
    for t in &mesh.triangles {
        let at = *places.entry(top(&mut root, t[0])).or_insert_with(|| {
            out.push(Mesh::default());
            out.len() - 1
        });
        if let (Some(m), Some(c)) = (out.get_mut(at), mesh.corners(*t)) {
            add(m, c);
        }
    }
    out
}

impl Tree {
    pub fn face(
        &mut self,
        node: Option<usize>,
        glass: bool,
        outline: &[Point3],
        holes: &[Vec<Point3>],
    ) -> Result<(), ImportError> {
        if !outline
            .iter()
            .chain(holes.iter().flatten())
            .all(|p| p.is_finite())
        {
            return Err(ImportError::Damaged("a point is nowhere"));
        }
        let cut = triangles(outline, holes);
        self.triangles += cut.len();
        if self.triangles > MAX_TRIANGLES {
            return Err(ImportError::TooLarge);
        }
        let faces = self.faces.entry(node).or_default();
        let mesh = if glass { &mut faces.glass } else { &mut faces.solid };
        cut.into_iter().for_each(|t| add(mesh, t));
        Ok(())
    }

    /// The category of a node: its own, or that of the group it is in.
    fn category(&self, node: Option<usize>) -> Category {
        let mut at = node;
        // A damaged file may put a group in itself.
        for _ in 0..64 {
            let Some(n) = at.and_then(|i| self.nodes.get(i)) else {
                break;
            };
            let said = [n.kind.as_deref(), Some(n.name.as_str())];
            let known = said.into_iter().flatten().map(category_of);
            if let Some(c) = known.into_iter().find(|c| *c != Category::Unclassified) {
                return c;
            }
            at = n.parent;
        }
        Category::Unclassified
    }

    fn parts(mut self) -> Vec<Part> {
        /// More bodies than this out of any group are not separate things but a soup of faces.
        const MOST_LOOSE: usize = 400;
        let mut names: HashSet<String> = HashSet::new();
        let mut unique = |wanted: String| {
            let mut id = wanted.clone();
            let mut n = 1;
            while !names.insert(id.clone()) {
                n += 1;
                id = format!("{wanted}-{n}");
            }
            id
        };
        let mut out = Vec::new();
        for i in 0..self.nodes.len() {
            let Some(faces) = self.faces.remove(&Some(i)) else {
                continue;
            };
            let category = self.category(Some(i));
            // Without a name, that of the nearest group with one.
            let mut named = Some(i);
            for _ in 0..64 {
                let n = named.and_then(|i| self.nodes.get(i));
                match n {
                    Some(n) if n.name.trim().is_empty() => named = n.parent,
                    _ => break,
                }
            }
            let name = named
                .and_then(|i| self.nodes.get(i))
                .map(|n| n.name.trim().to_owned());
            let name = name.unwrap_or_else(|| "Objet".into());
            let id = self.nodes.get(i).and_then(|n| n.id.clone());
            out.push(Part {
                id: unique(id.unwrap_or_else(|| name.clone())),
                name,
                category,
                faces,
            });
        }
        if let Some(faces) = self.faces.remove(&None) {
            let whole = faces.solid.welded(LENGTH_TOLERANCE * 10.0);
            let mut bodies = apart(&whole);
            if bodies.len() > MOST_LOOSE {
                bodies = vec![whole];
            }
            let mut glass = Some(faces.glass);
            if bodies.is_empty() {
                bodies.push(Mesh::default());
            }
            for solid in bodies {
                out.push(Part {
                    id: unique("Volume".into()),
                    name: "Volume".into(),
                    category: Category::Unclassified,
                    faces: Faces {
                        solid,
                        glass: glass.take().unwrap_or_default(),
                    },
                });
            }
        }
        out
    }

    /// The bytes of a GLB file holding everything.
    pub fn into_glb(self) -> Result<Vec<u8>, ImportError> {
        let parts = self.parts();
        let mut file = Writer::default();
        for p in parts {
            file.part(p);
        }
        file.finish()
    }
}

#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    meshes: Vec<Value>,
    nodes: Vec<Value>,
}

impl Writer {
    /// Adds an array to the binary part and tells its accessor.
    fn array(&mut self, words: impl Iterator<Item = [u8; 4]>, target: u32, mut accessor: Value) -> usize {
        let from = self.bytes.len();
        words.for_each(|w| self.bytes.extend(w));
        self.views.push(json!({
            "buffer": 0, "byteOffset": from, "byteLength": self.bytes.len() - from, "target": target,
        }));
        accessor["bufferView"] = json!(self.views.len() - 1);
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    /// One mesh of the part, counted from `origin`; nothing when it has no face.
    fn primitive(&mut self, mesh: &Mesh, origin: Point3, material: usize) -> Option<Value> {
        let mut mesh = mesh.welded(LENGTH_TOLERANCE * 10.0);
        mesh.outward();
        if mesh.triangles.is_empty() {
            return None;
        }
        // Z up becomes Y up.
        let points: Vec<[f32; 3]> = mesh
            .positions
            .iter()
            .map(|p| *p - origin)
            .map(|p| [p.x as f32, p.z as f32, -p.y as f32])
            .collect();
        let (mut low, mut high) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for p in &points {
            for i in 0..3 {
                (low[i], high[i]) = (low[i].min(p[i]), high[i].max(p[i]));
            }
        }
        let positions = self.array(
            points.iter().flatten().map(|v| v.to_le_bytes()),
            34962,
            json!({"componentType": 5126, "count": points.len(), "type": "VEC3", "min": low, "max": high}),
        );
        let corners = mesh.triangles.iter().flatten();
        let indices = self.array(
            corners.map(|v| v.to_le_bytes()),
            34963,
            json!({"componentType": 5125, "count": mesh.triangles.len() * 3, "type": "SCALAR"}),
        );
        Some(json!({"attributes": {"POSITION": positions}, "indices": indices, "material": material}))
    }

    fn part(&mut self, p: Part) {
        let solid = p.faces.solid.bounds();
        let [lo, hi] = if p.faces.solid.positions.is_empty() {
            p.faces.glass.bounds()
        } else {
            solid
        };
        // Whole metres are exact in the short numbers of the format, and what is counted from them
        // stays precise far from the origin.
        let origin = ((lo + hi) / 2.0).round();
        let primitives: Vec<Value> = [(&p.faces.solid, 0), (&p.faces.glass, 1)]
            .into_iter()
            .filter_map(|(m, material)| self.primitive(m, origin, material))
            .collect();
        if primitives.is_empty() {
            return;
        }
        self.meshes.push(json!({"primitives": primitives}));
        let mut extras = json!({"guid": p.id});
        if let Some(w) = word_for(p.category) {
            extras["category"] = json!(w);
        }
        self.nodes.push(json!({
            "name": p.name,
            "mesh": self.meshes.len() - 1,
            "translation": [origin.x, origin.z, -origin.y],
            "extras": extras,
        }));
    }

    fn finish(mut self) -> Result<Vec<u8>, ImportError> {
        if self.nodes.is_empty() {
            return Err(ImportError::Empty);
        }
        let text = json!({
            "asset": {"version": "2.0", "generator": "PERSPECTIVA"},
            "scene": 0,
            "scenes": [{"nodes": (0..self.nodes.len()).collect::<Vec<_>>()}],
            "nodes": self.nodes,
            "meshes": self.meshes,
            "materials": [
                {"name": "opaque", "doubleSided": true},
                {"name": "glass", "doubleSided": true, "alphaMode": "BLEND",
                 "pbrMetallicRoughness": {"baseColorFactor": [0.8, 0.9, 1.0, 0.3]}},
            ],
            "accessors": self.accessors,
            "bufferViews": self.views,
            "buffers": [{"byteLength": self.bytes.len()}],
        });
        let mut text = text.to_string().into_bytes();
        text.resize(text.len().next_multiple_of(4), b' ');
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        let whole = 12 + 8 + text.len() + 8 + self.bytes.len();
        let whole = u32::try_from(whole).map_err(|_| ImportError::TooLarge)?;
        let mut out = Vec::with_capacity(whole as usize);
        out.extend(b"glTF");
        for (kind, part) in [(b"JSON", text), (b"BIN\0", self.bytes)] {
            if out.len() == 4 {
                out.extend(2u32.to_le_bytes());
                out.extend(whole.to_le_bytes());
            }
            out.extend((part.len() as u32).to_le_bytes());
            out.extend(kind);
            out.extend(part);
        }
        Ok(out)
    }
}

/// Which way is up and in which unit, for a format that says neither. A model stands on the ground:
/// its lowest point is at zero along the upright axis. When both could be, a building is less high
/// than wide; and most programs write such files with Y up.
pub fn guess(low: Point3, high: Point3) -> (UpAxis, LengthUnit) {
    let size = high - low;
    let longest = size.max_element();
    let stands = |v: f64| v.abs() < 0.04 * longest;
    let up = match (stands(low.y), stands(low.z)) {
        (true, false) => UpAxis::Y,
        (false, true) => UpAxis::Z,
        _ if size.z * 1.6 < size.x.min(size.y) => UpAxis::Z,
        _ => UpAxis::Y,
    };
    let unit = if longest < 150.0 {
        LengthUnit::Metre
    } else if longest < 3000.0 {
        LengthUnit::Centimetre
    } else {
        LengthUnit::Millimetre
    };
    (up, unit)
}

impl Tree {
    /// Moves everything from the axes and unit of a file to metres, Z up.
    pub fn settle(&mut self, up: UpAxis, unit: LengthUnit) {
        let m = source_to_world(up, unit);
        for f in self.faces.values_mut() {
            for p in f.solid.positions.iter_mut().chain(&mut f.glass.positions) {
                *p = m.transform_point3(*p);
            }
        }
    }

    pub fn bounds(&self) -> Option<[Point3; 2]> {
        let meshes = self.faces.values().flat_map(|f| [&f.solid, &f.glass]);
        meshes
            .filter(|m| !m.positions.is_empty())
            .map(Mesh::bounds)
            .reduce(|[a, b], [c, d]| [a.min(c), b.max(d)])
    }
}
