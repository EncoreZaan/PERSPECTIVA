//! The MCP server of PERSPECTIVA. Tools change and read the same [`SharedSession`] the interface
//! shows; they hold no geometry of their own.

pub mod clients;
mod http;
mod params;
mod server;

pub use http::{Error as HttpError, serve_http};
pub use server::Server;

use perspectiva_project::SharedSession;
use rmcp::ServiceExt;

/// Serves one client over standard input and output, until it leaves.
pub async fn serve_stdio(session: SharedSession) -> Result<(), Box<dyn std::error::Error>> {
    Server::new(session, perspectiva_share::Share::default())
        .serve(rmcp::transport::stdio())
        .await?
        .waiting()
        .await?;
    Ok(())
}
