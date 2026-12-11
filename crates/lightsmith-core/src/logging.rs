// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared `tracing` logging initialization (stderr-only console and daily rolling files).

use std::path::PathBuf;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::prelude::*;
use tracing_subscriber::{EnvFilter, fmt};

use crate::error::{Error, Result};

/// Configuration for [`init`].
#[derive(Debug, Clone)]
pub struct LogOptions {
    /// Application prefix for rolling log files (e.g. `"lightsmithd"` or `"lightsmith"`).
    pub app: &'static str,
    /// Enable human-readable logging to `stderr` (never `stdout`).
    pub console: bool,
    /// Enable daily rolling log files (keeping 7 files) under `logs_dir`.
    pub file: bool,
    /// Directory where rolling log files are written when `file` is `true`.
    pub logs_dir: Option<PathBuf>,
    /// Explicit filter directive overriding `LIGHTSMITH_LOG` (defaults to `"info"`).
    pub level: Option<String>,
}

/// Guard keeping the background file-logging worker alive. Drop only at process exit.
#[derive(Debug)]
pub struct LogGuard {
    _file_guard: Option<WorkerGuard>,
}

/// Initialize the global `tracing` subscriber according to `options`.
///
/// Console output always writes to `stderr` so `stdout` remains clean for CLI JSON and MCP stdio.
/// If `LIGHTSMITH_LOG` (or `options.level`) contains an unparsable directive, falls back to `info`
/// and emits a single warning naming the invalid directive.
pub fn init(options: LogOptions) -> Result<LogGuard> {
    let raw_filter = options
        .level
        .clone()
        .or_else(|| std::env::var("LIGHTSMITH_LOG").ok())
        .filter(|s| !s.trim().is_empty());

    let (env_filter, bad_directive) = match raw_filter {
        Some(ref directive) => match EnvFilter::try_new(directive) {
            Ok(filter) => (filter, None),
            Err(err) => (
                EnvFilter::new("info"),
                Some((directive.clone(), err.to_string())),
            ),
        },
        None => (EnvFilter::new("info"), None),
    };

    let console_layer = options
        .console
        .then(|| fmt::layer().with_writer(std::io::stderr).with_target(true));

    let (file_layer, file_guard) = if options.file {
        let logs_dir = options.logs_dir.as_ref().ok_or_else(|| {
            Error::invalid_params("logs_dir must be provided when file logging is enabled")
        })?;
        std::fs::create_dir_all(logs_dir).map_err(|err| {
            Error::internal(format!(
                "failed to create logs directory '{}': {err}",
                logs_dir.display()
            ))
            .with_source(err)
        })?;

        let appender = RollingFileAppender::builder()
            .rotation(Rotation::DAILY)
            .filename_prefix(options.app)
            .filename_suffix("log")
            .max_log_files(7)
            .build(logs_dir)
            .map_err(|err| {
                Error::internal(format!(
                    "failed to initialize rolling log appender in '{}': {err}",
                    logs_dir.display()
                ))
                .with_source(err)
            })?;
        let (non_blocking, guard) = tracing_appender::non_blocking(appender);
        let layer = fmt::layer()
            .with_writer(non_blocking)
            .with_ansi(false)
            .with_target(true);
        (Some(layer), Some(guard))
    } else {
        (None, None)
    };

    tracing_subscriber::registry()
        .with(env_filter)
        .with(console_layer)
        .with(file_layer)
        .try_init()
        .map_err(|err| {
            Error::internal(format!("failed to install tracing subscriber: {err}")).with_source(err)
        })?;

    if let Some((directive, err)) = bad_directive {
        tracing::warn!(
            directive = %directive,
            error = %err,
            "invalid LIGHTSMITH_LOG directive; falling back to info"
        );
    }

    Ok(LogGuard {
        _file_guard: file_guard,
    })
}
