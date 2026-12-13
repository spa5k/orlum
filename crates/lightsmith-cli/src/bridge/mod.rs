// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! `lightsmith bridge ...`: the SDK bridge host (openspec change add-sdk-bridges).
//!
//! `bridge run` is the supervisor; it starts `bridge run --worker`, which holds the daemon
//! connection and runs every enabled bridge on its own thread (design D1). `bridge status`
//! and `bridge autostart` are ordinary commands.

mod autostart;
mod status;
mod supervisor;
mod worker;

use std::time::Duration;

use clap::{Args, Subcommand};
use lightsmith_core::{Error, Result};

use crate::output::Output;

/// Exit code of a host whose daemon is too old (`unsupported`).
pub const EXIT_TOO_OLD: i32 = 8;

#[derive(Debug, Args)]
pub struct BridgeArgs {
    #[command(subcommand)]
    pub command: BridgeCommand,
}

#[derive(Debug, Subcommand)]
pub enum BridgeCommand {
    /// Run the bridge host in this Windows session: it lets the Lightsmith service drive
    /// devices through vendor SDKs (iCUE, Chroma, G HUB, ...). Runs until stopped.
    Run(RunArgs),
    /// Show the bridge host and the state of every bridge and its devices.
    Status,
    /// Start the bridge host at every sign-in of the current user (no elevation needed).
    Autostart {
        #[command(subcommand)]
        action: AutostartAction,
    },
}

#[derive(Debug, Clone, Args)]
pub struct RunArgs {
    /// Allow running with an elevated (administrator) token. Only `sdk_mysticlight` needs it.
    #[arg(long)]
    pub allow_elevated: bool,
    /// Internal: run as the supervised worker process.
    #[arg(long, hide = true)]
    pub worker: bool,
    /// Internal: leave out a bridge that crashed or hung twice (repeatable).
    #[arg(long, hide = true, value_name = "BRIDGE")]
    pub without: Vec<String>,
}

#[derive(Debug, Clone, Copy, Subcommand)]
pub enum AutostartAction {
    /// Start the bridge host at every sign-in (writes one per-user Run value).
    Enable,
    /// Stop starting the bridge host at sign-in.
    Disable,
    /// Show whether autostart is enabled.
    Status,
}

/// Global options the bridge commands use.
pub struct Globals {
    pub standalone: bool,
    pub instance: Option<String>,
    pub timeout: Duration,
}

/// Run a `bridge` subcommand.
pub async fn run(args: BridgeArgs, g: Globals, out: &Output) -> Result<()> {
    if g.standalone {
        return Err(
            Error::usage("bridges need the Lightsmith service or `lightsmithd run`")
                .with_hint("Drop `--standalone`: bridges do not work with an in-process engine."),
        );
    }
    let instance = resolve_instance(g.instance)?;
    match args.command {
        BridgeCommand::Run(run) => {
            refuse_elevated(run.allow_elevated)?;
            if run.worker {
                worker::run(run, instance).await
            } else {
                supervisor::run(run, instance).await
            }
        }
        BridgeCommand::Status => status::run(instance, g.timeout, out).await,
        BridgeCommand::Autostart { action } => autostart::run(action, out),
    }
}

fn resolve_instance(flag: Option<String>) -> Result<Option<String>> {
    match flag {
        Some(i) => {
            lightsmith_client::pipe_name::validate_instance(&i)?;
            Ok(Some(i))
        }
        None => lightsmith_client::pipe_name::instance_from_env(),
    }
}

/// The host refuses an elevated token unless `--allow-elevated` is given (design D1).
fn refuse_elevated(allowed: bool) -> Result<()> {
    if !allowed && is_elevated() {
        return Err(Error::permission_denied(
            "the bridge host does not run elevated by default",
        )
        .with_hint("Start `lightsmith bridge run` from a normal (not administrator) terminal, or add `--allow-elevated` if you need `sdk_mysticlight`."));
    }
    Ok(())
}

#[cfg(windows)]
fn is_elevated() -> bool {
    lightsmith_drivers::sdk::host_os::is_elevated()
}

#[cfg(not(windows))]
fn is_elevated() -> bool {
    false
}

/// The error shown when the daemon does not know bridges.
pub fn too_old() -> Error {
    Error::unsupported("the Lightsmith service is older than this bridge host")
        .with_reason("bridge_daemon_too_old")
        .with_hint("Update the Lightsmith service (`lightsmithd install --force` from the same release as this `lightsmith.exe`).")
}
