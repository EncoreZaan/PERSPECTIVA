//! Wavefront `.obj` files. They hold faces with names, and say neither their unit nor which way is up:
//! both are guessed, and can be put right in the project.

use crate::ImportError;
use crate::category::is_glass;
use crate::parts::{Node, Tree, guess};
use perspectiva_geometry::{LengthUnit, Point3, UpAxis};
use std::collections::HashMap;

/// A material less opaque than this lets light through.
const CLEAR: f64 = 0.75;

struct Face<'a> {
    /// The names given by `o` and by `g` before it.
    names: [&'a str; 2],
    material: &'a str,
    corners: Vec<usize>,
}

/// The unit an exporter wrote in a comment: `# File units = inches`, `# unités : mètres`.
fn unit_said(comment: &str) -> Option<LengthUnit> {
    let c = comment.to_lowercase();
    if !c.contains("unit") {
        return None;
    }
    // "millimeters" holds "meters".
    [
        (&["milli", "(mm)", "= mm", ": mm"][..], LengthUnit::Millimetre),
        (&["centi", "(cm)", "= cm", ": cm"], LengthUnit::Centimetre),
        (&["inch", "pouce"], LengthUnit::Inch),
        (&["feet", "foot", "pied"], LengthUnit::Foot),
        (&["meter", "metre", "mètre"], LengthUnit::Metre),
    ]
    .into_iter()
    .find(|(words, _)| words.iter().any(|w| c.contains(w)))
    .map(|(_, u)| u)
}

/// Which way is up, when a comment says so.
fn up_said(comment: &str) -> Option<UpAxis> {
    let c = comment.to_lowercase();
    let says = |axis: &str| {
        [" up", "-up", "_up", " vers le haut", " is up"]
            .iter()
            .any(|w| c.contains(&format!("{axis}{w}")))
    };
    match (says("y"), says("z")) {
        (true, false) => Some(UpAxis::Y),
        (false, true) => Some(UpAxis::Z),
        _ => None,
    }
}

/// The materials of an `.mtl` file that are seen through.
fn clear_materials(text: &str) -> Vec<String> {
    let mut name = "";
    let mut out = Vec::new();
    for line in text.lines() {
        let (word, rest) = line.trim().split_once(char::is_whitespace).unwrap_or_default();
        let value = || rest.split_whitespace().last().and_then(|v| v.parse::<f64>().ok());
        let clear = match word {
            "newmtl" => {
                name = rest.trim();
                false
            }
            "d" => value().is_some_and(|d| d < CLEAR),
            "Tr" => value().is_some_and(|t| 1.0 - t < CLEAR),
            _ => false,
        };
        if clear {
            out.push(name.to_owned());
        }
    }
    out
}

pub fn read(text: &str, beside: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Tree, ImportError> {
    let mut points: Vec<Point3> = Vec::new();
    let mut faces: Vec<Face> = Vec::new();
    let mut names = ["", ""];
    let mut material = "";
    let (mut unit, mut up) = (None, None);
    let mut clear = Vec::new();
    // A backslash carries a line on to the next.
    let joined;
    let text = if text.contains("\\\n") || text.contains("\\\r\n") {
        joined = text.replace("\\\r\n", " ").replace("\\\n", " ");
        &joined
    } else {
        text
    };
    for line in text.lines() {
        let line = line.trim();
        if let Some(comment) = line.strip_prefix('#') {
            unit = unit.or_else(|| unit_said(comment));
            up = up.or_else(|| up_said(comment));
            continue;
        }
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match word {
            "v" => {
                let mut v = rest.split_whitespace().map(str::parse::<f64>);
                let mut next = || v.next().and_then(Result::ok);
                let (Some(x), Some(y), Some(z)) = (next(), next(), next()) else {
                    return Err(ImportError::Damaged("a point is not three numbers"));
                };
                points.push(Point3::new(x, y, z));
            }
            "f" => {
                let mut corners = Vec::new();
                for c in rest.split_whitespace() {
                    let index = c.split('/').next().and_then(|i| i.parse::<i64>().ok());
                    // Counted from one, or back from the last point given.
                    let at = match index {
                        Some(i) if i > 0 => Some(i - 1),
                        Some(i) if i < 0 => Some(points.len() as i64 + i),
                        _ => None,
                    };
                    let at = at
                        .and_then(|i| usize::try_from(i).ok())
                        .filter(|i| *i < points.len());
                    corners.push(at.ok_or(ImportError::Damaged("a face has no such corner"))?);
                }
                if corners.len() > 2 {
                    faces.push(Face {
                        names,
                        material,
                        corners,
                    });
                }
            }
            "o" => names = [rest.trim(), ""],
            "g" => names[1] = rest.trim(),
            "usemtl" => material = rest.trim(),
            "mtllib" => {
                if let Some(bytes) = beside(rest.trim()) {
                    clear.extend(clear_materials(&String::from_utf8_lossy(&bytes)));
                }
            }
            _ => {}
        }
    }

    // Objects when the file has several, else groups.
    let several = |k: usize| faces.iter().any(|f| f.names[k] != faces[0].names[k]);
    let by = if several(0) || !several(1) { 0 } else { 1 };
    let mut tree = Tree::default();
    let mut places: HashMap<&str, usize> = HashMap::new();
    for f in &faces {
        let name = f.names[by];
        let node = (!name.is_empty() && (several(0) || several(1))).then(|| {
            *places.entry(name).or_insert_with(|| {
                tree.nodes.push(Node {
                    name: name.replace('_', " "),
                    ..Node::default()
                });
                tree.nodes.len() - 1
            })
        });
        let glass = is_glass(f.material) || clear.iter().any(|c| c == f.material);
        let outline: Vec<Point3> = f.corners.iter().filter_map(|i| points.get(*i).copied()).collect();
        tree.face(node, glass, &outline, &[])?;
    }
    let [low, high] = tree.bounds().ok_or(ImportError::Empty)?;
    let (axis, size) = guess(low, high);
    tree.settle(up.unwrap_or(axis), unit.unwrap_or(size));
    Ok(tree)
}
