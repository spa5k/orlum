// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Per-connection sessions over any byte stream (add-macos-app D3): the hello deadline,
//! in-order requests, interleaved notifications, and the connection limit.
//!
//! This is the transport-independent form of the session loop in `server.rs` (the named-pipe
//! server), with the same behaviour. The Unix socket server uses it. It holds no Unix-only
//! code, so the Windows pipe server can move onto it: implement [`Peer`] for a pipe handle
//! (privilege from `pipe_client_is_elevated_admin`, caller from `bridge_caller::pipe_caller`),
//! then remove the `cfg(unix)` on this module in `lib.rs`.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use orlum_core::{Error, Result};
use orlum_engine::{Engine, HostMode, Subscription};
use orlum_proto::bridge::BridgeCaller;
use orlum_proto::frame::{read_frame_async, write_frame_async};
use orlum_proto::rpc::{decode_request, encode_notification, encode_response};
use orlum_proto::session::{CallerPrivilege, RequestHandler, Session, SessionReply};
use orlum_proto::types::{ClientKind, Request};
use tokio::io::{AsyncRead, AsyncWrite, ReadHalf};
use tokio::sync::{Notify, mpsc};

/// Maximum concurrent client connections.
pub const MAX_CONNECTIONS: usize = 64;
/// A connection must complete `daemon.hello` within this time.
pub const HELLO_DEADLINE: Duration = Duration::from_secs(5);

/// What the transport knows about the client on the other end of one connection.
pub trait Peer: Send + Sync + 'static {
    /// Caller privilege for `request` in host `mode` (zone-resize design D3). Only asked
    /// after `daemon.hello` completed. Called on the blocking pool.
    fn privilege(&self, mode: HostMode, request: &Request) -> CallerPrivilege;

    /// Process, session and user of a `bridge` client for `bridge.attach`, taken from the
    /// transport, never from the params. `None` when the transport cannot tell.
    fn bridge_caller(&self) -> Option<BridgeCaller>;
}

/// Counts open connections against [`MAX_CONNECTIONS`].
#[derive(Debug, Clone, Default)]
pub struct ConnectionLimit(Arc<AtomicUsize>);

impl ConnectionLimit {
    pub fn new() -> Self {
        Self::default()
    }

    /// A slot for one more connection, or `None` at the limit. Meant for one accept loop.
    pub fn try_acquire(&self) -> Option<ActiveGuard> {
        // Only the accept loop takes slots, so the check and the increment do not race.
        if self.0.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
            return None;
        }
        self.0.fetch_add(1, Ordering::SeqCst);
        Some(ActiveGuard(Arc::clone(&self.0)))
    }

    /// Open connections now.
    pub fn active(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

/// Frees one [`ConnectionLimit`] slot when the connection task ends.
#[derive(Debug)]
pub struct ActiveGuard(Arc<AtomicUsize>);

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Answer a connection over the limit with `too_many_clients` and close it.
pub async fn reject<S: AsyncWrite + Unpin>(mut stream: S) {
    let err = Error::internal("too many clients are connected to the daemon")
        .with_reason(orlum_core::reason::TOO_MANY_CLIENTS);
    if let Err(e) = write_frame_async(&mut stream, &encode_response(None, &Err(err))).await {
        tracing::debug!(error = %e, "cannot send the too-many-clients answer");
    }
    // Dropping closes the stream; the client can still read the buffered response.
}

/// One step of the connection loop.
enum Step {
    Reply(Vec<u8>),
    Ignore,
    Close,
}

type FrameResult = Result<Option<Vec<u8>>>;

/// Aborts a task when dropped.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn read_loop<S: AsyncRead>(mut rd: ReadHalf<S>, tx: mpsc::Sender<FrameResult>) {
    loop {
        let r = read_frame_async(&mut rd).await;
        let end = !matches!(r, Ok(Some(_)));
        if tx.send(r).await.is_err() || end {
            return;
        }
    }
}

/// Serve one connection: hello deadline, in-order requests and interleaved notifications.
pub async fn serve<S>(
    stream: S,
    peer: Arc<dyn Peer>,
    engine: Arc<Engine>,
    handler: Arc<dyn RequestHandler>,
    _active: ActiveGuard,
) where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (rd, mut wr) = tokio::io::split(stream);
    let (ftx, mut frx) = mpsc::channel::<FrameResult>(4);
    // Aborted also when this task is aborted (daemon shutdown): the read half it owns would
    // otherwise keep the connection open.
    let reader = AbortOnDrop(tokio::spawn(read_loop(rd, ftx)));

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
                        if let Err(we) = write_frame_async(&mut wr, &encode_response(None, &Err(e))).await {
                            tracing::debug!(error = %we, "cannot send the frame error");
                        }
                    }
                    Step::Close
                }
                Some(Ok(Some(bytes))) => {
                    handle_frame(&bytes, &peer, &engine, &handler, &mut session, &mut sub, &notify).await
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

    drop(reader);
    if let Some(sub) = sub {
        sub.close();
    }
    // `session` drops here, unregistering the client.
}

async fn handle_frame(
    bytes: &[u8],
    peer: &Arc<dyn Peer>,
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
    let peer = Arc::clone(peer);
    // `handle` may block up to ~2 s (wait options), and a transport's privilege and caller
    // lookups may block too, so all of it runs on the blocking pool.
    let joined = tokio::task::spawn_blocking(move || {
        // Only a connection that completed `daemon.hello` gets a privilege lookup, and only a
        // `bridge` client gets the caller lookup of `bridge.attach`.
        let ready = s.is_ready();
        let privilege = if ready {
            peer.privilege(mode, &request)
        } else {
            CallerPrivilege::UNPRIVILEGED
        };
        // The bridge host's process, session and user come from the transport, never from
        // the params.
        if let Request::BridgeAttach(p) = &mut request {
            p.caller = None;
            if s.client().is_some_and(|c| c.kind == ClientKind::Bridge) {
                p.caller = peer.bridge_caller();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_counts_and_frees() {
        let limit = ConnectionLimit::new();
        let guards: Vec<_> = (0..MAX_CONNECTIONS)
            .map(|_| limit.try_acquire().unwrap())
            .collect();
        assert_eq!(limit.active(), MAX_CONNECTIONS);
        assert!(limit.try_acquire().is_none());
        drop(guards);
        assert_eq!(limit.active(), 0);
        assert!(limit.try_acquire().is_some());
    }
}
