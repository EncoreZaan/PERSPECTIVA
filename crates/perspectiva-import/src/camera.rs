//! Cameras placed in the programs models are made with: the 3D views of BIMCraft seen through a
//! camera, and the scenes of SketchCraft.

use crate::Adjustment;
use perspectiva_geometry::Point3;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::io::{BufReader, Cursor, Read};

/// The programs PERSPECTIVA works alongside.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Program {
    Bimcraft,
    Sketchcraft,
}

impl Program {
    pub const ALL: [Self; 2] = [Self::Bimcraft, Self::Sketchcraft];

    pub fn name(self) -> &'static str {
        match self {
            Self::Bimcraft => "BIMCraft",
            Self::Sketchcraft => "SketchCraft",
        }
    }
}

/// How wide a camera sees, as its program says it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Sight {
    /// Focal length, millimetres, for a picture 36 mm wide.
    Focal(f64),
    /// Angle from the bottom to the top of the picture, degrees.
    Upright(f64),
}

/// A camera, in metres, Z up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Camera {
    pub program: Program,
    /// What the program knows it by: an identifier that never changes in BIMCraft, a name in
    /// SketchCraft.
    pub id: String,
    pub name: String,
    pub eye: [f64; 3],
    pub target: [f64; 3],
    pub sight: Sight,
}

impl Camera {
    /// The same camera in a model whose unit or upright axis was put right.
    pub fn adjusted(self, adjustment: Adjustment) -> Self {
        let place = |p: [f64; 3]| {
            adjustment
                .matrix()
                .transform_point3(Point3::from_array(p))
                .to_array()
        };
        Self {
            eye: place(self.eye),
            target: place(self.target),
            ..self
        }
    }
}

#[derive(Deserialize)]
struct Listed {
    elements: Vec<View3d>,
}

#[derive(Deserialize)]
struct View3d {
    guid: String,
    name: String,
    camera: Option<Placed>,
    perspective: Option<Perspective>,
}

#[derive(Deserialize)]
struct Placed {
    eye: [f64; 3],
    target: [f64; 3],
}

#[derive(Deserialize)]
struct Perspective {
    lens: f64,
    on: bool,
}

impl View3d {
    /// Its camera, when it has one and is seen through it.
    fn camera(self) -> Option<Camera> {
        let metres = |p: [f64; 3]| p.map(|v| v / 1000.0);
        let (place, lens) = (self.camera?, self.perspective.filter(|p| p.on)?.lens);
        Some(Camera {
            program: Program::Bimcraft,
            id: self.guid,
            name: self.name,
            eye: metres(place.eye),
            target: metres(place.target),
            sight: Sight::Focal(lens),
        })
    }
}

/// The cameras in what BIMCraft answers to `elements` for its 3D views, whose lengths are
/// millimetres. Views without a camera, or seen without perspective, are not some.
pub fn bimcraft_cameras(answer: serde_json::Value) -> Result<Vec<Camera>, serde_json::Error> {
    let all = serde_json::from_value::<Listed>(answer)?.elements;
    Ok(all.into_iter().filter_map(View3d::camera).collect())
}

/// The cameras of a `.bimc` file, read in the file itself: for a browser, where no BIMCraft can be
/// asked. The file is BIMCraft's own affair: one written in another way has no camera here, and is
/// read all the same.
pub fn project_cameras(project: &[u8]) -> Vec<Camera> {
    /// Most a project may inflate to, bytes.
    const MOST: u64 = 1 << 30;
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Element {
        View(View3d),
        Other(serde::de::IgnoredAny),
    }
    #[derive(Deserialize)]
    struct Project {
        elements: std::collections::BTreeMap<u64, Element>,
    }
    let read = || -> Option<Project> {
        if !project.starts_with(b"PK") {
            return serde_json::from_slice(project).ok();
        }
        let mut archive = zip::ZipArchive::new(Cursor::new(project)).ok()?;
        let entry = archive.by_name("project.json").ok()?;
        serde_json::from_reader(BufReader::new(entry.take(MOST))).ok()
    };
    let all = read().map_or_else(Default::default, |p| p.elements);
    let one = |e| match e {
        Element::View(v) => v.camera(),
        Element::Other(_) => None,
    };
    all.into_values().filter_map(one).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    #[test]
    fn a_project_file_says_the_same_as_bimcraft() {
        let views = [
            json!({ "guid": "a", "category": "view3d", "name": "{3D}", "azimuth": -45.0 }),
            json!({ "guid": "b", "category": "view3d", "name": "Salon", "perspective": { "lens": 28.0, "on": true },
                    "camera": { "eye": [1000.0, 2000.0, 1600.0], "target": [5000.0, 3000.0, 950.0] } }),
            json!({ "guid": "c", "category": "view3d", "name": "À plat", "perspective": { "lens": 28.0, "on": false },
                    "camera": { "eye": [0.0, 0.0, 1600.0], "target": [5000.0, 3000.0, 950.0] } }),
        ];
        let told = bimcraft_cameras(json!({ "count": 3, "elements": views })).unwrap();
        assert_eq!(told.len(), 1);
        assert_eq!(
            (told[0].name.as_str(), told[0].eye, told[0].target),
            ("Salon", [1.0, 2.0, 1.6], [5.0, 3.0, 0.95])
        );
        let [a, b, c] = views;
        let wall = json!({ "guid": "w", "category": "wall", "points": [[0.0, 0.0], [1.0, 0.0]] });
        let file = json!({ "format": 20, "elements": { "7": a, "10": b, "12": c, "100": wall } }).to_string();
        assert_eq!(project_cameras(file.as_bytes()), told);
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("project.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(file.as_bytes()).unwrap();
        assert_eq!(project_cameras(&zip.finish().unwrap().into_inner()), told);
        assert!(project_cameras(b"PK broken").is_empty() && project_cameras(b"[]").is_empty());
    }
}
