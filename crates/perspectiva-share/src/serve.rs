//! What is answered to a tablet.

use axum::Router;
use axum::body::Bytes;
use axum::extract::{ConnectInfo, Path, RawQuery, State};
use axum::http::{HeaderName, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use perspectiva_project::{SharedSession, Told, lock};
use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Files of the page by their name.
pub type Page = BTreeMap<String, Vec<u8>>;

/// How long a tablet waits for news before asking again: less than networks cut silent links after.
const WAIT: Duration = Duration::from_secs(20);
const LOOK: Duration = Duration::from_millis(100);
/// Where the page is told that a computer gave it.
const ROOT: &str = "<html ";
const MARK: &str = "<html data-live ";

/// Who asked, and when for the last time.
#[derive(Clone, Default)]
pub struct Visits(Arc<Mutex<BTreeMap<IpAddr, Instant>>>);

impl Visits {
    fn note(&self, who: IpAddr) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.insert(who, Instant::now());
    }

    pub fn now(&self) -> usize {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let late = WAIT + Duration::from_secs(5);
        all.values().filter(|t| t.elapsed() < late).count()
    }
}

struct Shown {
    session: SharedSession,
    code: String,
    page: BTreeMap<String, Bytes>,
    visits: Visits,
}

pub fn router(session: SharedSession, code: String, page: Page, visits: Visits) -> Router {
    let marked = |(name, bytes): (String, Vec<u8>)| {
        let bytes = match String::from_utf8(bytes) {
            Ok(text) if name == "index.html" => text.replacen(ROOT, MARK, 1).into_bytes(),
            Ok(text) => text.into_bytes(),
            Err(e) => e.into_bytes(),
        };
        (name, Bytes::from(bytes))
    };
    let shown = Shown {
        session,
        code,
        page: page.into_iter().map(marked).collect(),
        visits,
    };
    Router::new()
        .route("/{code}/", get(index))
        .route("/{code}/state", get(state))
        .route("/{code}/model/{name}", get(model))
        .route("/{code}/{file}", get(file))
        .with_state(Arc::new(shown))
}

/// The same whether the code is wrong or the file is not there.
fn nothing() -> Response {
    StatusCode::NOT_FOUND.into_response()
}

fn give(kind: &'static str, bytes: Bytes) -> Response {
    const SNIFF: HeaderName = HeaderName::from_static("x-content-type-options");
    const REFERRER: HeaderName = HeaderName::from_static("referrer-policy");
    let head = [
        (header::CONTENT_TYPE, kind),
        // Nothing of the project stays on the tablet when the page is closed.
        (header::CACHE_CONTROL, "no-store"),
        (SNIFF, "nosniff"),
        // The code is in the address.
        (REFERRER, "no-referrer"),
    ];
    (head, bytes).into_response()
}

fn part(shown: &Shown, code: &str, name: &str) -> Response {
    let Some(bytes) = shown.page.get(name).filter(|_| code == shown.code) else {
        return nothing();
    };
    let kind = match name.rsplit_once('.').map(|n| n.1) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("png") => "image/png",
        Some("webmanifest") => "application/manifest+json",
        _ => "application/octet-stream",
    };
    give(kind, bytes.clone())
}

async fn index(State(shown): State<Arc<Shown>>, Path(code): Path<String>) -> Response {
    part(&shown, &code, "index.html")
}

async fn file(State(shown): State<Arc<Shown>>, Path((code, name)): Path<(String, String)>) -> Response {
    part(&shown, &code, &name)
}

/// The project once it is no longer in the state the tablet has.
async fn state(
    State(shown): State<Arc<Shown>>,
    Path(code): Path<String>,
    RawQuery(query): RawQuery,
    ConnectInfo(who): ConnectInfo<SocketAddr>,
) -> Response {
    if code != shown.code {
        return nothing();
    }
    let have = query
        .as_deref()
        .and_then(|q| q.strip_prefix("have=")?.parse().ok());
    let start = Instant::now();
    loop {
        shown.visits.note(who.ip());
        let told = {
            let session = lock(&shown.session);
            (have != Some(session.revision())).then(|| Told::of(&session))
        };
        match told {
            Some(told) => {
                let text = told.map_err(|e| e.to_string());
                let text = text.and_then(|t| serde_json::to_vec(&t).map_err(|e| e.to_string()));
                return match text {
                    Ok(t) => give("application/json", t.into()),
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
                };
            }
            None if start.elapsed() > WAIT => return StatusCode::NO_CONTENT.into_response(),
            None => tokio::time::sleep(LOOK).await,
        }
    }
}

async fn model(State(shown): State<Arc<Shown>>, Path((code, name)): Path<(String, String)>) -> Response {
    if code != shown.code {
        return nothing();
    }
    let document = lock(&shown.session).document().clone();
    match Told::model(&document, &name) {
        Some(bytes) => give("application/zip", bytes.into()),
        None => nothing(),
    }
}
