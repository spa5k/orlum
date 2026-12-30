// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Unix socket backend (design D3, D5): connect to the daemon socket and check, before any
//! byte is sent, that the process serving it runs as this user or as root.

use std::io;
use std::path::Path;
use std::time::Duration;

use orlum_core::{Error, Result};
use tokio::net::UnixStream;

/// Connect to the daemon socket of `instance` and verify the server's user.
pub(crate) async fn open(instance: Option<&str>, connect_timeout: Duration) -> Result<UnixStream> {
    let path = crate::pipe_name::socket_path(instance)?;
    let stream = match tokio::time::timeout(connect_timeout, UnixStream::connect(&path)).await {
        Ok(Ok(stream)) => stream,
        Ok(Err(e)) => return Err(connect_error(&path, instance, e)),
        Err(_) => {
            return Err(Error::daemon_unavailable(format!(
                "the daemon socket {} did not accept the connection within {} ms",
                path.display(),
                connect_timeout.as_millis()
            ))
            .with_reason(orlum_core::reason::BUSY)
            .with_hint("the daemon is overloaded; retry in a moment"));
        }
    };
    verify_server(&stream, &path)?;
    Ok(stream)
}

/// Map a failed `connect` to the contract error.
fn connect_error(path: &Path, instance: Option<&str>, e: io::Error) -> Error {
    match e.kind() {
        io::ErrorKind::NotFound => Error::daemon_unavailable(format!(
            "the Orlum daemon is not running (no socket {})",
            path.display()
        ))
        .with_hint(unavailable_hint(instance)),
        io::ErrorKind::ConnectionRefused => Error::daemon_unavailable(format!(
            "the Orlum daemon is not running (nothing listens on {})",
            path.display()
        ))
        .with_hint(unavailable_hint(instance)),
        io::ErrorKind::PermissionDenied => Error::permission_denied(format!(
            "access to the daemon socket {} was denied",
            path.display()
        ))
        .with_hint("the socket belongs to another user; start your own daemon with `orlumd run`")
        .with_source(e),
        _ => Error::daemon_unavailable(format!(
            "cannot connect to the daemon socket {}",
            path.display()
        ))
        .with_hint(unavailable_hint(instance))
        .with_source(e),
    }
}

/// How to start a daemon that is not running.
fn unavailable_hint(instance: Option<&str>) -> String {
    if let Some(i) = instance {
        return format!("start it with `orlumd run --instance {i}`");
    }
    if cfg!(target_os = "macos") {
        "run `orlumd install` to start Orlum now and at every login (`orlumd start` if it is already installed), or `orlumd run` to run it in a terminal".to_owned()
    } else {
        "start it with `orlumd run`".to_owned()
    }
}

/// The server must run as the client's own user or as root (design D5). Fails with
/// `permission_denied`, reason `untrusted_server`, also when the check cannot be completed.
fn verify_server(stream: &UnixStream, path: &Path) -> Result<()> {
    let cred = stream.peer_cred().map_err(|e| {
        untrusted(format!(
            "cannot identify the process serving {}: {e}",
            path.display()
        ))
    })?;
    check_server_uid(cred.uid(), orlum_core::paths::current_uid(), path)
}

/// The trust rule on its own: the server's uid is `me` or 0.
pub(crate) fn check_server_uid(server: u32, me: u32, path: &Path) -> Result<()> {
    if server == me || server == 0 {
        return Ok(());
    }
    Err(untrusted(format!(
        "the process serving {} runs as uid {server}, which is neither root nor the current user (uid {me})",
        path.display()
    ))
    .with_hint("another program is impersonating the Orlum daemon; stop it and start Orlum again"))
}

fn untrusted(message: impl Into<String>) -> Error {
    Error::permission_denied(message).with_reason(orlum_core::reason::UNTRUSTED_SERVER)
}

#[cfg(test)]
mod tests {
    use orlum_core::ErrorCode;

    use super::*;

    #[test]
    fn own_user_and_root_are_trusted() {
        let p = Path::new("/tmp/x.sock");
        assert!(check_server_uid(501, 501, p).is_ok());
        assert!(check_server_uid(0, 501, p).is_ok());
        let e = check_server_uid(502, 501, p).unwrap_err();
        assert_eq!(e.code(), ErrorCode::PermissionDenied);
        assert_eq!(e.reason(), Some(orlum_core::reason::UNTRUSTED_SERVER));
    }

    #[test]
    fn connect_errors_map_to_the_contract() {
        let p = Path::new("/tmp/x.sock");
        let e = connect_error(p, None, io::Error::from(io::ErrorKind::NotFound));
        assert_eq!(e.code(), ErrorCode::DaemonUnavailable);
        let hint = e.hint().unwrap_or_default();
        if cfg!(target_os = "macos") {
            assert!(
                hint.contains("orlumd install") && hint.contains("orlumd run"),
                "{hint}"
            );
        }
        let e = connect_error(
            p,
            Some("dev"),
            io::Error::from(io::ErrorKind::ConnectionRefused),
        );
        assert_eq!(e.code(), ErrorCode::DaemonUnavailable);
        assert!(
            e.hint()
                .unwrap_or_default()
                .contains("orlumd run --instance dev")
        );
        let e = connect_error(p, None, io::Error::from(io::ErrorKind::PermissionDenied));
        assert_eq!(e.code(), ErrorCode::PermissionDenied);
    }

    #[tokio::test]
    async fn a_listener_of_this_user_is_trusted() {
        let dir = std::env::temp_dir().join(format!("orlum-trust-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.sock");
        std::fs::remove_file(&path).ok();
        let listener = tokio::net::UnixListener::bind(&path).unwrap();
        let client = UnixStream::connect(&path).await.unwrap();
        let (_server, _) = listener.accept().await.unwrap();
        verify_server(&client, &path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
