//! A web worker: it is sent the bytes of a BIMCraft project, of an IFC or of a Revit file and answers with those of a GLB file, or
//! with what went wrong as text. On a computer the same is done by the BIMCraft installed there; this
//! program then converts one file to another, to compare the two.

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

fn convert(file: Vec<u8>) -> Result<Vec<u8>, String> {
    let model = read(file)?;
    Ok(bimcraft_core::gltf::export(&model)?.bytes)
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use web_sys::{DedicatedWorkerGlobalScope, MessageEvent};

    let Ok(scope) = js_sys::global().dyn_into::<DedicatedWorkerGlobalScope>() else {
        return;
    };
    let port = scope.clone();
    let receive = Closure::<dyn Fn(MessageEvent)>::new(move |e: MessageEvent| {
        let answer = match convert(js_sys::Uint8Array::new(&e.data()).to_vec()) {
            Ok(glb) => js_sys::Uint8Array::from(glb.as_slice()).into(),
            Err(reason) => JsValue::from_str(&reason),
        };
        let _ = port.post_message(&answer);
    });
    scope.set_onmessage(Some(receive.as_ref().unchecked_ref()));
    // The worker listens as long as it lives.
    receive.forget();
    // Messages sent before this are lost: the page waits for this one.
    let _ = scope.post_message(&JsValue::NULL);
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let (Some(from), Some(to)) = (args.next(), args.next()) else {
        return Err("usage: perspectiva-bimc <project.bimc, .ifc or .rvt> <model.glb>".into());
    };
    std::fs::write(to, convert(std::fs::read(from)?)?)?;
    Ok(())
}
