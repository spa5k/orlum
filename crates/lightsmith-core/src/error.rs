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

/// Core error type returned by Lightsmith library crates.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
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

    /// Attach an underlying cause.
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

/// Convenience result alias using [`Error`].
pub type Result<T> = std::result::Result<T, Error>;
