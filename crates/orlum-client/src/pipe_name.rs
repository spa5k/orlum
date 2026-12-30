// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Pipe-name derivation shared by the daemon and clients.

use orlum_core::{Error, Result};

/// Base pipe name used by the service and `orlumd run`.
pub const PIPE_BASE_NAME: &str = r"\\.\pipe\orlum";

/// Environment variable selecting a test instance.
pub const INSTANCE_ENV: &str = "ORLUM_INSTANCE";

/// `\\.\pipe\orlum`, or `\\.\pipe\orlum-<instance>` for a test instance.
pub fn pipe_name(instance: Option<&str>) -> String {
    match instance {
        Some(i) => format!("{PIPE_BASE_NAME}-{i}"),
        None => PIPE_BASE_NAME.to_owned(),
    }
}

/// Instance names must match `[a-z0-9-]{1,32}`.
pub fn validate_instance(instance: &str) -> Result<()> {
    let ok = (1..=32).contains(&instance.len())
        && instance
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if ok {
        Ok(())
    } else {
        Err(Error::usage(format!(
            "invalid instance name {instance:?}: must match [a-z0-9-]{{1,32}}"
        )))
    }
}

/// Read and validate `ORLUM_INSTANCE`. Unset or empty means no instance.
pub fn instance_from_env() -> Result<Option<String>> {
    match std::env::var(INSTANCE_ENV) {
        Ok(v) if v.is_empty() => Ok(None),
        Ok(v) => {
            validate_instance(&v)?;
            Ok(Some(v))
        }
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(_)) => {
            Err(Error::usage(format!("{INSTANCE_ENV} is not valid Unicode")))
        }
    }
}

/// Largest socket path a Unix `sockaddr_un` holds, including the terminating NUL.
#[cfg(target_os = "macos")]
pub const SUN_PATH_MAX: usize = 104;
/// Largest socket path a Unix `sockaddr_un` holds, including the terminating NUL.
#[cfg(all(unix, not(target_os = "macos")))]
pub const SUN_PATH_MAX: usize = 108;

/// File name of the daemon socket: `orlum.sock`, or `orlum-<instance>.sock`.
#[cfg(unix)]
pub fn socket_file_name(instance: Option<&str>) -> String {
    match instance {
        Some(i) => format!("orlum-{i}.sock"),
        None => "orlum.sock".to_owned(),
    }
}

/// Path of the daemon socket in `dir`, refused with `usage` when it does not fit `sun_path`.
#[cfg(unix)]
pub fn socket_path_in(dir: &std::path::Path, instance: Option<&str>) -> Result<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;

    let path = dir.join(socket_file_name(instance));
    let len = path.as_os_str().as_bytes().len();
    if len >= SUN_PATH_MAX {
        return Err(Error::usage(format!(
            "the socket path '{}' is {len} bytes, over the {} bytes a Unix socket path may have",
            path.display(),
            SUN_PATH_MAX - 1
        ))
        .with_hint("use a shorter instance name, or a home folder with a shorter path"));
    }
    Ok(path)
}

/// Path of the daemon socket (design D3): `orlum[-<instance>].sock` in
/// [`orlum_core::paths::runtime_dir`]. It never follows `ORLUM_HOME`.
#[cfg(unix)]
pub fn socket_path(instance: Option<&str>) -> Result<std::path::PathBuf> {
    socket_path_in(&orlum_core::paths::runtime_dir()?, instance)
}

/// Where the daemon listens: the pipe name on Windows (`\\.\pipe\orlum[-<instance>]`), the
/// socket path on Unix (see [`socket_path`]).
pub fn endpoint(instance: Option<&str>) -> Result<String> {
    #[cfg(unix)]
    {
        socket_path(instance)?
            .into_os_string()
            .into_string()
            .map_err(|p| {
                Error::internal(format!(
                    "the socket path '{}' is not valid Unicode",
                    std::path::Path::new(&p).display()
                ))
            })
    }
    #[cfg(not(unix))]
    {
        Ok(pipe_name(instance))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_names() {
        assert!(validate_instance("dev").is_ok());
        assert!(validate_instance("a-1").is_ok());
        assert!(validate_instance("").is_err());
        assert!(validate_instance("Dev").is_err());
        assert!(validate_instance(&"a".repeat(33)).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn endpoint_is_the_pipe_name() {
        assert_eq!(endpoint(Some("dev")).unwrap(), r"\\.\pipe\orlum-dev");
    }

    #[cfg(unix)]
    #[test]
    fn socket_file_names() {
        assert_eq!(socket_file_name(None), "orlum.sock");
        assert_eq!(socket_file_name(Some("dev")), "orlum-dev.sock");
    }

    #[cfg(unix)]
    #[test]
    fn socket_path_length_is_checked() {
        use std::path::Path;

        let ok = socket_path_in(Path::new("/tmp/o"), Some("dev")).unwrap();
        assert_eq!(ok, Path::new("/tmp/o/orlum-dev.sock"));

        // Exactly SUN_PATH_MAX - 1 bytes fits; one more does not.
        let name_len = "orlum.sock".len() + 1;
        let fits = format!("/{}", "d".repeat(SUN_PATH_MAX - 1 - name_len - 1));
        let p = socket_path_in(Path::new(&fits), None).unwrap();
        assert_eq!(p.as_os_str().len(), SUN_PATH_MAX - 1);
        let too_long = format!("{fits}d");
        let err = socket_path_in(Path::new(&too_long), None).unwrap_err();
        assert_eq!(err.code(), orlum_core::ErrorCode::Usage);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_endpoint_is_in_application_support() {
        let e = endpoint(Some("dev")).unwrap();
        assert!(
            e.ends_with("/Library/Application Support/Orlum/orlum-dev.sock"),
            "{e}"
        );
        // The longest instance name fits under a home folder such as `/Users/<8 letters>`.
        let home = std::path::Path::new("/Users/someuser/Library/Application Support/Orlum");
        assert!(socket_path_in(home, Some(&"a".repeat(32))).is_ok());
    }
}
