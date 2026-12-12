// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! `lightsmith zone ...` (openspec change add-zone-resize-cli, design D6).

use clap::{Args, Subcommand};
use lightsmith_client::Client;
use lightsmith_core::{DeviceId, Error, Result, parse_selectors};
use lightsmith_proto::types::{
    DevicesListParams, Request, ResizeZoneParams, ResizeZoneResult, ZoneCountSource,
};

use crate::output::Output;

#[derive(Debug, Args)]
pub struct ZoneArgs {
    #[command(subcommand)]
    pub command: ZoneCommand,
}

#[derive(Debug, Subcommand)]
pub enum ZoneCommand {
    /// Set how many lights are on an addressable (ARGB) zone, or return it to the driver
    /// default. Saved to config.toml; needs an elevated terminal when Lightsmith runs as a
    /// service.
    Resize {
        /// Device id, or a selector that matches exactly one device (e.g. `kind:motherboard`).
        device: String,
        /// Zone name, case-insensitive (e.g. "JARGB 1").
        zone: String,
        /// Number of lights on the zone.
        #[arg(required_unless_present = "default", conflicts_with = "default")]
        count: Option<u32>,
        /// Remove the saved count and use the driver default.
        #[arg(long)]
        default: bool,
    },
}

/// Validate arguments before connecting.
pub fn check(args: &ZoneArgs) -> Result<()> {
    match &args.command {
        ZoneCommand::Resize { device, zone, .. } => {
            parse_selectors(device)?;
            if zone.trim().is_empty() {
                return Err(Error::usage("the zone name cannot be empty")
                    .with_hint("Run `lightsmith info <device>` to list its zones."));
            }
            Ok(())
        }
    }
}

/// Run a `zone` subcommand against an open session.
pub async fn run(args: ZoneArgs, client: &Client, out: &Output) -> Result<()> {
    match args.command {
        ZoneCommand::Resize {
            device,
            zone,
            count,
            default,
        } => {
            let id = resolve_device(client, &device).await?;
            let result: ResizeZoneResult = client
                .call(Request::DevicesResizeZone(ResizeZoneParams {
                    id,
                    zone,
                    led_count: if default { None } else { count },
                    default,
                }))
                .await?;
            let warnings = result.warnings.clone();
            out.emit(&result, &warnings, || render_resize(&result));
            Ok(())
        }
    }
}

/// Resolve `<device>` to exactly one device id: an exact id, or a selector with one match.
async fn resolve_device(client: &Client, device: &str) -> Result<DeviceId> {
    let list = client
        .devices_list(DevicesListParams {
            selector: Some(device.to_owned()),
            wait_scan: Some(true),
        })
        .await?;
    match list.devices.as_slice() {
        [one] => Ok(one.id.clone()),
        [] => Err(Error::not_found(format!("no device matches '{device}'"))
            .with_hint("Run `lightsmith devices` to list device ids.")),
        many => {
            let ids: Vec<String> = many.iter().map(|d| d.id.to_string()).collect();
            Err(Error::invalid_params(format!(
                "'{device}' matches {} devices; a resize targets exactly one",
                many.len()
            ))
            .with_hint(format!("Use one of these ids: {}.", ids.join(", "))))
        }
    }
}

/// `JARGB 1: 60 -> 30 lights (saved)`.
fn render_resize(r: &ResizeZoneResult) {
    let how = match r.source {
        ZoneCountSource::Config => "saved",
        ZoneCountSource::Default => "driver default",
    };
    println!(
        "{}: {} -> {} lights ({how})",
        r.zone, r.previous, r.led_count
    );
}
