// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Named-pipe IPC server: hardened pipe creation, the accept loop and per-connection sessions
//! (design D4, D6, D7).

use std::io;
use std::os::windows::io::AsRawHandle;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use orlum_core::{Error, Result};
use orlum_engine::{Engine, HostMode, Subscription};
use orlum_proto::frame::{read_frame_async, write_frame_async};
use orlum_proto::rpc::{decode_request, encode_notification, encode_response};
use orlum_proto::session::{CallerPrivilege, RequestHandler, Session, SessionReply};
use orlum_proto::types::{ClientKind, Request};
use tokio::io::{AsyncWrite, ReadHalf};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use tokio::sync::{Notify, mpsc, watch};
use tokio::task::JoinSet;
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_PIPE_BUSY, HANDLE};
use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;

use crate::security::SecurityAttrs;

/// Maximum concurrent client connections.
pub const MAX_CONNECTIONS: usize = 64;
/// A connection must complete `daemon.hello` within this time.
pub const HELLO_DEADLINE: Duration = Duration::from_secs(5);

/// Creates instances of the daemon pipe with the mode's security attributes.
pub struct PipeListener {
    name: String,
    security: SecurityAttrs,
}

impl PipeListener {
    /// Create the first instance (`FILE_FLAG_FIRST_PIPE_INSTANCE`). If the name already exists
    /// it fails with `permission_denied`, reason `pipe_name_taken`.
    pub fn bind(name: &str, security: SecurityAttrs) -> Result<(Self, NamedPipeServer)> {
        let listener = Self {
            name: name.to_owned(),
            security,
        };
        let first = listener.create(true).map_err(|e| {
            let code = e.raw_os_error();
            if code == Some(ERROR_ACCESS_DENIED.0 as i32) || code == Some(ERROR_PIPE_BUSY.0 as i32)
            {
                Error::permission_denied(format!(
                    "the pipe name {name} is already taken by another process"
                ))
                .with_reason(orlum_core::reason::PIPE_NAME_TAKEN)
                .with_hint(
                    "another process created the Orlum pipe; stop it and start the daemon again",
                )
            } else {
                Error::internal(format!("cannot create the pipe {name}")).with_source(e)
            }
        })?;
        Ok((listener, first))
    }

    fn create(&self, first: bool) -> io::Result<NamedPipeServer> {
        let mut opts = ServerOptions::new();
        opts.first_pipe_instance(first).reject_remote_clients(true);
        // SAFETY: `as_ptr` points to a valid SECURITY_ATTRIBUTES whose descriptor is owned by
        // `self.security`, which outlives this call.
        unsafe { opts.create_with_security_attributes_raw(&self.name, self.security.as_ptr()) }
    }

    /// Create the next listening instance, retrying on failure until it works or `stop` fires.
    async fn next_instance(&self, stop: &mut watch::Receiver<bool>) -> Option<NamedPipeServer> {
        loop {
            match self.create(false) {
                Ok(s) => return Some(s),
                Err(e) => {
                    tracing::error!(pipe = %self.name, error = %e, "cannot create a pipe instance");
                    tokio::select! {
                        () = tokio::time::sleep(Duration::from_millis(250)) => {}
                        _ = stop.changed() => return None,
                    }
                }
            }
        }
    }
}

/// Decrements the active-connection count when the connection task ends.
struct ActiveGuard(Arc<AtomicUsize>);

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Accept connections until `stop` becomes `true`, always keeping one spare listening instance.
/// On stop, every open connection is closed before this returns.
pub async fn accept_loop(
    listener: PipeListener,
    mut server: NamedPipeServer,
    engine: Arc<Engine>,
    handler: Arc<dyn RequestHandler>,
    mut stop: watch::Receiver<bool>,
) {
    let active = Arc::new(AtomicUsize::new(0));
    let mut conns = JoinSet::new();
    loop {
        if *stop.borrow() {
            break;
        }
        let connected = tokio::select! {
            r = server.connect() => r,
            _ = stop.changed() => break,
            Some(_) = conns.join_next(), if !conns.is_empty() => continue,
        };
        let Some(next) = listener.next_instance(&mut stop).await else {
            break;
        };
        let pipe = std::mem::replace(&mut server, next);
        if let Err(e) = connected {
            tracing::debug!(error = %e, "pipe connect failed");
            continue;
        }
        if active.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
            tracing::warn!(
                limit = MAX_CONNECTIONS,
                "connection refused: too many clients"
            );
            conns.spawn(reject(pipe));
        } else {
            active.fetch_add(1, Ordering::SeqCst);
            let guard = ActiveGuard(Arc::clone(&active));
            conns.spawn(serve(
                pipe,
                Arc::clone(&engine),
                Arc::clone(&handler),
                guard,
            ));
        }
    }
    drop(server);
    let open = conns.len();
    conns.shutdown().await;
    tracing::debug!(
        connections = open,
        "accept loop stopped; connections closed"
    );
}

async fn reject(mut pipe: NamedPipeServer) {
    let err = Error::internal("too many clients are connected to the daemon")
        .with_reason(orlum_core::reason::TOO_MANY_CLIENTS);
    let _ = write_frame_async(&mut pipe, &encode_response(None, &Err(err))).await;
    // Dropping closes the handle; the client can still read the buffered response.
}

/// One step of the connection loop.
enum Step {
    Reply(Vec<u8>),
    Ignore,
    Close,
}

type FrameResult = Result<Option<Vec<u8>>>;

async fn read_loop(mut rd: ReadHalf<NamedPipeServer>, tx: mpsc::Sender<FrameResult>) {
    loop {
        let r = read_frame_async(&mut rd).await;
        let end = !matches!(r, Ok(Some(_)));
        if tx.send(r).await.is_err() || end {
            return;
        }
    }
}

/// Serve one connection: hello deadline, in-order requests and interleaved notifications.
async fn serve(
    pipe: NamedPipeServer,
    engine: Arc<Engine>,
    handler: Arc<dyn RequestHandler>,
    _active: ActiveGuard,
) {
    // Raw server-end handle, kept for the caller-privilege check (valid while the halves live).
    let raw = pipe.as_raw_handle() as usize;
    let (rd, mut wr) = tokio::io::split(pipe);
    let (ftx, mut frx) = mpsc::channel::<FrameResult>(4);
    let reader = tokio::spawn(read_loop(rd, ftx));

    let notify = Arc::new(Notify::new());
    let mut sub: Option<Arc<Subscription>> = None;
    let mut session = Some(Session::new());
    let hello_deadline = tokio::time::sleep(HELLO_DEADLINE);
    tokio::pin!(hello_deadline);

    loop {
        let ready = session.as_ref().is_some_and(Session::is_ready);
        let step = tokio::select! {
            frame = frx.recv() => match frame {
                None | Some(Ok(None)) => Step::Close,
                Some(Err(e)) => {
                    if matches!(e.reason(), Some(orlum_core::reason::FRAME_TOO_LARGE | orlum_core::reason::EMPTY_FRAME)) {
                        tracing::debug!(reason = e.reason(), "frame error; closing connection");
                        let _ = write_frame_async(&mut wr, &encode_response(None, &Err(e))).await;
                    }
                    Step::Close
                }
                Some(Ok(Some(bytes))) => {
                    handle_frame(&bytes, raw, &engine, &handler, &mut session, &mut sub, &notify).await
                }
            },
            () = notify.notified(), if sub.is_some() => {
                if drain(&mut wr, sub.as_deref()).await { Step::Ignore } else { Step::Close }
            }
            () = &mut hello_deadline, if !ready => {
                tracing::debug!("no daemon.hello within 5 s; closing connection");
                Step::Close
            }
        };
        match step {
            Step::Reply(bytes) => {
                if write_frame_async(&mut wr, &bytes).await.is_err() {
                    break;
                }
            }
            Step::Ignore => {}
            Step::Close => break,
        }
    }

    reader.abort();
    if let Some(sub) = sub {
        sub.close();
    }
    // `session` drops here, unregistering the client.
}

async fn handle_frame(
    bytes: &[u8],
    raw_pipe: usize,
    engine: &Arc<Engine>,
    handler: &Arc<dyn RequestHandler>,
    session: &mut Option<Session>,
    sub: &mut Option<Arc<Subscription>>,
    notify: &Arc<Notify>,
) -> Step {
    let (id, mut request) = match decode_request(bytes) {
        Ok((Some(id), req)) => (Some(id), req),
        // Client notifications (no id) are ignored.
        Ok((None, _)) => return Step::Ignore,
        Err((None, e))
            if !matches!(
                e.reason(),
                Some(orlum_core::reason::PARSE_ERROR | orlum_core::reason::INVALID_REQUEST)
            ) =>
        {
            return Step::Ignore;
        }
        Err((id, e)) => return Step::Reply(encode_response(id, &Err(e))),
    };

    let mode = engine.mode();
    let Some(mut s) = session.take() else {
        return Step::Close;
    };
    let eng = Arc::clone(handler);
    // `handle` may block up to ~2 s (wait options), and the privilege and caller lookups
    // impersonate the client, so all of it runs on the blocking pool.
    let joined = tokio::task::spawn_blocking(move || {
        // Only a connection that completed `daemon.hello` gets a token lookup, and only a
        // `bridge` client gets the caller lookup of `bridge.attach`.
        let ready = s.is_ready();
        let privilege = if ready {
            caller_privilege(mode, raw_pipe, &request)
        } else {
            CallerPrivilege::UNPRIVILEGED
        };
        // The bridge host's process, session and user come from the pipe, never from the
        // params.
        if let Request::BridgeAttach(p) = &mut request {
            p.caller = None;
            if s.client().is_some_and(|c| c.kind == ClientKind::Bridge) {
                p.caller = Some(crate::bridge_caller::pipe_caller(HANDLE(
                    raw_pipe as *mut std::ffi::c_void,
                )));
            }
        }
        let reply = s.handle_as(&*eng, request, privilege);
        (s, reply)
    })
    .await;
    let Ok((s, reply)) = joined else {
        tracing::error!("request handler panicked; closing connection");
        return Step::Close;
    };
    *session = Some(s);

    let result = match reply {
        Ok(SessionReply::Response(r)) => Ok(r),
        Ok(SessionReply::Subscribe { events, response }) => {
            attach(engine, sub, notify, events);
            Ok(response)
        }
        Err(e) => Err(e),
    };
    Step::Reply(encode_response(id, &result))
}

/// Caller privilege for one request (zone-resize design D3). Only `devices.resize_zone`, the
/// methods that change drivers (add-runtime-device-packs D2) and `bridge.status` (the host's
/// pid and user, add-sdk-bridges D2) in service scope need it, so only then is the client's
/// token checked. The `run` pipe is owner-only, so its caller is
/// the user who started the daemon.
fn caller_privilege(mode: HostMode, raw_pipe: usize, request: &Request) -> CallerPrivilege {
    match (mode, request) {
        (
            HostMode::Service,
            Request::DevicesResizeZone(_)
            | Request::DriversSet(_)
            | Request::PacksTry(_)
            | Request::PacksKeep(_)
            | Request::PacksRemove(_)
            | Request::BridgeStatus(_),
        ) => {
            let pipe = HANDLE(raw_pipe as *mut std::ffi::c_void);
            CallerPrivilege {
                elevated: crate::security::pipe_client_is_elevated_admin(pipe),
            }
        }
        (HostMode::Service, _) => CallerPrivilege::UNPRIVILEGED,
        _ => CallerPrivilege::ELEVATED,
    }
}

/// Attach or replace the connection's subscription. An empty filtered list unsubscribes
/// (the engine treats an empty list as "every event").
fn attach(
    engine: &Engine,
    sub: &mut Option<Arc<Subscription>>,
    notify: &Arc<Notify>,
    events: Vec<String>,
) {
    if events.is_empty() {
        if let Some(old) = sub.take() {
            old.close();
        }
        return;
    }
    match sub {
        Some(existing) => existing.set_filter(events),
        None => {
            let n = Arc::clone(notify);
            *sub = Some(engine.subscribe(events, Box::new(move || n.notify_one())));
        }
    }
}

/// Write every queued notification. Returns `false` if the connection must close (write error
/// or queue overflow).
async fn drain<W: AsyncWrite + Unpin>(wr: &mut W, sub: Option<&Subscription>) -> bool {
    let Some(sub) = sub else {
        return true;
    };
    loop {
        if sub.overflowed() {
            tracing::warn!("subscriber queue overflowed; closing connection");
            return false;
        }
        let Some(n) = sub.pop() else {
            return true;
        };
        if write_frame_async(wr, &encode_notification(&n))
            .await
            .is_err()
        {
            return false;
        }
    }
}

/// Process id of the server of `pipe_name`, if a server is listening.
pub fn pipe_server_pid(pipe_name: &str) -> Option<u32> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(pipe_name)
        .ok()?;
    let mut pid = 0u32;
    // SAFETY: `file` is an open pipe client handle for the duration of the call; `pid` is a
    // valid out pointer.
    unsafe { GetNamedPipeServerProcessId(HANDLE(file.as_raw_handle()), &raw mut pid) }.ok()?;
    (pid != 0).then_some(pid)
}
