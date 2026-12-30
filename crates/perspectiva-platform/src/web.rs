use crate::{Computer, Event, File};
use js_sys::{Array, Promise, Uint8Array};
use perspectiva_import::ImportError;
use perspectiva_project::{
    Adjustment, BIMCRAFT_EXTENSIONS, Maquette, Program, ProjectError, Reading, Told, project_cameras,
    sketchcraft_cameras, to_glb,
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

/// Largest Revit file tried here, millions of bytes. Safari was seen to close the page, and all it had
/// not kept, on files of 144 and 183.
const HEAVIEST_REVIT: usize = 100;

pub async fn read_model(file: File, adjustment: Adjustment) -> Result<Reading, ProjectError> {
    let extension = file.extension();
    let mut cameras = None;
    let glb = if BIMCRAFT_EXTENSIONS.contains(&extension.as_str()) {
        if given_by_computer() {
            let why = "ouvrez ce projet sur l'ordinateur : il se verra ici";
            return Err(ImportError::Bimcraft(why.into()).into());
        }
        let millions = file.bytes.len() / 1_000_000;
        if extension == "rvt" && millions > HEAVIEST_REVIT {
            let why = format!(
                "ce fichier Revit de {millions} Mo demande plus de mémoire qu'un navigateur n'en donne ; ouvrez-le dans l'application PERSPECTIVA, ou exportez-le de Revit en IFC"
            );
            return Err(ImportError::Bimcraft(why).into());
        }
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
    let window = web_sys::window().ok_or("there is no page")?;
    if !window.is_secure_context() {
        // Browsers keep nothing for a page a computer nearby gave.
        return Err("this page is not allowed to keep anything".into());
    }
    let caches = window.caches()?;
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

/// Whether a computer nearby gave this page, to show what it does. See `perspectiva-share`.
pub fn given_by_computer() -> bool {
    let page = web_sys::window().and_then(|w| w.document());
    page.and_then(|p| p.document_element())
        .is_some_and(|e| e.has_attribute("data-live"))
}

/// Whether what points here is a finger rather than a mouse.
pub fn is_touched() -> bool {
    let coarse = web_sys::window().and_then(|w| w.match_media("(pointer: coarse)").ok()?);
    coarse.is_some_and(|m| m.matches())
}

pub fn pens_press() -> bool {
    thread_local! {
        static APPLE: bool = web_sys::window()
            .and_then(|w| js_sys::Reflect::get(&w.navigator(), &"vendor".into()).ok()?.as_string())
            .is_some_and(|v| v.contains("Apple"));
    }
    APPLE.with(|a| *a)
}

/// What is at an address beside the page: its status and content.
async fn ask(address: &str) -> Result<(u16, Vec<u8>), JsValue> {
    let window = web_sys::window().ok_or("there is no page")?;
    let response: Response = JsFuture::from(window.fetch_with_str(address)).await?.dyn_into()?;
    let bytes = JsFuture::from(response.array_buffer()?).await?;
    Ok((response.status(), Uint8Array::new(&bytes).to_vec()))
}

async fn wait(milliseconds: i32) {
    let timer = Promise::new(&mut |done, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&done, milliseconds);
        }
    });
    let _ = JsFuture::from(timer).await;
}

/// Tells each new state of the project of the computer, for as long as it answers with this code.
pub async fn follow_computer(tell: impl Fn(Computer)) {
    const AGAIN: i32 = 2000;
    let mut have = String::new();
    let mut known: Option<(String, Maquette)> = None;
    let mut silent = false;
    loop {
        let read = ask(&format!("state?have={have}")).await;
        let told = match read {
            Ok((200, bytes)) => serde_json::from_slice::<Told>(&bytes).map_err(ProjectError::from),
            Ok((204, _)) => continue,
            Ok((404, _)) => return tell(Computer::Gone),
            _ => {
                if !std::mem::replace(&mut silent, true) {
                    tell(Computer::Silent);
                }
                // The computer may have been put to sleep: its state then is told whole.
                have.clear();
                wait(AGAIN).await;
                continue;
            }
        };
        silent = false;
        let document = match told {
            Ok(told) => {
                have = told.revision.to_string();
                if let Some(wanted) = &told.model
                    && known.as_ref().is_none_or(|k| k.0 != *wanted)
                {
                    match ask(&format!("model/{wanted}")).await {
                        Ok((200, bytes)) => match told.read_model(&bytes) {
                            Ok(m) => known = Some((wanted.clone(), m)),
                            Err(e) => {
                                tell(Computer::Unreadable(e));
                                continue;
                            }
                        },
                        // Another one took its place meanwhile, or the link was lost.
                        _ => {
                            have.clear();
                            wait(AGAIN / 4).await;
                            continue;
                        }
                    }
                }
                let model = told.model.as_ref().and(known.as_ref()).map(|k| k.1.clone());
                told.document(model)
            }
            Err(e) => Err(e),
        };
        match document {
            Ok(d) => tell(Computer::Shows(Box::new(d))),
            Err(e) => {
                tell(Computer::Unreadable(e));
                wait(AGAIN).await;
            }
        }
    }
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
