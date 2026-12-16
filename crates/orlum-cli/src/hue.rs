// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `orlum hue discover|pair|list|forget` (openspec change add-smbus-gpu-hue-devices).
//!
//! Pairing needs a press on the bridge's round link button, so `hue pair` says so on stderr
//! and asks `hue.pair` again about once a second until the bridge accepts or `--wait` runs
//! out. The command never prompts and never reads stdin; with `--json`, stdout holds only
//! the envelope.

use std::time::{Duration, Instant};

use clap::{Args, Subcommand};
use orlum_client::Client;
use orlum_core::{Error, Result};
use orlum_proto::types::{
    HueBridge, HueDiscoverParams, HuePairParams, HuePairResult, find_hue_bridge,
    select_unpaired_hue_bridge,
};

use crate::output::Output;

/// How long `hue pair` waits between two attempts.
const RETRY_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Args)]
pub(crate) struct HueArgs {
    #[command(subcommand)]
    pub command: HueCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum HueCommand {
    /// Look for Philips Hue bridges on the local network.
    Discover,

    /// Pair with a Hue bridge. Each try needs a press on the bridge's round link button;
    /// with --wait the command keeps asking until the bridge accepts.
    Pair {
        /// Host name or IP address of the bridge (default: the only bridge found that is
        /// not paired yet).
        #[arg(long, value_name = "HOST")]
        host: Option<String>,
        /// Bridge id, as `hue list` and `hue discover` show it.
        #[arg(long, value_name = "ID")]
        bridge: Option<String>,
        /// Seconds to keep asking while the link button is not pressed (0: one attempt).
        #[arg(long, value_name = "SECONDS", default_value_t = 30)]
        wait: u64,
    },

    /// List the Hue bridges Orlum is paired with.
    List,

    /// Forget a paired Hue bridge: Orlum drops its key and needs a new pairing before
    /// it controls the bridge again.
    Forget {
        /// Bridge id, as `hue list` shows it.
        bridge_id: String,
        /// Confirm removing the stored pairing.
        #[arg(long)]
        yes: bool,
    },
}

/// Validate arguments before anything is contacted.
pub(crate) fn check(args: &HueArgs) -> Result<()> {
    match &args.command {
        HueCommand::Pair { host, bridge, .. } => {
            for (flag, value) in [("host", host), ("bridge", bridge)] {
                if value.as_deref().is_some_and(|v| v.trim().is_empty()) {
                    return Err(Error::usage(format!("--{flag} cannot be empty")).with_hint(
                        "Give the bridge's address (`--host <host>`) or its id (`--bridge <id>`), or neither to pair the only bridge that is not paired yet.",
                    ));
                }
            }
            Ok(())
        }
        HueCommand::Forget { bridge_id, yes } => {
            if bridge_id.trim().is_empty() {
                return Err(Error::usage("the bridge id cannot be empty")
                    .with_hint("Run `orlum hue list` to see the paired bridges."));
            }
            if !yes {
                return Err(Error::invalid_params("refusing to forget a Hue bridge without --yes")
                    .with_reason(orlum_core::reason::CONSENT_REQUIRED)
                    .with_hint(
                        "Re-run with --yes. Orlum then needs a new pairing (`orlum hue pair`) before it controls this bridge again.",
                    ));
            }
            Ok(())
        }
        HueCommand::Discover | HueCommand::List => Ok(()),
    }
}

/// Run a `hue` subcommand against an open session.
pub(crate) async fn run(args: HueArgs, client: &Client, out: &Output) -> Result<()> {
    match args.command {
        HueCommand::Discover => {
            let found = client.hue_discover(HueDiscoverParams::default()).await?;
            out.emit(&found, &[], || {
                render_bridges(&found.bridges, "No Hue bridges found on the local network.");
            });
            Ok(())
        }
        HueCommand::Pair { host, bridge, wait } => pair(client, host, bridge, wait, out).await,
        HueCommand::List => {
            let paired = client.hue_list().await?;
            out.emit(&paired, &[], || {
                render_bridges(
                    &paired.bridges,
                    "No paired Hue bridges. Run `orlum hue pair` to pair one.",
                );
            });
            Ok(())
        }
        HueCommand::Forget { bridge_id, .. } => {
            let result = client.hue_forget(&bridge_id).await?;
            out.emit(&result, &[], || {
                println!("Forgot Hue bridge {}.", result.bridge_id);
            });
            Ok(())
        }
    }
}

/// `hue pair`: one `hue.pair` request, or with `--wait N` one about every second while the
/// bridge reports that its link button was not pressed.
async fn pair(
    client: &Client,
    host: Option<String>,
    bridge: Option<String>,
    wait: u64,
    out: &Output,
) -> Result<()> {
    let mut params = HuePairParams {
        host,
        bridge_id: bridge,
    };
    if wait == 0 {
        let result = client.hue_pair(params).await?;
        emit_pair(&result, out);
        return Ok(());
    }

    // Without an address, every attempt would start with a new discovery. Name the bridge
    // once, the same way the daemon would, so each retry is one short request.
    if params.host.is_none() {
        let found = client.hue_discover(HueDiscoverParams::default()).await?;
        let target = match params.bridge_id.as_deref() {
            Some(id) => find_hue_bridge(&found.bridges, id)?,
            None => select_unpaired_hue_bridge(&found.bridges)?,
        };
        params.host = Some(target.host.clone());
    }
    out.note("Press the round button on the Hue bridge now...");

    // One attempt when the command starts and then about once a second, for the whole wait:
    // when the next regular attempt would fall past its end, one last attempt is made right
    // at the end. `None` (a wait too long for the clock) means never to give up.
    let started = Instant::now();
    let deadline = started.checked_add(Duration::from_secs(wait));
    let mut last_try = false;
    loop {
        let began = Instant::now();
        match client.hue_pair(params.clone()).await {
            Ok(result) => {
                emit_pair(&result, out);
                return Ok(());
            }
            // Every other failure (no bridge, ambiguity, a daemon that cannot be reached)
            // ends the command at once.
            Err(e) if e.reason() == Some(orlum_core::reason::LINK_BUTTON_NOT_PRESSED) => {
                let next = began.checked_add(RETRY_INTERVAL).unwrap_or(began);
                let wake = match deadline {
                    Some(d) if next < d => next,
                    Some(d) if !last_try => {
                        last_try = true;
                        d
                    }
                    Some(_) => return Err(gave_up(e, wait)),
                    None => next,
                };
                tokio::time::sleep_until(tokio::time::Instant::from_std(wake)).await;
            }
            Err(e) => return Err(e),
        }
    }
}

/// The link button was not pressed in time: keep the bridge's error and say how long we
/// waited.
fn gave_up(e: Error, wait: u64) -> Error {
    let mut hint = format!("Waited {wait} s for the link button.");
    if let Some(own) = e.hint() {
        hint = format!("{own} {hint}");
    }
    Error::new(e.code(), e.message())
        .with_reason(
            e.reason()
                .unwrap_or(orlum_core::reason::LINK_BUTTON_NOT_PRESSED),
        )
        .with_hint(hint)
}

/// The `hue.pair` result: the envelope in `--json` mode, or one line plus its warnings.
fn emit_pair(result: &HuePairResult, out: &Output) {
    out.emit(result, &result.warnings, || {
        let b = &result.bridge;
        match &b.name {
            Some(name) => println!(
                "Paired with Hue bridge '{name}' ({}) at {}.",
                b.bridge_id, b.host
            ),
            None => println!("Paired with Hue bridge {} at {}.", b.bridge_id, b.host),
        }
    });
}

/// `BRIDGE ID  HOST  MODEL  PAIRED  NAME`, or `empty` when there is no bridge.
fn render_bridges(bridges: &[HueBridge], empty: &str) {
    if bridges.is_empty() {
        println!("{empty}");
        return;
    }
    let host_w = bridges
        .iter()
        .map(|b| b.host.chars().count())
        .max()
        .unwrap_or(0)
        .max(4);
    let model_w = bridges
        .iter()
        .map(|b| b.model.as_deref().map_or(1, |m| m.chars().count()))
        .max()
        .unwrap_or(0)
        .max(5);
    println!(
        "{:<16}  {:<host_w$}  {:<model_w$}  {:<6}  NAME",
        "BRIDGE ID", "HOST", "MODEL", "PAIRED"
    );
    for b in bridges {
        println!(
            "{:<16}  {:<host_w$}  {:<model_w$}  {:<6}  {}",
            b.bridge_id,
            b.host,
            b.model.as_deref().unwrap_or("-"),
            if b.paired { "yes" } else { "no" },
            b.name.as_deref().unwrap_or("-")
        );
    }
}
