use crate::{ImportError, MAX_TRIANGLES, category_of};
use gltf::material::AlphaMode;
use gltf::mesh::Mode;
use perspectiva_geometry::{
    DAffine3, DMat4, LENGTH_TOLERANCE, LengthUnit, Point3, UpAxis, source_to_world, spread,
};
use perspectiva_scene::{Category, Mesh, Object};
use std::collections::HashSet;

/// Nodes deeper than this in the file's tree are not read: only a damaged file has them.
const DEEPEST: usize = 64;

/// Triangles read before they are made into objects: a whole model of loose corners would weigh much
/// more than its objects.
const TOGETHER: usize = 200_000;

/// An object as the file has it.
struct Raw {
    guid: Option<String>,
    kind: Option<String>,
    label: String,
    category: Category,
    mesh: Mesh,
    /// The same without its glass, when it has some.
    opaque: Option<Mesh>,
}

struct Reader<'a> {
    blob: &'a [u8],
    raw: Vec<Raw>,
    /// Triangles in `raw`.
    waiting: usize,
    objects: Vec<Object>,
    names: HashSet<String>,
    triangles: usize,
}

pub fn read(bytes: &[u8], adjustment: DAffine3) -> Result<Vec<Object>, ImportError> {
    let file = gltf::Gltf::from_slice(bytes)?;
    let compressed = [
        "KHR_draco_mesh_compression",
        "EXT_meshopt_compression",
        "KHR_mesh_quantization",
    ];
    if let Some(e) = file.extensions_required().find(|e| compressed.contains(e)) {
        return Err(ImportError::Extension(e.into()));
    }
    if file
        .buffers()
        .any(|b| !matches!(b.source(), gltf::buffer::Source::Bin))
    {
        return Err(ImportError::External);
    }
    let blob = file.blob.as_deref().ok_or(ImportError::Empty)?;
    let mut reader = Reader {
        blob,
        raw: Vec::new(),
        waiting: 0,
        objects: Vec::new(),
        names: HashSet::new(),
        triangles: 0,
    };
    let scene = file
        .default_scene()
        .or_else(|| file.scenes().next())
        .ok_or(ImportError::Empty)?;
    // glTF is always in metres, Y up; what was put right by hand comes after.
    let world = adjustment * source_to_world(UpAxis::Y, LengthUnit::Metre);
    for node in scene.nodes() {
        reader.node(&node, world, None, 0)?;
    }
    reader.make();
    Ok(reader.objects)
}

fn matrix(node: &gltf::Node) -> DAffine3 {
    let columns = node.transform().matrix().map(|c| c.map(f64::from));
    DAffine3::from_mat4(DMat4::from_cols_array_2d(&columns))
}

impl Reader<'_> {
    /// `parent` is the category given to a group, which its parts share.
    fn node(
        &mut self,
        node: &gltf::Node,
        above: DAffine3,
        parent: Option<Category>,
        depth: usize,
    ) -> Result<(), ImportError> {
        if depth > DEEPEST {
            return Err(ImportError::Damaged("its objects are nested without end"));
        }
        let place = above * matrix(node);
        let extras: Option<serde_json::Value> = node
            .extras()
            .as_ref()
            .and_then(|e| serde_json::from_str(e.get()).ok());
        let said = |key: &str| extras.as_ref()?.get(key)?.as_str().map(String::from);
        let known = |c: Category| Some(c).filter(|c| *c != Category::Unclassified);
        let kind = said("category").or_else(|| said("Category"));
        let label = node
            .name()
            .or_else(|| node.mesh().and_then(|m| m.name()))
            .unwrap_or_default();
        let category = kind.as_deref().map(category_of).and_then(known);
        let category = category.or_else(|| known(category_of(label))).or(parent);

        if let Some(mesh) = node.mesh() {
            let (mesh, opaque) = self.mesh(&mesh, place)?;
            self.waiting += mesh.triangles.len();
            self.raw.push(Raw {
                guid: said("guid"),
                kind,
                label: label.to_owned(),
                category: category.unwrap_or_default(),
                mesh,
                opaque,
            });
            if self.waiting > TOGETHER {
                self.make();
            }
        }
        for child in node.children() {
            self.node(&child, place, category, depth + 1)?;
        }
        Ok(())
    }

    /// Makes the objects read so far, in their order.
    fn make(&mut self) {
        // glTF repeats a vertex for every face it belongs to; edges need them to be one.
        let weld = |m: &Mesh| m.welded(LENGTH_TOLERANCE * 10.0);
        let raw = std::mem::take(&mut self.raw);
        self.waiting = 0;
        let made = spread(&raw, |r| {
            let mesh = weld(&r.mesh);
            // Named below, one after the other.
            (!mesh.triangles.is_empty()).then(|| Object {
                opaque: r.opaque.as_ref().map(|m| weld(m).into()),
                ..Object::new("", "", r.category, mesh)
            })
        });
        for (r, object) in raw.into_iter().zip(made) {
            let Some(object) = object else { continue };
            // BIMCraft names nodes by number: its category says more.
            let numbered = r.label.chars().all(|c| c.is_ascii_digit());
            let name = match (&r.kind, numbered) {
                (Some(k), true) => format!("{k} {}", r.label),
                _ if r.label.is_empty() => format!("Objet {}", self.objects.len() + 1),
                _ => r.label,
            };
            let mut id = r.guid.unwrap_or_else(|| name.clone());
            while !self.names.insert(id.clone()) {
                id = format!("{id}-{}", self.objects.len());
            }
            self.objects.push(Object { id, name, ..object });
        }
    }

    /// The mesh and, when some of it is glass, the rest of it, with their corners as the file has them.
    fn mesh(&mut self, mesh: &gltf::Mesh, place: DAffine3) -> Result<(Mesh, Option<Mesh>), ImportError> {
        let mut out = Mesh::default();
        let mut opaque = Vec::new();
        let mut glass = false;
        // A mirrored object is seen from its front all the same.
        let mirrored = place.matrix3.determinant() < 0.0;
        for p in mesh.primitives() {
            if !matches!(
                p.mode(),
                Mode::Triangles | Mode::TriangleStrip | Mode::TriangleFan
            ) {
                continue;
            }
            let reader = p.reader(|b| (b.index() == 0).then_some(self.blob));
            let Some(positions) = reader.read_positions() else {
                continue;
            };
            let first = out.positions.len() as u32;
            out.positions
                .extend(positions.map(|p| place.transform_point3(Point3::from_array(p.map(f64::from)))));
            let count = out.positions.len() as u32 - first;
            let indices: Vec<u32> = match reader.read_indices() {
                Some(i) => i.into_u32().collect(),
                None => (0..count).collect(),
            };
            if indices.iter().any(|i| *i >= count) {
                return Err(ImportError::Damaged("a triangle has no such corner"));
            }
            let from = out.triangles.len();
            let mut add = |[a, b, c]: [u32; 3]| {
                let t = if mirrored { [a, c, b] } else { [a, b, c] };
                out.triangles.push(t.map(|i| i + first));
            };
            match p.mode() {
                Mode::Triangles => indices.as_chunks::<3>().0.iter().for_each(|t| add(*t)),
                Mode::TriangleFan => indices
                    .windows(2)
                    .skip(1)
                    .for_each(|w| add([indices[0], w[0], w[1]])),
                _ => indices.windows(3).enumerate().for_each(|(i, w)| {
                    add(if i % 2 == 0 {
                        [w[0], w[1], w[2]]
                    } else {
                        [w[1], w[0], w[2]]
                    });
                }),
            }
            let m = p.material();
            if m.alpha_mode() == AlphaMode::Blend && m.pbr_metallic_roughness().base_color_factor()[3] < 0.75
            {
                glass = true;
            } else {
                opaque.extend(out.triangles.iter().skip(from));
            }
        }
        self.triangles += out.triangles.len();
        if self.triangles > MAX_TRIANGLES {
            return Err(ImportError::TooLarge);
        }
        if !out.positions.iter().all(|p| p.is_finite()) {
            return Err(ImportError::Damaged("a point is nowhere"));
        }
        let opaque = glass.then(|| Mesh {
            positions: out.positions.clone(),
            triangles: opaque,
        });
        Ok((out, opaque))
    }
}
