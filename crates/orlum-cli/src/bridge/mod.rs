// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `orlum bridge ...`: the SDK bridge host (openspec change add-sdk-bridges).
//!
//! `bridge run` is the supervisor; it starts `bridge run --worker`, which holds the daemon
//! connection and runs every enabled bridge on its own thread (design D1). `bridge status`
//! and `bridge autostart` are ordinary commands.

// The Run value, the watchdog and the launcher exist for the Windows bridge host; elsewhere only
// their unit tests use them.
#[cfg_attr(
    not(windows),
    expect(
        dead_code,
        reason = "autostart is a Windows feature; off Windows only tests use parts of it"
    )
)]
mod autostart;
mod status;
#[cfg_attr(
    all(not(windows), not(test)),
    expect(
        dead_code,
        reason = "the bridge host runs on Windows only; off Windows only tests use it"
    )
)]
mod supervisor;
mod worker;

use std::time::Duration;

use clap::{Args, Subcommand};
use orlum_core::{Error, Result};

use crate::output::Output;

/// Exit code of a host whose daemon is too old (`unsupported`).
pub(crate) const EXIT_TOO_OLD: i32 = 8;

#[derive(Debug, Args)]
pub(crate) struct BridgeArgs {
    #[command(subcommand)]
    pub command: BridgeCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum BridgeCommand {
    /// Run the bridge host in this Windows session: it lets the Orlum service drive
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
pub(crate) struct RunArgs {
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
pub(crate) enum AutostartAction {
    /// Start the bridge host at every sign-in (writes one per-user Run value).
    Enable,
    /// Stop starting the bridge host at sign-in.
    Disable,
    /// Show whether autostart is enabled.
    Status,
}

/// Global options the bridge commands use.
pub(crate) struct Globals {
    pub standalone: bool,
    pub instance: Option<String>,
    pub timeout: Duration,
}

/// Run a `bridge` subcommand.
pub(crate) async fn run(args: BridgeArgs, g: Globals, out: &Output) -> Result<()> {
    if g.standalone {
        return Err(
            Error::usage("bridges need the Orlum service or `orlumd run`")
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
            orlum_client::pipe_name::validate_instance(&i)?;
            Ok(Some(i))
        }
        None => orlum_client::pipe_name::instance_from_env(),
    }
}

/// The host refuses an elevated token unless `--allow-elevated` is given (design D1).
fn refuse_elevated(allowed: bool) -> Result<()> {
    if !allowed && is_elevated() {
        return Err(Error::permission_denied(
            "the bridge host does not run elevated by default",
        )
        .with_hint("Start `orlum bridge run` from a normal (not administrator) terminal, or add `--allow-elevated` if you need `sdk_mysticlight`."));
    }
    Ok(())
}

#[cfg(windows)]
fn is_elevated() -> bool {
    orlum_drivers::sdk::host_os::is_elevated()
}

#[cfg(not(windows))]
fn is_elevated() -> bool {
    false
}

/// The error shown when the daemon does not know bridges.
pub(crate) fn too_old() -> Error {
    Error::unsupported("the Orlum service is older than this bridge host")
        .with_reason(orlum_core::reason::BRIDGE_DAEMON_TOO_OLD)
        .with_hint("Update the Orlum service (`orlumd install --force` from the same release as this `orlum.exe`).")
}
