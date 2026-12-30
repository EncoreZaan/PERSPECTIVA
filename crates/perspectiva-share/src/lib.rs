//! Shows the project of this computer on a tablet of the same network. This computer gives both the
//! page and the project: a page of the web is not allowed to speak to a computer nearby.
//!
//! Nothing is ever taken from the tablet, and nothing is given without the code in the address, drawn
//! at random each time. See `docs/IPAD.md`.

mod serve;

use perspectiva_project::SharedSession;
use qrcodegen::{QrCode, QrCodeEcc};
use serve::{Page, Visits};
use std::io::{Cursor, Read};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use tokio::sync::oneshot;

/// Taken when it is free.
const PORT: u16 = 7980;
/// The page, beside the program. Another place can be given to try one just built.
const PAGE: &str = "ipad.zip";
const PLACE: &str = "PERSPECTIVA_IPAD";
/// Most a file of the page may inflate to, bytes.
const MOST: u64 = 128 << 20;
/// Thirty-two signs, without those taken for one another.
const SIGNS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
const LENGTH: usize = 10;

#[derive(Debug, thiserror::Error)]
pub enum ShareError {
    #[error("the page for tablets is not beside the program: `{0}`")]
    NoPage(PathBuf),
    #[error("the page for tablets cannot be read: {0}")]
    Damaged(#[from] zip::result::ZipError),
    #[error("this computer is on no network a tablet could be on")]
    NoNetwork,
    #[error("no code could be drawn: {0}")]
    NoCode(#[from] getrandom::Error),
    #[error("the network refused: {0}")]
    Refused(#[from] std::io::Error),
    #[error("it stopped before it had begun")]
    Stopped,
}

/// How a tablet joins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invitation {
    pub url: String,
    /// The same by the other networks of this computer.
    pub others: Vec<String>,
}

impl Invitation {
    /// The address for a camera to read: rows of dark and light squares, none if it is too long.
    pub fn squares(&self) -> Vec<Vec<bool>> {
        let Ok(code) = QrCode::encode_text(&self.url, QrCodeEcc::Medium) else {
            return Vec::new();
        };
        let all = 0..code.size();
        all.clone()
            .map(|y| all.clone().map(|x| code.get_module(x, y)).collect())
            .collect()
    }
}

struct Running {
    invitation: Invitation,
    visits: Visits,
    /// Dropped, it ends the server.
    _stop: oneshot::Sender<()>,
}

/// Whether the project is shown, and to whom. Copies speak of the same thing.
#[derive(Clone, Default)]
pub struct Share(Arc<Mutex<Option<Running>>>);

impl Share {
    fn running(&self) -> MutexGuard<'_, Option<Running>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The invitation, while the project is shown.
    pub fn invitation(&self) -> Option<Invitation> {
        self.running().as_ref().map(|r| r.invitation.clone())
    }

    /// Devices showing it now.
    pub fn watching(&self) -> usize {
        self.running().as_ref().map_or(0, |r| r.visits.now())
    }

    pub fn stop(&self) {
        self.running().take();
    }

    /// Shows the project to those who have the invitation. The same one is given back when it is
    /// shown already.
    pub fn start(&self, session: &SharedSession) -> Result<Invitation, ShareError> {
        self.start_from(session, &place()?)
    }

    /// The same with the page of another archive.
    pub fn start_from(&self, session: &SharedSession, page: &Path) -> Result<Invitation, ShareError> {
        self.start_with(session, read_page(page)?, &addresses())
    }

    fn start_with(
        &self,
        session: &SharedSession,
        page: Page,
        addresses: &[Ipv4Addr],
    ) -> Result<Invitation, ShareError> {
        let mut running = self.running();
        if let Some(r) = &*running {
            return Ok(r.invitation.clone());
        }
        if addresses.is_empty() {
            return Err(ShareError::NoNetwork);
        }
        let code = draw_code()?;
        let visits = Visits::default();
        let (stop, stopped) = oneshot::channel();
        let router = serve::router(session.clone(), code.clone(), page, visits.clone());
        let port = listen(router, stopped)?;
        let url = |a: &Ipv4Addr| format!("http://{a}:{port}/{code}/");
        let mut urls = addresses.iter().map(url);
        let invitation = Invitation {
            url: urls.next().unwrap_or_default(),
            others: urls.collect(),
        };
        *running = Some(Running {
            invitation: invitation.clone(),
            visits,
            _stop: stop,
        });
        Ok(invitation)
    }
}

/// Serves on a thread of its own until `stopped`; tells the port.
fn listen(router: axum::Router, stopped: oneshot::Receiver<()>) -> Result<u16, ShareError> {
    let (sender, receiver) = mpsc::channel::<Result<u16, std::io::Error>>();
    std::thread::spawn(move || {
        let told = sender.clone();
        let run = async move {
            let any = Ipv4Addr::UNSPECIFIED;
            let listener = match tokio::net::TcpListener::bind((any, PORT)).await {
                Ok(l) => l,
                Err(_) => tokio::net::TcpListener::bind((any, 0)).await?,
            };
            let _ = told.send(Ok(listener.local_addr()?.port()));
            let service = router.into_make_service_with_connect_info::<SocketAddr>();
            tokio::select! {
                served = axum::serve(listener, service) => served,
                // Those who wait for news are cut off with the runtime.
                _ = stopped => Ok(()),
            }
        };
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
        if let Err(e) = runtime.and_then(|r| r.block_on(run)) {
            tracing::error!("the project is no longer shown to tablets: {e}");
            let _ = sender.send(Err(e));
        }
    });
    Ok(receiver.recv().map_err(|_| ShareError::Stopped)??)
}

fn draw_code() -> Result<String, ShareError> {
    let mut drawn = [0u8; LENGTH];
    getrandom::fill(&mut drawn)?;
    let signs = drawn.iter().filter_map(|b| SIGNS.get(usize::from(b % 32)));
    Ok(signs.map(|s| char::from(*s)).collect())
}

fn place() -> Result<PathBuf, ShareError> {
    match std::env::var_os(PLACE) {
        Some(p) => Ok(p.into()),
        None => {
            let program = std::env::current_exe()?;
            // An application of a Mac keeps what is not a program in a folder of its own.
            let apart = program.with_file_name(format!("../Resources/{PAGE}"));
            let bundled = cfg!(target_os = "macos") && apart.is_file();
            Ok(if bundled {
                apart
            } else {
                program.with_file_name(PAGE)
            })
        }
    }
}

/// Whether this program came with the page for tablets.
pub fn has_page() -> bool {
    place().is_ok_and(|p| p.is_file())
}

fn read_page(path: &Path) -> Result<Page, ShareError> {
    let bytes = std::fs::read(path).map_err(|_| ShareError::NoPage(path.into()))?;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut page = Page::new();
    for i in 0..archive.len() {
        let mut bytes = Vec::new();
        let file = archive.by_index(i)?;
        let name = file.name()?.trim_start_matches("./").to_owned();
        file.take(MOST).read_to_end(&mut bytes)?;
        page.insert(name, bytes);
    }
    Ok(page)
}

/// Where others can reach this computer, the network it reaches the world by first.
fn addresses() -> Vec<Ipv4Addr> {
    let mut all = Vec::new();
    // Nothing is sent: the system only says which way it would go.
    let way = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|s| {
        s.connect((Ipv4Addr::new(192, 0, 2, 1), 9))?;
        s.local_addr()
    });
    all.extend(way.map(|a| a.ip()));
    let name = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME"));
    let named = name.ok().and_then(|n| (n, 0).to_socket_addrs().ok());
    all.extend(named.into_iter().flatten().map(|a| a.ip()));
    let mut kept = Vec::new();
    for a in all {
        if let IpAddr::V4(a) = a
            && !(a.is_loopback() || a.is_link_local() || a.is_unspecified() || kept.contains(&a))
        {
            kept.push(a);
        }
    }
    kept
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use perspectiva_project::{Document, Maquette, Template, Told, lock, share};
    use std::io::Write;
    use std::net::TcpStream;
    use std::time::{Duration, Instant};

    const HOUSE: &[u8] = include_bytes!("../../../fixtures/bimcraft/maison.glb");

    /// Asks as a browser does, without any of the code tried here: status, head and body.
    fn ask(port: u16, path: &str) -> (u16, String, Vec<u8>) {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut all = Vec::new();
        stream.read_to_end(&mut all).unwrap();
        let end = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8(all[..end].to_vec()).unwrap();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, head, all[end + 4..].to_vec())
    }

    #[test]
    fn a_tablet_with_the_code_gets_the_page_the_project_and_its_changes() {
        let maquette = Maquette::from_glb(HOUSE).unwrap();
        let session = share(Document::from_maquette("Maison", maquette));
        let page = Page::from([
            ("index.html".to_owned(), b"<html lang=\"fr\"><p>page".to_vec()),
            ("a_bg.wasm".to_owned(), b"\0asm".to_vec()),
        ]);
        let shown = Share::default();
        let invitation = shown
            .start_with(
                &session,
                page.clone(),
                &[Ipv4Addr::LOCALHOST, Ipv4Addr::new(10, 0, 0, 7)],
            )
            .unwrap();
        assert_eq!(invitation.others.len(), 1);
        let again = shown.start_with(&session, page, &[Ipv4Addr::LOCALHOST]).unwrap();
        assert_eq!(again, invitation);
        let rest = invitation.url.strip_prefix("http://127.0.0.1:").unwrap();
        let (port, path) = rest.split_once('/').unwrap();
        let (port, code) = (port.parse().unwrap(), path.trim_end_matches('/'));
        assert_eq!(code.len(), LENGTH);

        // Nothing without the code, not even that there is something.
        for path in ["/", "/state", "/index.html", "/aaaaaaaaaa/", "/aaaaaaaaaa/state"] {
            assert_eq!(ask(port, path).0, 404, "{path}");
        }
        assert_eq!(shown.watching(), 0);

        let (status, head, body) = ask(port, &format!("/{code}/"));
        assert_eq!((status, head.contains("text/html")), (200, true));
        assert!(String::from_utf8(body).unwrap().contains("data-live"));
        let (status, head, _) = ask(port, &format!("/{code}/a_bg.wasm"));
        assert_eq!((status, head.contains("application/wasm")), (200, true));
        assert_eq!(ask(port, &format!("/{code}/bimc.js")).0, 404);

        let read = |have: &str| {
            let (status, _, body) = ask(port, &format!("/{code}/state?have={have}"));
            assert_eq!(status, 200);
            serde_json::from_slice::<Told>(&body).unwrap()
        };
        let told = read("");
        assert_eq!(shown.watching(), 1);
        let (status, _, bytes) = ask(port, &format!("/{code}/model/{}", told.model.clone().unwrap()));
        assert_eq!(status, 200);
        let model = told.read_model(&bytes).unwrap();
        assert_eq!(told.document(Some(model)).unwrap(), *lock(&session).document());
        assert_eq!(ask(port, &format!("/{code}/model/0")).0, 404);

        // News is told as it comes to one that waits for it.
        let start = Instant::now();
        let (from, have) = (session.clone(), told.revision.to_string());
        let person = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            lock(&from)
                .edit(|d| {
                    d.name = "Autre".into();
                    Ok(())
                })
                .unwrap();
        });
        let next = read(&have);
        person.join().unwrap();
        let took = start.elapsed();
        assert!(next.revision > told.revision);
        assert!(
            took > Duration::from_millis(350) && took < Duration::from_secs(5),
            "{took:?}"
        );

        shown.stop();
        assert!(shown.invitation().is_none());
        let gone = (0..50).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err()
        });
        assert!(gone);
        let session = share(Document::new(Template::Cube));
        let nowhere = shown.start_with(&session, Page::new(), &[]);
        assert!(matches!(nowhere, Err(ShareError::NoNetwork)));
    }

    #[test]
    fn codes_are_drawn_anew_and_a_camera_can_read_the_address() {
        let codes: std::collections::BTreeSet<_> = (0..200).map(|_| draw_code().unwrap()).collect();
        assert_eq!(codes.len(), 200);
        let squares = Invitation {
            url: "http://192.168.1.20:7980/abcdefghij/".into(),
            others: Vec::new(),
        }
        .squares();
        // The three corners by which a camera finds it.
        let n = squares.len();
        assert!(n >= 21 && squares.iter().all(|r| r.len() == n));
        for (x, y) in [(0, 0), (n - 7, 0), (0, n - 7)] {
            let ring = (0..7).all(|i| squares[y][x + i] && squares[y + 6][x + i] && squares[y + i][x]);
            assert!(ring && !squares[y + 1][x + 1] && squares[y + 3][x + 3]);
        }
    }
}
