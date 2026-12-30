//! PERSPECTIVA in a browser, iPad included: the same interface and engine, compiled to WebAssembly.

#[cfg(target_arch = "wasm32")]
fn main() {
    use perspectiva_project::{Document, Template, share};
    use wasm_bindgen::JsCast;

    // Kept for offline use; without it (a private tab, say) the app works all the same.
    // A browser keeps nothing for a page that a computer nearby gave, and has not even the means to ask.
    if let Some(w) = web_sys::window().filter(|w| w.is_secure_context()) {
        let _ = w.navigator().service_worker().register("sw.js");
    }
    let page = web_sys::window().and_then(|w| w.document());
    let canvas = page.as_ref().and_then(|p| p.get_element_by_id("perspectiva"));
    let Some(canvas) = canvas.and_then(|c| c.dyn_into::<web_sys::HtmlCanvasElement>().ok()) else {
        return;
    };
    wasm_bindgen_futures::spawn_local(async move {
        let session = share(Document::new(Template::FurnishedRoom));
        let started = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(perspectiva_ui::App::new(cc, session)))),
            )
            .await;
        if let Some(note) = page.and_then(|p| p.get_element_by_id("loading")) {
            match started {
                Ok(()) => note.remove(),
                Err(_) => note.set_text_content(Some(
                    "PERSPECTIVA ne peut pas démarrer : ce navigateur n'offre ni WebGPU ni WebGL 2.",
                )),
            }
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("this program runs in a browser: build it with `trunk build` in apps/perspectiva-web");
}
