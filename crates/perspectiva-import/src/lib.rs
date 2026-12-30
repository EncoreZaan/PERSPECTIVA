//! Reads 3D models made elsewhere into objects in world coordinates (metres, Z up). Adapters know
//! a file format and nothing of perspective. See `docs/IMPORT_PIPELINE.md`.

#[cfg(not(target_arch = "wasm32"))]
mod bimcraft;
mod category;
mod glb;

#[cfg(not(target_arch = "wasm32"))]
pub use bimcraft::convert;
pub use category::category_of;

use perspectiva_scene::{Object, Survey};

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

/// Extensions of the files that BIMCraft turns into a GLB.
pub const BIMCRAFT_EXTENSIONS: [&str; 2] = ["bimc", "bimcraft"];

/// A model read from a file, and what was found out about it.
#[derive(Clone, Debug)]
pub struct Imported {
    pub objects: Vec<Object>,
    pub survey: Survey,
    pub triangles: usize,
}

/// Reads a binary glTF file.
pub fn read_glb(bytes: &[u8]) -> Result<Imported, ImportError> {
    let objects = glb::read(bytes)?;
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
