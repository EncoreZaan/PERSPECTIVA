//! A web worker: it is sent the bytes of a BIMCraft project, of an IFC or of a Revit file and answers with those of a GLB file, or
//! with what went wrong as text. On a computer the same is done by the BIMCraft installed there; this
//! program then converts one file to another, to compare the two.

use perspectiva_bimc::convert;

#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use web_sys::{DedicatedWorkerGlobalScope, MessageEvent};

    let Ok(scope) = js_sys::global().dyn_into::<DedicatedWorkerGlobalScope>() else {
        return;
    };
    // A panic ends this worker without a word: say first what happened, and where in the engine.
    let port = scope.clone();
    std::panic::set_hook(Box::new(move |why| {
        let _ = port.post_message(&JsValue::from_str(&why.to_string()));
    }));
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
