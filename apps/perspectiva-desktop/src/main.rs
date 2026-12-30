//! PERSPECTIVA on Windows, macOS and Linux.
//!
//! `perspectiva-desktop [file] [--mcp [port]]`: opens a model or a project, and lets the AI clients of
//! this computer work in the window. `perspectiva-desktop --extensions install|remove`: adds our
//! buttons to BIMCraft and SketchCraft, or takes them away, without a window. `--live bimcraft|sketchcraft`
//! follows what one has open. `--attendant` waits, without a window, for a button that asks for a drawing.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod attendant;

use perspectiva_project::{
    Document, Folders, Program, SharedSession, Startup, Template, be_present, folder, follow, share,
};
use perspectiva_share::Share;
use std::error::Error;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::mpsc::channel;

const PORT: u16 = 7979;

/// Starts the MCP server on a thread of its own and waits until it listens.
fn start_mcp(session: SharedSession, share: Share, port: u16) -> Result<SocketAddr, String> {
    let (sender, receiver) = channel::<Result<SocketAddr, String>>();
    std::thread::spawn(move || {
        let ready = sender.clone();
        let served = tokio::runtime::Runtime::new()
            .map_err(|e| e.to_string())
            .and_then(|runtime| {
                let serve = perspectiva_mcp::serve_http(session, share, port, move |a| {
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

/// Those a former version installed follow this one.
fn renew_buttons() {
    for e in Folders::of_this_computer().extensions() {
        if e.installed()
            && !e.current()
            && let Err(why) = e.install()
        {
            tracing::warn!(
                "the buttons in {} are those of a former version: {why}",
                e.program.name()
            );
        }
    }
}

fn remove_buttons() -> Result<(), Box<dyn Error>> {
    // Nothing is left to attend to.
    if let Some(s) = Startup::of_this_computer() {
        s.disable()?;
    }
    for e in Folders::of_this_computer().extensions() {
        e.remove()?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt().with_writer(std::io::stderr).init();
    let session = share(Document::new(Template::FurnishedRoom));
    let tablets = Share::default();
    let (mut mcp, mut file, mut live) = (None, None, None);
    let mut args = std::env::args_os().skip(1).peekable();
    while let Some(arg) = args.next() {
        if arg == "--mcp" {
            let given = args.peek().and_then(|p| p.to_str()?.parse().ok());
            if given.is_some() {
                args.next();
            }
            mcp = Some(
                match start_mcp(session.clone(), tablets.clone(), given.unwrap_or(PORT)) {
                    Ok(address) => format!("http://{address}/mcp"),
                    // The window still opens, and says so.
                    Err(e) => e,
                },
            );
        } else if arg == "--extensions" {
            let all = Folders::of_this_computer().extensions();
            return match args.next().as_deref().and_then(|a| a.to_str()) {
                Some("install") => Ok(all.iter().try_for_each(|e| e.install())?),
                Some("remove") => remove_buttons(),
                _ => Err("--extensions takes install or remove".into()),
            };
        } else if arg == "--attendant" {
            renew_buttons();
            return attendant::attend();
        } else if arg == "--live" {
            live = Some(match args.next().as_deref().and_then(|a| a.to_str()) {
                Some("bimcraft") => Program::Bimcraft,
                Some("sketchcraft") => Program::Sketchcraft,
                _ => return Err("--live takes bimcraft or sketchcraft".into()),
            });
        } else if arg.to_string_lossy().starts_with("--") {
            return Err(format!("unknown option {}; try [file] [--mcp [port]]", arg.display()).into());
        } else {
            file = Some(PathBuf::from(arg));
        }
    }
    // What is saved in BIMCraft or SketchCraft shows by itself.
    follow(&session);
    renew_buttons();
    // Kept until the end: the attendant leaves requests to an open window.
    let _present = folder().and_then(|f| be_present(&f).ok());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("PERSPECTIVA")
            .with_app_id("perspectiva")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([420.0, 480.0])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/perspectiva.png"))
                    .unwrap_or_default(),
            ),
        ..Default::default()
    };
    eframe::run_native(
        "perspectiva",
        options,
        Box::new(move |cc| {
            let mut app = perspectiva_ui::App::new(cc, session);
            app.mcp = mcp;
            app.share = tablets;
            if let Some(file) = file {
                app.open_path(&cc.egui_ctx, file);
            }
            if let Some(program) = live {
                app.open_live(program);
            }
            Ok(Box::new(app))
        }),
    )?;
    Ok(())
}
