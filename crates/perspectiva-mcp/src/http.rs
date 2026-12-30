use crate::Server;
use perspectiva_project::SharedSession;
use perspectiva_share::Share;
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

#[derive(Debug)]
pub struct Error(std::io::Error);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the MCP server could not listen on this port: {}", self.0)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self(e)
    }
}

/// Serves clients of this computer at `http://127.0.0.1:<port>/mcp`, all on the same session.
/// `ready` is told the address once it listens; port 0 picks a free one.
///
/// Only this computer can connect, and pages open in a browser cannot: any request that carries an
/// `Origin` is refused.
pub async fn serve_http(
    session: SharedSession,
    share: Share,
    port: u16,
    ready: impl FnOnce(SocketAddr),
) -> Result<(), Error> {
    let config = StreamableHttpServerConfig::default().enforce_origin_validation();
    let service = StreamableHttpService::new(
        move || Ok(Server::new(session.clone(), share.clone())),
        Arc::new(LocalSessionManager::default()),
        config,
    );
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    ready(listener.local_addr()?);
    axum::serve(listener, axum::Router::new().nest_service("/mcp", service)).await?;
    Ok(())
}
