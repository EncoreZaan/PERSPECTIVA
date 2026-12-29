//! PERSPECTIVA on Windows, macOS and Linux.
//!
//! `perspectiva-desktop --mcp [port]` also lets the AI clients of this computer work in the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use perspectiva_project::{Document, SharedSession, Template, share};
use std::error::Error;
use std::net::SocketAddr;
use std::sync::mpsc::channel;

const PORT: u16 = 7878;

/// Starts the MCP server on a thread of its own and waits until it listens.
fn start_mcp(session: SharedSession, port: u16) -> Result<SocketAddr, String> {
    let (sender, receiver) = channel::<Result<SocketAddr, String>>();
    std::thread::spawn(move || {
        let ready = sender.clone();
        let served = tokio::runtime::Runtime::new()
            .map_err(|e| e.to_string())
            .and_then(|runtime| {
                let serve = perspectiva_mcp::serve_http(session, port, move |a| {
                    let _ = ready.send(Ok(a));
                });
                runtime.block_on(serve).map_err(|e| e.to_string())
            });
        if let Err(e) = served {
            tracing::error!("{e}");
            let _ = sender.send(Err(e));
        }
    });
    receiver.recv().map_err(|e| e.to_string())?
}

fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt().with_writer(std::io::stderr).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let session = share(Document::new(Template::FurnishedRoom));
    let mcp = match args.first().map(String::as_str) {
        None => None,
        Some("--mcp") => {
            let port = args
                .get(1)
                .map_or(Ok(PORT), |p| p.parse())
                .map_err(|_| "this is not a port")?;
            Some(match start_mcp(session.clone(), port) {
                Ok(address) => format!("http://{address}/mcp"),
                // The window still opens, and says so.
                Err(e) => e,
            })
        }
        Some(other) => return Err(format!("unknown option {other}; try --mcp [port]").into()),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("PERSPECTIVA")
            .with_app_id("perspectiva")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([420.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "perspectiva",
        options,
        Box::new(move |cc| {
            let mut app = perspectiva_ui::App::new(cc, session);
            app.mcp = mcp;
            Ok(Box::new(app))
        }),
    )?;
    Ok(())
}
