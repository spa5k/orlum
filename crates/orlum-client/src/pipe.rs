// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Pipe backend: a framed JSON-RPC connection with one background reader task that
//! demultiplexes responses (by id) and notifications.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use orlum_core::{Error, ErrorCode, Result};
use orlum_proto::MAX_FRAME;
use orlum_proto::frame::{read_frame_async, write_frame_async};
use orlum_proto::rpc::{JSONRPC_VERSION, RpcId, RpcResponse};
use orlum_proto::types::{Notification, Request, decode_notification};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

type Writer = Box<dyn AsyncWrite + Send + Unpin>;
type Reply = oneshot::Sender<Result<Value>>;

/// Why the connection ended; turned into a fresh [`Error`] for every waiter.
#[derive(Clone)]
struct Closed {
    code: ErrorCode,
    message: String,
    reason: Option<String>,
}

impl Closed {
    fn lost(message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::DaemonUnavailable,
            message: message.into(),
            reason: None,
        }
    }

    fn to_error(&self) -> Error {
        let err = Error::new(self.code, self.message.clone());
        match &self.reason {
            Some(r) => err.with_reason(r.clone()),
            None => err,
        }
    }
}

#[derive(Default)]
struct State {
    pending: HashMap<i64, Reply>,
    closed: Option<Closed>,
    events: Option<mpsc::UnboundedSender<Notification>>,
}

struct Shared {
    writer: tokio::sync::Mutex<Option<Writer>>,
    state: Mutex<State>,
    next_id: AtomicI64,
    request_timeout: Duration,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn closed_error(&self) -> Error {
        match &self.state().closed {
            Some(c) => c.to_error(),
            None => Error::daemon_unavailable("the connection to the daemon was closed"),
        }
    }

    /// Mark the connection closed and fail every pending request.
    fn close(&self, why: Closed) {
        let (pending, events, why) = {
            let mut st = self.state();
            if st.closed.is_none() {
                st.closed = Some(why);
            }
            let why = st.closed.clone().unwrap_or_else(|| Closed::lost("closed"));
            (std::mem::take(&mut st.pending), st.events.take(), why)
        };
        for (_, tx) in pending {
            let _ = tx.send(Err(why.to_error()));
        }
        drop(events);
    }

    fn dispatch(&self, buf: &[u8]) {
        let value: Value = match serde_json::from_slice(buf) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("ignoring undecodable frame from the daemon: {e}");
                return;
            }
        };
        let is_response = value.get("id").is_some_and(|id| !id.is_null())
            || value.get("result").is_some()
            || value.get("error").is_some();
        if is_response {
            let (id, result) = match parse_response(value) {
                Ok(r) => r,
                Err(e) => {
                    tracing::warn!("ignoring malformed response from the daemon: {e}");
                    return;
                }
            };
            let Some(RpcId::Number(id)) = id else {
                if let Err(e) = result {
                    tracing::warn!(code = %e.code(), "daemon reported an error without a request id: {e}");
                }
                return;
            };
            if let Some(tx) = self.state().pending.remove(&id) {
                let _ = tx.send(result);
            }
        } else if let Value::Object(mut obj) = value {
            let Some(Value::String(method)) = obj.remove("method") else {
                return;
            };
            let params = obj.remove("params").unwrap_or(Value::Null);
            let Some(n) = decode_notification(&method, params) else {
                tracing::debug!(method, "skipping unknown or undecodable notification");
                return;
            };
            let mut st = self.state();
            if let Some(tx) = &st.events
                && tx.send(n).is_err()
            {
                st.events = None;
            }
        }
    }
}

/// Decode a JSON-RPC response value into its id and either the raw result or the mapped error.
pub(crate) fn parse_response(value: Value) -> Result<(Option<RpcId>, Result<Value>)> {
    let resp: RpcResponse = serde_json::from_value(value)
        .map_err(|e| Error::internal(format!("malformed response from the daemon: {e}")))?;
    let result = match resp.error {
        Some(err) => Err(err.into_error()),
        None => Ok(resp.result.unwrap_or(Value::Null)),
    };
    Ok((resp.id, result))
}

/// Serialize `request` as a JSON-RPC envelope with `id`, refusing payloads over 1 MiB.
pub(crate) fn encode_request(id: i64, request: &Request) -> Result<Vec<u8>> {
    let mut envelope = serde_json::to_value(request).map_err(|e| {
        Error::invalid_params(format!(
            "cannot serialize {} request: {e}",
            request.method()
        ))
    })?;
    if let Value::Object(obj) = &mut envelope {
        obj.insert("jsonrpc".into(), Value::from(JSONRPC_VERSION));
        obj.insert("id".into(), Value::from(id));
    }
    let bytes = serde_json::to_vec(&envelope).map_err(|e| {
        Error::invalid_params(format!(
            "cannot serialize {} request: {e}",
            request.method()
        ))
    })?;
    if bytes.len() > MAX_FRAME {
        return Err(Error::invalid_params(format!(
            "{} request is {} bytes, over the {MAX_FRAME}-byte frame limit",
            request.method(),
            bytes.len()
        ))
        .with_reason(orlum_core::reason::FRAME_TOO_LARGE));
    }
    Ok(bytes)
}

/// Removes a pending entry when the request future finishes or is dropped.
struct PendingGuard<'a> {
    shared: &'a Shared,
    id: i64,
}

impl Drop for PendingGuard<'_> {
    fn drop(&mut self) {
        self.shared.state().pending.remove(&self.id);
    }
}

/// A live pipe connection. Dropping it stops the reader and closes the pipe.
pub(crate) struct PipeConn {
    shared: Arc<Shared>,
    reader: JoinHandle<()>,
}

impl Drop for PipeConn {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

impl PipeConn {
    /// Start the reader task over `stream`. Must be called inside a tokio runtime.
    pub(crate) fn start<S>(stream: S, request_timeout: Duration) -> Self
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let (rd, wr) = tokio::io::split(stream);
        let shared = Arc::new(Shared {
            writer: tokio::sync::Mutex::new(Some(Box::new(wr))),
            state: Mutex::new(State::default()),
            next_id: AtomicI64::new(1),
            request_timeout,
        });
        let reader = tokio::spawn(reader_loop(rd, Arc::clone(&shared)));
        Self { shared, reader }
    }

    pub(crate) async fn request(&self, request: &Request) -> Result<Value> {
        let shared = &*self.shared;
        let method = request.method();
        let id = shared.next_id.fetch_add(1, Ordering::Relaxed);
        let bytes = encode_request(id, request)?;

        let (tx, rx) = oneshot::channel();
        {
            let mut st = shared.state();
            if let Some(c) = &st.closed {
                return Err(c.to_error());
            }
            st.pending.insert(id, tx);
        }
        let _guard = PendingGuard { shared, id };

        let timeout_err = || {
            Error::daemon_unavailable(format!(
                "the daemon did not answer {method} within {} ms",
                shared.request_timeout.as_millis()
            ))
            .with_reason(orlum_core::reason::TIMEOUT)
        };
        let deadline = tokio::time::Instant::now() + shared.request_timeout;

        let write = async {
            let mut w = shared.writer.lock().await;
            match w.as_mut() {
                Some(w) => write_frame_async(w, &bytes).await,
                None => Err(shared.closed_error()),
            }
        };
        match tokio::time::timeout_at(deadline, write).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) if e.code() == ErrorCode::DaemonUnavailable => return Err(e),
            Ok(Err(e)) => {
                return Err(Error::daemon_unavailable(format!(
                    "lost the connection to the daemon: {e}"
                )));
            }
            Err(_) => return Err(timeout_err()),
        }

        match tokio::time::timeout_at(deadline, rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(shared.closed_error()),
            Err(_) => Err(timeout_err()),
        }
    }

    /// Install a fresh notification channel, replacing any previous one.
    pub(crate) fn attach_events(&self) -> mpsc::UnboundedReceiver<Notification> {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut st = self.shared.state();
        if st.closed.is_none() {
            st.events = Some(tx);
        }
        rx
    }

    pub(crate) fn detach_events(&self) {
        self.shared.state().events = None;
    }

    pub(crate) fn closed_error(&self) -> Error {
        self.shared.closed_error()
    }
}

async fn reader_loop<R: AsyncRead + Unpin>(mut rd: R, shared: Arc<Shared>) {
    let why = loop {
        match read_frame_async(&mut rd).await {
            Ok(Some(buf)) => shared.dispatch(&buf),
            Ok(None) => break Closed::lost("the daemon closed the connection"),
            Err(e) if e.reason() == Some(orlum_core::reason::FRAME_TOO_LARGE) => {
                break Closed {
                    code: ErrorCode::Internal,
                    message: format!("the daemon sent an oversized frame: {e}"),
                    reason: Some(orlum_core::reason::FRAME_TOO_LARGE.into()),
                };
            }
            Err(e) => break Closed::lost(format!("lost the connection to the daemon: {e}")),
        }
    };
    tracing::debug!(reason = why.message, "pipe connection closed");
    shared.close(why);
    drop(rd);
    // Drop the write half too so the pipe handle is actually closed.
    shared.writer.lock().await.take();
}

/// Open the daemon pipe, verify the server and return the connected stream.
#[cfg(windows)]
pub(crate) async fn open(
    instance: Option<&str>,
    connect_timeout: Duration,
) -> Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    use std::os::windows::io::AsRawHandle;
    use tokio::net::windows::named_pipe::ClientOptions;

    // SecurityIdentification << 16 (winbase.h); tokio adds SECURITY_SQOS_PRESENT.
    const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
    const ERROR_FILE_NOT_FOUND: i32 = 2;
    const ERROR_ACCESS_DENIED: i32 = 5;
    const ERROR_PIPE_BUSY: i32 = 231;

    let name = crate::pipe_name::pipe_name(instance);
    let deadline = tokio::time::Instant::now() + connect_timeout;
    let pipe = loop {
        match ClientOptions::new()
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .open(&name)
        {
            Ok(pipe) => break pipe,
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) => {
                if tokio::time::Instant::now() >= deadline {
                    return Err(Error::daemon_unavailable(format!(
                        "the daemon pipe {name} stayed busy for {} ms",
                        connect_timeout.as_millis()
                    ))
                    .with_reason(orlum_core::reason::BUSY)
                    .with_hint("the daemon is overloaded; retry in a moment"));
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(e) if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND) => {
                return Err(Error::daemon_unavailable(format!(
                    "the Orlum daemon is not running (no pipe {name})"
                ))
                .with_hint(unavailable_hint(instance)));
            }
            Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED) => {
                return Err(Error::permission_denied(format!(
                    "access to the daemon pipe {name} was denied"
                ))
                .with_hint(
                    "the service only accepts interactive users; run from an interactive session",
                )
                .with_source(e));
            }
            Err(e) => {
                return Err(Error::daemon_unavailable(format!(
                    "cannot open the daemon pipe {name}: {e}"
                ))
                .with_hint(unavailable_hint(instance))
                .with_source(e));
            }
        }
    };
    crate::trust::verify_pipe_server(pipe.as_raw_handle(), instance)?;
    Ok(pipe)
}

/// Hint for a missing daemon, based on the SCM state of the `Orlum` service.
#[cfg(windows)]
fn unavailable_hint(instance: Option<&str>) -> String {
    use crate::scm::{ServiceState, query_service};

    if let Some(i) = instance {
        return format!("start it with `orlumd run --instance {i}`");
    }
    match query_service() {
        ServiceState::NotInstalled => "run `orlumd install` from an elevated prompt (or `orlumd run` for development)".into(),
        ServiceState::Stopped => "run `orlumd start` from an elevated prompt".into(),
        ServiceState::StartPending => "the Orlum service is starting; retry in a moment".into(),
        _ => "the Orlum service is not serving its pipe; check its logs or restart it with `orlumd start` from an elevated prompt".into(),
    }
}
