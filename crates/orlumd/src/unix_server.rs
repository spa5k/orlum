// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Unix domain socket IPC server (add-macos-app D3 to D5): binding with stale-socket handling,
//! the peer user check and the accept loop. Sessions run in [`crate::session`].

use std::io;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use orlum_core::{Error, Result};
use orlum_engine::{Engine, HostMode};
use orlum_proto::bridge::BridgeCaller;
use orlum_proto::session::{CallerPrivilege, RequestHandler};
use orlum_proto::types::Request;
use tokio::net::UnixListener;
use tokio::sync::watch;
use tokio::task::JoinSet;

use crate::session::{self, ConnectionLimit, Peer};

/// The bound daemon socket. Dropping it removes the socket file, if it is still this one.
#[derive(Debug)]
pub struct SocketListener {
    listener: UnixListener,
    path: PathBuf,
    /// Device and inode of the socket file this listener created.
    file_id: (u64, u64),
    /// Our own user id: the only one allowed to connect.
    uid: u32,
}

impl SocketListener {
    /// Bind the daemon socket at `path` (design D4). The folder is made `0700` and the socket
    /// `0600`. A live server on `path` fails with `permission_denied`, reason
    /// `pipe_name_taken`; a socket file nobody listens on is stale and replaced. Must be
    /// called inside a tokio runtime.
    pub fn bind(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            orlum_core::paths::ensure_private_dir(dir)?;
        }
        clear_stale(path)?;
        let std_listener = std::os::unix::net::UnixListener::bind(path).map_err(|e| {
            if e.kind() == io::ErrorKind::AddrInUse {
                taken(
                    path,
                    "another process created it while the daemon was starting",
                )
            } else {
                Error::internal(format!("cannot create the socket {}", path.display()))
                    .with_source(e)
            }
        })?;
        let created = (|| -> io::Result<(u64, u64)> {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
            std_listener.set_nonblocking(true)?;
            let meta = std::fs::symlink_metadata(path)?;
            Ok((meta.dev(), meta.ino()))
        })();
        let file_id = match created {
            Ok(id) => id,
            Err(e) => {
                remove_quietly(path);
                return Err(Error::internal(format!(
                    "cannot prepare the socket {}",
                    path.display()
                ))
                .with_source(e));
            }
        };
        let listener = match UnixListener::from_std(std_listener) {
            Ok(l) => l,
            Err(e) => {
                remove_quietly(path);
                return Err(Error::internal(format!(
                    "cannot listen on the socket {}",
                    path.display()
                ))
                .with_source(e));
            }
        };
        Ok(Self {
            listener,
            path: path.to_path_buf(),
            file_id,
            uid: orlum_core::paths::current_uid(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for SocketListener {
    fn drop(&mut self) {
        // Remove the file only if it is still ours: a later daemon may have replaced it.
        match std::fs::symlink_metadata(&self.path) {
            Ok(meta) if (meta.dev(), meta.ino()) == self.file_id => {
                if let Err(e) = std::fs::remove_file(&self.path) {
                    tracing::warn!(socket = %self.path.display(), error = %e, "cannot remove the socket");
                }
            }
            _ => {}
        }
    }
}

fn taken(path: &Path, why: &str) -> Error {
    Error::permission_denied(format!(
        "the socket {} is already taken: {why}",
        path.display()
    ))
    .with_reason(orlum_core::reason::PIPE_NAME_TAKEN)
    .with_hint("another process serves the Orlum socket; stop it and start the daemon again")
}

fn remove_quietly(path: &Path) {
    if let Err(e) = std::fs::remove_file(path) {
        tracing::debug!(socket = %path.display(), error = %e, "cannot remove the socket");
    }
}

/// Handle a file left at `path`: a live server is `pipe_name_taken`; a socket nobody listens
/// on is removed; anything that is not a socket is refused.
fn clear_stale(path: &Path) -> Result<()> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(
                Error::internal(format!("cannot inspect {}", path.display())).with_source(e),
            );
        }
    };
    if !meta.file_type().is_socket() {
        return Err(taken(path, "a file that is not a socket is in its place"));
    }
    match std::os::unix::net::UnixStream::connect(path) {
        Ok(_) => Err(taken(path, "a running server listens on it")),
        Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => {
            tracing::info!(socket = %path.display(), "removing a stale socket");
            std::fs::remove_file(path).map_err(|e| {
                Error::internal(format!("cannot remove the stale socket {}", path.display()))
                    .with_source(e)
            })
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::internal(format!(
            "cannot check whether the socket {} is in use",
            path.display()
        ))
        .with_source(e)),
    }
}

/// A socket client of the daemon's own user. `orlumd run` serves its one user only, so that
/// user is privileged (design D1); the bridge caller lookup is Windows-only.
struct UnixPeer;

impl Peer for UnixPeer {
    fn privilege(&self, _mode: HostMode, _request: &Request) -> CallerPrivilege {
        CallerPrivilege::ELEVATED
    }

    fn bridge_caller(&self) -> Option<BridgeCaller> {
        None
    }
}

/// Accept connections until `stop` becomes `true`. Connections from another user are closed
/// at once. On stop, every open connection is closed and the socket file removed before this
/// returns.
pub async fn accept_loop(
    listener: SocketListener,
    engine: Arc<Engine>,
    handler: Arc<dyn RequestHandler>,
    mut stop: watch::Receiver<bool>,
) {
    let limit = ConnectionLimit::new();
    let peer: Arc<dyn Peer> = Arc::new(UnixPeer);
    let mut conns = JoinSet::new();
    loop {
        if *stop.borrow() {
            break;
        }
        let accepted = tokio::select! {
            r = listener.listener.accept() => r,
            _ = stop.changed() => break,
            Some(_) = conns.join_next(), if !conns.is_empty() => continue,
        };
        let stream = match accepted {
            Ok((stream, _)) => stream,
            Err(e) => {
                tracing::debug!(error = %e, "socket accept failed");
                // Out of file descriptors and similar: do not spin.
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        match stream.peer_cred() {
            Ok(cred) if cred.uid() == listener.uid => {}
            Ok(cred) => {
                tracing::warn!(
                    uid = cred.uid(),
                    "connection refused: the client runs as another user"
                );
                continue;
            }
            Err(e) => {
                tracing::warn!(error = %e, "connection refused: cannot identify the client");
                continue;
            }
        }
        match limit.try_acquire() {
            Some(guard) => {
                conns.spawn(session::serve(
                    stream,
                    Arc::clone(&peer),
                    Arc::clone(&engine),
                    Arc::clone(&handler),
                    guard,
                ));
            }
            None => {
                tracing::warn!(
                    limit = session::MAX_CONNECTIONS,
                    "connection refused: too many clients"
                );
                conns.spawn(session::reject(stream));
            }
        }
    }
    drop(listener);
    let open = conns.len();
    conns.shutdown().await;
    tracing::debug!(
        connections = open,
        "accept loop stopped; connections closed"
    );
}

/// Whether a server listens on the socket at `path`.
pub fn socket_in_use(path: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(path).is_ok()
}

#[cfg(test)]
mod tests {
    use orlum_core::ErrorCode;

    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orlumd-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn stale_socket_is_replaced_and_live_one_refused() {
        let dir = temp_dir("stale");
        let path = dir.join("s.sock");

        // A socket file nobody listens on (std does not unlink on drop).
        drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
        assert!(path.exists());
        // A child process spawned by another test at the moment of the bind can inherit the
        // listener (macOS sets close-on-exec in a second step); wait until it is really gone.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while socket_in_use(&path) && std::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let first = SocketListener::bind(&path).unwrap();
        let meta = std::fs::metadata(&path).unwrap();
        assert_eq!(meta.mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);

        // A live server is not touched.
        let err = SocketListener::bind(&path).unwrap_err();
        assert_eq!(err.code(), ErrorCode::PermissionDenied);
        assert_eq!(err.reason(), Some(orlum_core::reason::PIPE_NAME_TAKEN));
        assert!(socket_in_use(&path));

        // Dropping the listener removes its socket.
        drop(first);
        assert!(!path.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn a_plain_file_is_not_removed() {
        let dir = temp_dir("plain");
        let path = dir.join("s.sock");
        std::fs::write(&path, b"keep").unwrap();
        let err = SocketListener::bind(&path).unwrap_err();
        assert_eq!(err.reason(), Some(orlum_core::reason::PIPE_NAME_TAKEN));
        assert_eq!(std::fs::read(&path).unwrap(), b"keep");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn drop_leaves_a_replaced_socket_alone() {
        let dir = temp_dir("replaced");
        let path = dir.join("s.sock");
        let first = SocketListener::bind(&path).unwrap();
        // Someone removes it and another listener takes the path.
        std::fs::remove_file(&path).unwrap();
        let _second = std::os::unix::net::UnixListener::bind(&path).unwrap();
        drop(first);
        assert!(path.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
