// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Service connection: lazy daemon pipe (with reconnect) or an embedded engine.

use std::sync::Arc;
use std::time::Duration;

use orlum_client::{Client, ConnectOptions};
use orlum_core::{ErrorCode, Result};
use orlum_proto::types::{ClientInfo, ClientKind};
use tokio::sync::Mutex;

use crate::McpBackend;

pub(crate) const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_NAME_CHARS: usize = 64;

/// Sanitize an MCP `clientInfo.name`: drop control characters, trim, cap at 64 characters,
/// and fall back to `unknown`.
pub fn sanitize_client_name(name: Option<&str>) -> String {
    let cleaned: String = name
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_NAME_CHARS)
        .collect();
    let cleaned = cleaned.trim().to_owned();
    if cleaned.is_empty() {
        "unknown".to_owned()
    } else {
        cleaned
    }
}

/// One client per MCP session, created on first use with a fixed identity.
pub(crate) struct Backend {
    kind: McpBackend,
    client: Mutex<Option<Arc<Client>>>,
    name: std::sync::Mutex<Option<String>>,
}

impl Backend {
    pub(crate) fn new(kind: McpBackend) -> Self {
        Self {
            kind,
            client: Mutex::new(None),
            name: std::sync::Mutex::new(None),
        }
    }

    /// Fix the session identity (first caller wins; reconnects reuse it).
    pub(crate) fn set_client_name(&self, raw: Option<&str>) -> String {
        let mut guard = self
            .name
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard
            .get_or_insert_with(|| sanitize_client_name(raw))
            .clone()
    }

    fn client_name(&self) -> String {
        self.name
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .unwrap_or_else(|| "unknown".to_owned())
    }

    /// The connected client, connecting (or reconnecting) if needed.
    pub(crate) async fn client(&self) -> Result<Arc<Client>> {
        let mut guard = self.client.lock().await;
        if let Some(c) = guard.as_ref() {
            return Ok(Arc::clone(c));
        }
        let name = self.client_name();
        let client = match &self.kind {
            McpBackend::Daemon { instance } => {
                Client::connect(ConnectOptions {
                    instance: instance.clone(),
                    client_name: name,
                    client_kind: ClientKind::Mcp,
                    connect_timeout: TIMEOUT,
                    request_timeout: TIMEOUT,
                })
                .await?
            }
            McpBackend::Embedded(handler) => {
                Client::embedded(
                    Arc::clone(handler),
                    ClientInfo {
                        name,
                        kind: ClientKind::Mcp,
                        connection: 0,
                    },
                )
                .await?
            }
        };
        let client = Arc::new(client);
        *guard = Some(Arc::clone(&client));
        Ok(client)
    }

    /// Run `f` against the client; on a connection failure, drop the client so the next call
    /// reconnects (same identity, same trust check).
    pub(crate) async fn with<T, F, Fut>(&self, f: F) -> Result<T>
    where
        F: FnOnce(Arc<Client>) -> Fut,
        Fut: Future<Output = Result<T>>,
    {
        let client = self.client().await?;
        let result = f(Arc::clone(&client)).await;
        if let Err(e) = &result
            && e.code() == ErrorCode::DaemonUnavailable
            && !client.is_embedded()
        {
            let mut guard = self.client.lock().await;
            if guard.as_ref().is_some_and(|c| Arc::ptr_eq(c, &client)) {
                tracing::warn!(error = %e, "lost the Orlum service connection; will reconnect on the next call");
                *guard = None;
            }
        }
        result
    }

    /// Drop the connection (session end).
    pub(crate) async fn close(&self) {
        self.client.lock().await.take();
    }
}
