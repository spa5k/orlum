// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The `orlum` command-line binary.
#![forbid(unsafe_code)]

mod bridge;
mod cli;
mod commands;
mod dev;
mod dev_catalog;
mod dev_pack;
mod driver;
mod hue;
mod output;
mod pack;
mod profile;
mod prop;
mod skill;
mod standalone;
mod support;
mod update;
mod zone;

use std::process::ExitCode;

use clap::Parser;
use clap::error::ErrorKind;
use orlum_core::Error;
use orlum_core::logging::{self, LogOptions};

use crate::cli::Cli;
use crate::output::Output;

fn main() -> ExitCode {
    // Only binaries initialize logging; the CLI logs to stderr, and only on request.
    init_logging();

    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => return argument_error(err),
    };

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to build the tokio runtime");
    let out = Output::new(cli.json);
    match runtime.block_on(commands::run(cli, &out)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            out.error(&err);
            exit_code(err.exit_code())
        }
    }
}

fn exit_code(code: i32) -> ExitCode {
    // Contract exit codes are 0-10.
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

/// `ORLUM_LOG` opts into `tracing` logs on stderr (stdout stays reserved for output).
fn init_logging() {
    let requested = std::env::var("ORLUM_LOG").is_ok_and(|v| !v.trim().is_empty());
    if requested {
        let _ = logging::init(LogOptions {
            app: "orlum",
            console: true,
            file: false,
            logs_dir: None,
            level: None,
        });
    }
}

/// Turn a clap error into exit 2 (`usage`), with the JSON envelope when `--json` was given.
/// `--help` and `--version` print to stdout and exit 0.
fn argument_error(err: clap::Error) -> ExitCode {
    if matches!(
        err.kind(),
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
    ) {
        let _ = err.print();
        return ExitCode::SUCCESS;
    }
    let json = std::env::args_os()
        .take_while(|arg| arg != "--")
        .any(|arg| arg == "--json");
    if json {
        Output::new(true).error(&usage_error(&err));
    } else {
        let _ = err.print();
    }
    ExitCode::from(2)
}

/// Condense clap's rendered error into one `usage` message plus a hint.
fn usage_error(err: &clap::Error) -> Error {
    // `orlum fix` without a subcommand: clap renders the help instead of an error.
    if err.kind() == ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand {
        return Error::usage("a subcommand is missing")
            .with_hint("Run the command with `--help` to list its subcommands.");
    }
    let plain = strip_ansi(&err.render().to_string());
    let mut message = String::new();
    let mut tips: Vec<String> = Vec::new();
    for line in plain.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("Usage:") {
            break;
        }
        let Some(text) = line.strip_prefix("error:").map(str::trim) else {
            // Continuation lines, for example the list of missing arguments.
            if !message.is_empty() {
                if message.ends_with(':') {
                    message.pop();
                    message.push(' ');
                    message.push_str(line);
                } else if let Some(list) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']'))
                {
                    message.push_str(" (");
                    message.push_str(list);
                    message.push(')');
                } else {
                    message.push_str("; ");
                    message.push_str(line);
                }
            }
            continue;
        };
        text.clone_into(&mut message);
    }
    for line in plain.lines().map(str::trim) {
        if let Some(tip) = line.strip_prefix("tip:") {
            tips.push(tip.trim().to_owned());
        }
    }
    if message.is_empty() {
        "invalid command-line arguments".clone_into(&mut message);
    }
    let mut hint = String::from("Run `orlum --help` for usage.");
    if !tips.is_empty() {
        hint = format!("{} {hint}", tips.join(" "));
    }
    Error::usage(message).with_hint(hint)
}

/// Remove ANSI SGR escape sequences (`ESC [ ... m`) from `text`.
fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
            continue;
        }
        // Skip `[`, the parameters, and the final byte.
        if chars.next() == Some('[') {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        }
    }
    out
}
