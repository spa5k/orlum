// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! MCP server exposing Lightsmith to AI agents (run as `lightsmith mcp`).
//!
//! Library only: the CLI installs a stderr-only tracing subscriber and calls [`serve_stdio`].
//! Nothing but MCP JSON-RPC is ever written to stdout.

mod backend;
mod errors;
mod props;
mod ratelimit;
mod server;
mod support;
pub mod text;
mod tools;

use std::sync::Arc;

use lightsmith_core::{Error, Result};
use lightsmith_proto::session::RequestHandler;
use rmcp::ServiceExt;
use rmcp::service::QuitReason;
use tokio::io::{AsyncRead, AsyncWrite};

pub use backend::sanitize_client_name;

/// Where the MCP server sends its IPC requests.
pub enum McpBackend {
    /// Talk to the daemon over the named pipe (lazy connect on the first tool call; hello kind
    /// `mcp` with the sanitized MCP `clientInfo.name`; 5 s timeout; reconnect after a failure).
    Daemon { instance: Option<String> },
    /// Standalone: an in-process engine built (and owned, with the hardware mutex) by the CLI.
    Embedded(Arc<dyn RequestHandler>),
}

pub struct McpOptions {
    pub backend: McpBackend,
    /// Reported as `serverInfo.version` (the same string as `lightsmith --version`).
    pub version: String,
}

/// Serve MCP over stdin/stdout until stdin closes; `Ok(())` on a clean EOF.
pub async fn serve_stdio(opts: McpOptions) -> Result<()> {
    let (stdin, stdout) = rmcp::transport::stdio();
    serve(opts, stdin, stdout).await
}

/// Serve MCP over arbitrary async streams until the reader reaches EOF.
pub async fn serve<R, W>(opts: McpOptions, reader: R, writer: W) -> Result<()>
where
    R: AsyncRead + Send + Unpin + 'static,
    W: AsyncWrite + Send + Unpin + 'static,
{
    let tools = Arc::new(tools::Tools {
        backend: backend::Backend::new(opts.backend),
        limiter: ratelimit::RateLimiter::new(),
        effects: lightsmith_effects::Registry::builtin().list(),
    });
    let handler = server::LightsmithServer::new(Arc::clone(&tools), opts.version);
    let running = match handler.serve((reader, writer)).await {
        Ok(r) => r,
        Err(e) => {
            tools.backend.close().await;
            // A client that disconnects before finishing the handshake is a clean exit too.
            tracing::debug!(error = %e, "MCP session ended during initialization");
            return Ok(());
        }
    };
    let quit = running.waiting().await;
    tools.backend.close().await;
    match quit {
        Ok(QuitReason::JoinError(e)) | Err(e) => {
            Err(Error::internal(format!("MCP server task failed: {e}")))
        }
        Ok(_) => Ok(()),
    }
}
