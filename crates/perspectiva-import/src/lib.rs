//! Reads 3D models made elsewhere into objects in world coordinates (metres, Z up). Adapters know
//! a file format and nothing of perspective. See `docs/IMPORT_PIPELINE.md`.

#[cfg(not(target_arch = "wasm32"))]
mod bimcraft;
mod camera;
mod category;
mod glb;
mod obj;
mod parts;
mod sketchcraft;
mod skp;

#[cfg(not(target_arch = "wasm32"))]
pub use bimcraft::{Converted, convert};
pub use camera::{Camera, Program, Sight, bimcraft_cameras, project_cameras};
pub use category::category_of;
pub use sketchcraft::cameras as sketchcraft_cameras;

use perspectiva_geometry::{DAffine3, DMat3};
use perspectiva_scene::{Object, Survey};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("this GLB file cannot be read: {0}")]
    Gltf(#[from] gltf::Error),
    #[error("the model asks for files beside it; export it as a single .glb file")]
    External,
    #[error("the model uses the glTF extension {0}, which is not read; export it without compression")]
    Extension(String),
    #[error("the model holds no surface")]
    Empty,
    #[error("the model holds more than {MAX_TRIANGLES} triangles; export only the part to draw")]
    TooLarge,
    #[error("the model is damaged: {0}")]
    Damaged(&'static str),
    #[error("this SketchUp file cannot be read: {0}")]
    Sketchup(String),
    #[error("this SketchCraft file cannot be read: {0}")]
    Sketchcraft(#[from] serde_json::Error),
    #[error("files of the kind `.{0}` are not read")]
    Unknown(String),
    #[error(
        "BIMCraft is not installed on this computer, and only it can read its projects; export a .glb from it instead"
    )]
    NoBimcraft,
    #[error("BIMCraft could not open it: {0}")]
    Bimcraft(String),
    #[error("a temporary file could not be used: {0}")]
    File(#[from] std::io::Error),
}

/// More than this would not fit in the memory of a tablet.
pub const MAX_TRIANGLES: usize = 3_000_000;

/// Extensions of the files BIMCraft turns into a GLB, where it is installed.
pub const BIMCRAFT_EXTENSIONS: [&str; 4] = ["bimc", "bimcraft", "ifc", "rvt"];

/// Extensions of the files read here, on any device.
pub const READ_EXTENSIONS: [&str; 4] = ["glb", "skp", "obj", "sketchcraft"];

/// The GLB of a model file of any kind read here. `beside` gives a file next to it, by its name:
/// the materials of an `.obj` are in one.
pub fn to_glb(
    bytes: &[u8],
    extension: &str,
    beside: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<u8>, ImportError> {
    match extension.to_lowercase().as_str() {
        "glb" => Ok(bytes.to_vec()),
        "skp" => skp::read(bytes)?.into_glb(),
        "obj" => obj::read(&String::from_utf8_lossy(bytes), beside)?.into_glb(),
        "sketchcraft" => sketchcraft::read(bytes)?.into_glb(),
        other => Err(ImportError::Unknown(other.into())),
    }
}

/// What to do to a model whose file had the wrong unit or lay on its side.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Adjustment {
    /// Metres for one unit of the file: 0.001 when millimetres were taken for metres.
    pub scale: f64,
    /// Quarter turns about the x axis: 1 stands up what lies on its back.
    pub quarters: u8,
}

impl Default for Adjustment {
    fn default() -> Self {
        Self {
            scale: 1.0,
            quarters: 0,
        }
    }
}

impl Adjustment {
    fn matrix(self) -> DAffine3 {
        // Exact, where a rotation by an angle would leave dust.
        let (s, c) = [(0.0, 1.0), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)][usize::from(self.quarters % 4)];
        let turn = DMat3::from_cols_array(&[1.0, 0.0, 0.0, 0.0, c, s, 0.0, -s, c]);
        DAffine3::from_mat3(turn * self.scale)
    }
}

/// A model read from a file, and what was found out about it.
#[derive(Clone, Debug)]
pub struct Imported {
    pub objects: Vec<Object>,
    pub survey: Survey,
    pub triangles: usize,
}

/// Reads a binary glTF file.
pub fn read_glb(bytes: &[u8], adjustment: Adjustment) -> Result<Imported, ImportError> {
    let objects = glb::read(bytes, adjustment.matrix())?;
    let triangles = objects.iter().map(|o| o.mesh.triangles.len()).sum();
    if triangles == 0 {
        return Err(ImportError::Empty);
    }
    Ok(Imported {
        survey: Survey::of(&objects),
        triangles,
        objects,
    })
}
