//! A web worker: it is sent the bytes of a BIMCraft project and answers with those of a GLB file, or
//! with what went wrong as text. On a computer the same is done by the BIMCraft installed there; this
//! program then converts one file to another, to compare the two.

/// Most a project may inflate to, bytes: the memory of a tablet.
const MOST: u64 = 1 << 30;

fn convert(project: Vec<u8>) -> Result<Vec<u8>, String> {
    let text = bimcraft_core::bimc::unpack(project, MOST)?;
    let (model, _) = bimcraft_core::model::Model::read(&text)?;
    drop(text);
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
        return Err("usage: perspectiva-bimc <project.bimc> <model.glb>".into());
    };
    std::fs::write(to, convert(std::fs::read(from)?)?)?;
    Ok(())
}
