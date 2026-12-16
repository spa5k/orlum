// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared error model and stable wire error codes.

use std::convert::Infallible;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Stable error codes shared across IPC, CLI exit codes, and MCP tool responses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidParams,
    Usage,
    NotFound,
    DaemonUnavailable,
    PermissionDenied,
    DeviceIo,
    OwnershipConflict,
    Unsupported,
    AlreadyExists,
    RateLimited,
    #[serde(other)]
    Internal,
}

impl ErrorCode {
    /// All stable contract error codes.
    pub const ALL: &'static [Self] = &[
        Self::InvalidParams,
        Self::Usage,
        Self::NotFound,
        Self::DaemonUnavailable,
        Self::PermissionDenied,
        Self::DeviceIo,
        Self::OwnershipConflict,
        Self::Unsupported,
        Self::AlreadyExists,
        Self::RateLimited,
        Self::Internal,
    ];

    /// Stable snake_case wire name for this error code.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidParams => "invalid_params",
            Self::Usage => "usage",
            Self::NotFound => "not_found",
            Self::DaemonUnavailable => "daemon_unavailable",
            Self::PermissionDenied => "permission_denied",
            Self::DeviceIo => "device_io",
            Self::OwnershipConflict => "ownership_conflict",
            Self::Unsupported => "unsupported",
            Self::AlreadyExists => "already_exists",
            Self::RateLimited => "rate_limited",
            Self::Internal => "internal",
        }
    }

    /// CLI exit code mapped by the shared contract.
    pub const fn exit_code(self) -> i32 {
        match self {
            Self::Internal => 1,
            Self::InvalidParams | Self::Usage => 2,
            Self::NotFound => 3,
            Self::DaemonUnavailable => 4,
            Self::PermissionDenied => 5,
            Self::DeviceIo => 6,
            Self::OwnershipConflict => 7,
            Self::Unsupported => 8,
            Self::AlreadyExists => 9,
            Self::RateLimited => 10,
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ErrorCode {
    type Err = Infallible;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let code = match s {
            "invalid_params" => Self::InvalidParams,
            "usage" => Self::Usage,
            "not_found" => Self::NotFound,
            "daemon_unavailable" => Self::DaemonUnavailable,
            "permission_denied" => Self::PermissionDenied,
            "device_io" => Self::DeviceIo,
            "ownership_conflict" => Self::OwnershipConflict,
            "unsupported" => Self::Unsupported,
            "already_exists" => Self::AlreadyExists,
            "rate_limited" => Self::RateLimited,
            "internal" => Self::Internal,
            _ => Self::Internal,
        };
        Ok(code)
    }
}

/// Core error type returned by Orlum library crates.
///
/// `Display` is the message followed by the attached cause, if any (`message: cause`), so a
/// cause attached with [`Error::with_source`] reads the same as one formatted into the message
/// and still shows in logs (`error = %e`), on the wire and in `--json`. [`Error::message`] is
/// the message alone.
#[derive(Debug, thiserror::Error)]
#[error("{message}{}", Cause(.source.as_deref()))]
pub struct Error {
    code: ErrorCode,
    message: String,
    hint: Option<String>,
    reason: Option<String>,
    #[source]
    source: Option<Box<dyn std::error::Error + Send + Sync + 'static>>,
}

impl Error {
    /// Construct an error with an explicit code and human-readable message.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            hint: None,
            reason: None,
            source: None,
        }
    }

    pub fn invalid_params(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidParams, message)
    }

    pub fn usage(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Usage, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    pub fn daemon_unavailable(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::DaemonUnavailable, message)
    }

    pub fn permission_denied(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::PermissionDenied, message)
    }

    pub fn device_io(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::DeviceIo, message)
    }

    pub fn ownership_conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::OwnershipConflict, message)
    }

    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Unsupported, message)
    }

    pub fn already_exists(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::AlreadyExists, message)
    }

    pub fn rate_limited(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::RateLimited, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }

    /// Attach a human-readable recovery hint.
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Attach a machine-readable reason tag (e.g. `untrusted_server`, `timeout`).
    pub fn with_reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// Attach the underlying cause instead of formatting it into the message: write
    /// `Error::device_io("writing the frame").with_source(e)`, not
    /// `Error::device_io(format!("writing the frame: {e}"))`. `Display` appends it.
    pub fn with_source(mut self, source: impl std::error::Error + Send + Sync + 'static) -> Self {
        self.source = Some(Box::new(source));
        self
    }

    pub fn code(&self) -> ErrorCode {
        self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn hint(&self) -> Option<&str> {
        self.hint.as_deref()
    }

    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    pub fn exit_code(&self) -> i32 {
        self.code.exit_code()
    }
}

/// Formats an attached cause as `: <cause>` after the message.
struct Cause<'a>(Option<&'a (dyn std::error::Error + Send + Sync + 'static)>);

impl fmt::Display for Cause<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(source) => write!(f, ": {source}"),
            None => Ok(()),
        }
    }
}

/// Convenience result alias using [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_appends_the_cause_and_message_stays_short() {
        let io = std::io::Error::new(std::io::ErrorKind::NotFound, "no such file");
        let e = Error::internal("failed to read 'x'").with_source(io);
        assert_eq!(e.message(), "failed to read 'x'");
        assert_eq!(e.to_string(), "failed to read 'x': no such file");
        assert!(std::error::Error::source(&e).is_some());
    }

    #[test]
    fn display_without_a_cause_is_the_message() {
        assert_eq!(Error::not_found("gone").to_string(), "gone");
    }

    #[test]
    fn a_wrapped_orlum_error_shows_its_own_cause_once() {
        let inner =
            Error::device_io("write failed").with_source(std::io::Error::other("pipe closed"));
        let outer = Error::internal("saving state").with_source(inner);
        assert_eq!(outer.to_string(), "saving state: write failed: pipe closed");
    }
}
