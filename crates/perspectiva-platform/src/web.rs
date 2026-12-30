use crate::{Event, File};
use js_sys::{Array, Promise, Uint8Array};
use perspectiva_import::ImportError;
use perspectiva_project::{
    Adjustment, BIMCRAFT_EXTENSIONS, Program, ProjectError, Reading, project_cameras, sketchcraft_cameras,
    to_glb,
};
use std::path::PathBuf;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, BlobPropertyBag, Cache, MessageEvent, Response, Url, Worker};

/// BIMCraft's engine for browsers, made by `converters/bimc`. It is large: only a page that opens a
/// BIMCraft project loads it, and the browser keeps it for the next times.
const ENGINE: &str = "bimc";
const CACHE: &str = "perspectiva-last";
const ENTRY: &str = "last.perspectiva";

fn text(e: &JsValue) -> String {
    e.as_string()
        .or_else(|| Some(e.dyn_ref::<js_sys::Error>()?.message().into()))
        .unwrap_or_else(|| format!("{e:?}"))
}

/// Starts the engine away from the page, which stays usable meanwhile.
fn start() -> Result<Worker, JsValue> {
    let window = web_sys::window().ok_or("there is no page")?;
    let base = window
        .document()
        .and_then(|d| d.base_uri().ok()?)
        .unwrap_or_default();
    let script = Url::new_with_base(&format!("{ENGINE}.js"), &base)?.href();
    let binary = Url::new_with_base(&format!("{ENGINE}_bg.wasm"), &base)?.href();
    // A worker starts from a script: these two lines, written here so that no file is needed for them.
    let boot =
        format!("importScripts('{script}');wasm_bindgen('{binary}').catch(e=>postMessage(String(e)));");
    let options = BlobPropertyBag::new();
    options.set_type("text/javascript");
    let blob = Blob::new_with_str_sequence_and_options(&Array::of1(&boot.into()), &options)?;
    let url = Url::create_object_url_with_blob(&blob)?;
    Worker::new(&url)
}

/// The engine says it is ready with null, is sent the project, and answers with the model, or with
/// words when something went wrong.
async fn convert(project: Vec<u8>) -> Result<Vec<u8>, String> {
    let worker = start().map_err(|e| text(&e))?;
    let engine = worker.clone();
    let mut project = Some(project);
    let answer = Promise::new(&mut |done, failed| {
        let to = engine.clone();
        let mut project = project.take();
        let failure = failed.clone();
        let heard = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            let said = e.data();
            if said.is_null() {
                if let Some(p) = project.take() {
                    let _ = to.post_message(&Uint8Array::from(p.as_slice()));
                }
            } else if said.is_instance_of::<Uint8Array>() {
                let _ = done.call1(&JsValue::NULL, &said);
            } else {
                let _ = failure.call1(&JsValue::NULL, &said);
            }
        });
        engine.set_onmessage(Some(heard.as_ref().unchecked_ref()));
        // They live as long as the worker, which is ended below.
        heard.forget();
        let stopped = Closure::<dyn FnMut(JsValue)>::new(move |_: JsValue| {
            let why = "la conversion s'est arrêtée ; la maquette est peut-être trop lourde pour cet appareil";
            let _ = failed.call1(&JsValue::NULL, &why.into());
        });
        engine.set_onerror(Some(stopped.as_ref().unchecked_ref()));
        stopped.forget();
    });
    let answer = JsFuture::from(answer).await;
    worker.terminate();
    answer.map(|a| Uint8Array::new(&a).to_vec()).map_err(|e| text(&e))
}

pub async fn read_model(file: File, adjustment: Adjustment) -> Result<Reading, ProjectError> {
    let extension = file.extension();
    let mut cameras = None;
    let glb = if BIMCRAFT_EXTENSIONS.contains(&extension.as_str()) {
        cameras = Some((Program::Bimcraft, project_cameras(&file.bytes)));
        convert(file.bytes).await.map_err(ImportError::Bimcraft)?
    } else {
        if extension == "sketchcraft" {
            cameras = Some((Program::Sketchcraft, sketchcraft_cameras(&file.bytes)?));
        }
        // A page is given the file chosen and none of those beside it.
        to_glb(&file.bytes, &extension, &|_| None)?
    };
    Reading::adjusted(&glb, cameras, adjustment)
}

pub async fn chosen(file: rfd::FileHandle) -> Event {
    Event::Opened(File {
        name: file.file_name(),
        path: None,
        bytes: file.read().await,
    })
}

pub fn path_of(_: &rfd::FileHandle) -> Option<PathBuf> {
    None
}

async fn cache() -> Result<Cache, JsValue> {
    let caches = web_sys::window().ok_or("there is no page")?.caches()?;
    Ok(JsFuture::from(caches.open(CACHE)).await?.unchecked_into())
}

pub async fn recall() -> Option<Vec<u8>> {
    let found = JsFuture::from(cache().await.ok()?.match_with_str(ENTRY))
        .await
        .ok()?;
    let response: Response = found.dyn_into().ok()?;
    let bytes = JsFuture::from(response.array_buffer().ok()?).await.ok()?;
    Some(Uint8Array::new(&bytes).to_vec())
}

pub async fn keep(project: Vec<u8>) {
    let store = async || -> Result<(), JsValue> {
        let response = Response::new_with_opt_js_u8_array(Some(&Uint8Array::from(project.as_slice())))?;
        JsFuture::from(cache().await?.put_with_str(ENTRY, &response)).await?;
        Ok(())
    };
    if let Err(e) = store().await {
        tracing::error!("the project could not be kept for next time: {}", text(&e));
    }
}
