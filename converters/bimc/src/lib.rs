//! Reads BIMCraft projects, IFC and Revit files with BIMCraft's engine, and gives the GLB that
//! PERSPECTIVA draws: in the web worker beside this file, and in the application for iPad.

/// Most a project may inflate to, bytes: the memory of a tablet.
const MOST: u64 = 1 << 30;

/// What Revit files and others of their time start with.
const COMPOUND: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
/// What IFC files start with, after spaces or a byte order mark.
const STEP: &[u8] = b"ISO-10303-21";
/// How far to look for it.
const HEAD: usize = 64;

fn read(file: Vec<u8>) -> Result<bimcraft_core::model::Model, String> {
    let head = file.get(..HEAD).unwrap_or(&file);
    if head.starts_with(&COMPOUND) {
        return bimcraft_rvt::import(&file, "Revit").map(|i| i.model);
    }
    if head.windows(STEP.len()).any(|w| w == STEP) {
        return bimcraft_core::import::ifc(&file, "IFC").map(|i| i.model);
    }
    let text = bimcraft_core::bimc::unpack(file, MOST)?;
    bimcraft_core::model::Model::read(&text).map(|(model, _)| model)
}

/// The GLB that shows a file of any of these kinds. It recurses deeply: give it plenty of stack.
pub fn convert(file: Vec<u8>) -> Result<Vec<u8>, String> {
    let model = read(file)?;
    Ok(bimcraft_core::gltf::export(&model)?.bytes)
}
