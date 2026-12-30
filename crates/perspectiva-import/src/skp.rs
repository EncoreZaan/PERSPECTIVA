//! SketchUp files, of all versions the reader of SketCraft knows. Everything is in metres, Z up.

use crate::category::{CLEAR, is_glass};
use crate::parts::{Node, Tree};
use crate::{ImportError, category_of};
use perspectiva_geometry::Point3;
use perspectiva_scene::Category;
use sketcraft_skp::{Model, import_skp};
use std::collections::HashMap;

/// The group the reader puts everything in.
const ROOT: &str = "\u{1}";

pub fn read(bytes: &[u8]) -> Result<Tree, ImportError> {
    let model = import_skp(bytes, ROOT).map_err(ImportError::Sketchup)?;
    let mut parent: HashMap<u64, u64> = HashMap::new();
    for o in model.objects.values() {
        parent.extend(o.entities.iter().map(|e| (*e, o.id)));
    }
    let mut hidden: HashMap<u64, bool> = HashMap::new();
    let mut tree = Tree::default();
    let mut places: HashMap<u64, Option<usize>> = HashMap::new();
    let mut layers: HashMap<u64, usize> = HashMap::new();
    let tag = |id: u64| model.entity_tags.get(&id).and_then(|t| model.tags.get(t));
    for f in model.faces.values() {
        if unseen(f.id, &model, &parent, &mut hidden, 0) {
            continue;
        }
        let ring = |ids: &[u64]| -> Option<Vec<Point3>> {
            ids.iter()
                .map(|i| Some(model.vertices.get(i)?.position))
                .collect()
        };
        let (Some(outline), Some(holes)) = (
            ring(&f.vertices),
            f.holes.iter().map(|h| ring(h)).collect::<Option<Vec<_>>>(),
        ) else {
            return Err(ImportError::Damaged("a face has no such corner"));
        };
        let node = parent
            .get(&f.id)
            .and_then(|o| place(*o, &model, &parent, &mut tree, &mut places, 0));
        // The layer of a loose face says what it is.
        let node = node.or_else(|| {
            let t = tag(f.id).filter(|t| category_of(&t.name) != Category::Unclassified)?;
            Some(*layers.entry(t.id).or_insert_with(|| {
                tree.nodes.push(Node {
                    name: t.name.clone(),
                    ..Node::default()
                });
                tree.nodes.len() - 1
            }))
        });
        let paint = model.face_materials.get(&f.id);
        let glass = match paint.and_then(|m| model.materials.get(*m)) {
            Some(m) => m.opacity < CLEAR || is_glass(&m.name),
            None => false,
        } || node
            .and_then(|n| tree.nodes.get(n))
            .is_some_and(|n| is_glass(&n.name));
        tree.face(node, glass, &outline, &holes)?;
    }
    Ok(tree)
}

/// Whether something, or a group it is in, is hidden or on a layer that is.
fn unseen(
    id: u64,
    model: &Model,
    parent: &HashMap<u64, u64>,
    known: &mut HashMap<u64, bool>,
    depth: usize,
) -> bool {
    if let Some(h) = known.get(&id) {
        return *h;
    }
    let tag = model.entity_tags.get(&id).and_then(|t| model.tags.get(t));
    let above = parent.get(&id).filter(|_| depth < 256);
    let hidden = model.hidden.contains(&id)
        || tag.is_some_and(|t| !t.visible)
        || above.is_some_and(|p| unseen(*p, model, parent, known, depth + 1));
    known.insert(id, hidden);
    hidden
}

/// The node of a group, with those it is in; none for the one that holds everything.
fn place(
    id: u64,
    model: &Model,
    parent: &HashMap<u64, u64>,
    tree: &mut Tree,
    places: &mut HashMap<u64, Option<usize>>,
    depth: usize,
) -> Option<usize> {
    if let Some(p) = places.get(&id) {
        return *p;
    }
    let object = model.objects.get(&id)?;
    if object.name == ROOT || depth > 256 {
        places.insert(id, None);
        return None;
    }
    let above = parent
        .get(&id)
        .and_then(|p| place(*p, model, parent, tree, places, depth + 1));
    let tag = model.entity_tags.get(&id).and_then(|t| model.tags.get(t));
    tree.nodes.push(Node {
        name: object.name.clone(),
        kind: tag.map(|t| t.name.clone()),
        parent: above,
        id: None,
    });
    let at = Some(tree.nodes.len() - 1);
    places.insert(id, at);
    at
}
