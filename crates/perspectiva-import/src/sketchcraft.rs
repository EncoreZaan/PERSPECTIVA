//! SketchCraft models: JSON, in metres, Z up, whatever unit the program shows.

use crate::category::is_glass;
use crate::parts::{Node, Tree};
use crate::{Camera, ImportError, Program, Sight};
use perspectiva_geometry::{DAffine3, DMat4, Point3};
use serde::Deserialize;
use std::collections::BTreeMap;

/// Components within components deeper than this are not read: only a damaged file has them.
const DEEPEST: usize = 32;
const CLEAR: f32 = 0.75;

/// The parts of the file that make its shape; what else it holds is not looked at.
#[derive(Deserialize)]
struct Model {
    #[serde(default)]
    vertices: BTreeMap<u64, Vertex>,
    #[serde(default)]
    faces: BTreeMap<u64, Face>,
    #[serde(default)]
    groups: BTreeMap<u64, Group>,
    #[serde(default)]
    materials: BTreeMap<String, Material>,
    #[serde(default)]
    tags: BTreeMap<String, bool>,
    #[serde(default)]
    definitions: BTreeMap<u64, Definition>,
    #[serde(default)]
    instances: BTreeMap<u64, Instance>,
    #[serde(default)]
    classes: BTreeMap<u64, String>,
}

#[derive(Deserialize)]
struct Vertex {
    p: [f64; 3],
}

#[derive(Deserialize)]
struct Face {
    outer: Vec<u64>,
    #[serde(default)]
    holes: Vec<Vec<u64>>,
    #[serde(default)]
    material: Option<String>,
    #[serde(default)]
    group: Option<u64>,
    #[serde(default)]
    hidden: bool,
}

#[derive(Deserialize)]
struct Group {
    #[serde(default)]
    name: String,
    #[serde(default)]
    tag: Option<String>,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    parent: Option<u64>,
    /// Shows what was cut out: nothing solid.
    #[serde(default)]
    hole: bool,
}

#[derive(Deserialize)]
struct Material {
    #[serde(default)]
    opacity: Option<f32>,
    #[serde(default)]
    glass: Option<bool>,
}

#[derive(Deserialize)]
struct Definition {
    model: Model,
}

#[derive(Deserialize)]
struct Instance {
    def: u64,
    #[serde(default)]
    name: String,
    transform: [f64; 16],
    #[serde(default)]
    tag: Option<String>,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    parent: Option<u64>,
}

/// The scenes of a model that are cameras: photographs matched to it are left out, as their picture
/// is not one that can be drawn over.
pub fn cameras(bytes: &[u8]) -> Result<Vec<Camera>, ImportError> {
    #[derive(Deserialize)]
    struct Scenes {
        #[serde(default)]
        views: Vec<Scene>,
    }
    #[derive(Deserialize)]
    struct Scene {
        name: String,
        eye: [f64; 3],
        target: [f64; 3],
        fov: f64,
        #[serde(default)]
        photo: Option<serde::de::IgnoredAny>,
    }
    let scenes = serde_json::from_slice::<Scenes>(bytes)?.views;
    let one = |s: Scene| Camera {
        program: Program::Sketchcraft,
        id: s.name.clone(),
        name: s.name,
        eye: s.eye,
        target: s.target,
        sight: Sight::Upright(s.fov),
    };
    Ok(scenes
        .into_iter()
        .filter(|s| s.photo.is_none())
        .map(one)
        .collect())
}

pub fn read(bytes: &[u8]) -> Result<Tree, ImportError> {
    let model: Model = serde_json::from_slice(bytes)?;
    let mut reader = Reader {
        whole: &model,
        tree: Tree::default(),
    };
    reader.model(&model, DAffine3::IDENTITY, None, "", 0)?;
    Ok(reader.tree)
}

struct Reader<'a> {
    /// Layers and materials of components are those of the file.
    whole: &'a Model,
    tree: Tree,
}

impl Reader<'_> {
    fn off(&self, tag: Option<&String>) -> bool {
        tag.is_some_and(|t| self.whole.tags.get(t) == Some(&false))
    }

    fn model(
        &mut self,
        m: &Model,
        place: DAffine3,
        above: Option<usize>,
        path: &str,
        depth: usize,
    ) -> Result<(), ImportError> {
        if depth > DEEPEST {
            return Err(ImportError::Damaged("its objects are nested without end"));
        }
        // Groups first, the outer ones before those they hold; hidden ones have no place.
        let mut nodes: BTreeMap<u64, Option<usize>> = BTreeMap::new();
        for id in m.groups.keys() {
            self.group(m, *id, above, path, &mut nodes, 0);
        }
        // What a hidden group holds is hidden too; what a file puts in no known group is not.
        let within = |group: Option<u64>| group.and_then(|g| *nodes.get(&g)?).or(above);
        let shown = |group: Option<u64>| group.is_none_or(|g| nodes.get(&g).is_none_or(Option::is_some));
        for f in m.faces.values().filter(|f| !f.hidden && shown(f.group)) {
            let ring = |ids: &[u64]| -> Option<Vec<Point3>> {
                ids.iter()
                    .map(|i| Some(place.transform_point3(Point3::from_array(m.vertices.get(i)?.p))))
                    .collect()
            };
            let holes: Option<Vec<_>> = f.holes.iter().map(|h| ring(h)).collect();
            let (Some(outline), Some(holes)) = (ring(&f.outer), holes) else {
                return Err(ImportError::Damaged("a face has no such corner"));
            };
            let glass = f.material.as_ref().is_some_and(|name| {
                let known = m.materials.get(name).or_else(|| self.whole.materials.get(name));
                let said = known.and_then(|k| k.glass);
                said.unwrap_or_else(|| is_glass(name))
                    || known.is_some_and(|k| k.opacity.is_some_and(|o| o < CLEAR))
            });
            self.tree.face(within(f.group), glass, &outline, &holes)?;
        }
        for (id, i) in m.instances.iter().filter(|(_, i)| !i.hidden && shown(i.parent)) {
            if self.off(i.tag.as_ref()) {
                continue;
            }
            // A component may be defined in the one it is in, or in the file.
            let known = m
                .definitions
                .get(&i.def)
                .or_else(|| self.whole.definitions.get(&i.def));
            let Some(d) = known else { continue };
            let path = format!("{path}i{id}/");
            self.tree.nodes.push(Node {
                name: i.name.clone(),
                kind: m.classes.get(id).cloned().map(class).or_else(|| i.tag.clone()),
                parent: within(i.parent),
                id: Some(path.clone()),
            });
            let node = self.tree.nodes.len() - 1;
            let own = DAffine3::from_mat4(DMat4::from_cols_array(&i.transform));
            self.model(&d.model, place * own, Some(node), &path, depth + 1)?;
        }
        Ok(())
    }

    /// The node of a group, made with those it is in; none when one of them is hidden.
    fn group(
        &mut self,
        m: &Model,
        id: u64,
        above: Option<usize>,
        path: &str,
        nodes: &mut BTreeMap<u64, Option<usize>>,
        depth: usize,
    ) -> Option<usize> {
        if let Some(n) = nodes.get(&id) {
            return *n;
        }
        let g = m.groups.get(&id)?;
        let parent = match g.parent.filter(|p| m.groups.contains_key(p) && depth < DEEPEST) {
            Some(p) => self.group(m, p, above, path, nodes, depth + 1).map(Some),
            None => Some(above),
        };
        let node = parent
            .filter(|_| !g.hidden && !g.hole && !self.off(g.tag.as_ref()))
            .map(|parent| {
                self.tree.nodes.push(Node {
                    name: g.name.clone(),
                    kind: m.classes.get(&id).cloned().map(class).or_else(|| g.tag.clone()),
                    parent,
                    id: Some(format!("{path}g{id}")),
                });
                self.tree.nodes.len() - 1
            });
        nodes.insert(id, node);
        node
    }
}

/// `IfcWallStandardCase` says "wall": the word the categories are told by.
fn class(ifc: String) -> String {
    let name = ifc.strip_prefix("Ifc").unwrap_or(&ifc);
    let mut out = String::new();
    for c in name.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push(' ');
        }
        out.push(c);
    }
    out
}
