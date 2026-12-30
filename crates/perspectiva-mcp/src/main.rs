//! `perspectiva-mcp`: PERSPECTIVA for AI clients, without a window.

use perspectiva_mcp::clients::{CLIENTS, Link};
use perspectiva_mcp::{serve_http, serve_stdio};
use perspectiva_project::{Document, Template, follow, share};
use perspectiva_share::Share;
use std::error::Error;

const HELP: &str = "PERSPECTIVA MCP server

  perspectiva-mcp                      serve one AI client over standard input and output
  perspectiva-mcp --http [port]        serve this computer's clients at http://127.0.0.1:7979/mcp
  perspectiva-mcp config [client]      print what to paste in an AI client's settings
  perspectiva-mcp config [client] --http [port]
                                       the same, to join a running server or application

To let AI clients work in the window you see, start the application with
`perspectiva-desktop --mcp`, then use `config <client> --http`.";

const PORT: u16 = 7979;

fn port_after(args: &[String], flag: &str) -> Result<Option<u16>, Box<dyn Error>> {
    let Some(i) = args.iter().position(|a| a == flag) else {
        return Ok(None);
    };
    Ok(Some(match args.get(i + 1) {
        Some(p) => p.parse().map_err(|_| format!("{p} is not a port"))?,
        None => PORT,
    }))
}

fn config(args: &[String]) -> Result<(), Box<dyn Error>> {
    let link = match port_after(args, "--http")? {
        Some(port) => Link::Address(format!("http://127.0.0.1:{port}/mcp")),
        None => Link::Program(std::env::current_exe()?.display().to_string()),
    };
    let wanted = args.first().filter(|a| !a.starts_with("--"));
    let chosen: Vec<_> = CLIENTS
        .iter()
        .filter(|c| wanted.is_none_or(|w| w == c.key))
        .collect();
    if chosen.is_empty() {
        let known: Vec<&str> = CLIENTS.iter().map(|c| c.key).collect();
        return Err(format!("unknown client; the known ones are {}", known.join(", ")).into());
    }
    for c in chosen {
        println!("# {}: {}\n{}\n", c.name, c.place, c.text(&link));
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let session = || {
        let session = share(Document::new(Template::SimpleRoom));
        follow(&session);
        session
    };
    match args.first().map(String::as_str) {
        None => serve_stdio(session()).await,
        Some("--http") => {
            let port = port_after(&args, "--http")?.unwrap_or(PORT);
            // Standard output is left alone: only the stdio transport may write to it.
            Ok(serve_http(session(), Share::default(), port, |a| {
                eprintln!("listening on http://{a}/mcp")
            })
            .await?)
        }
        Some("config") => config(&args[1..]),
        Some("--help" | "-h") => {
            println!("{HELP}");
            Ok(())
        }
        Some(other) => Err(format!("unknown option {other}\n\n{HELP}").into()),
    }
}
