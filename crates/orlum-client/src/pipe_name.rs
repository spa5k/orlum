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
