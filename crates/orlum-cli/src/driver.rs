// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `orlum driver list|enable|disable` (openspec change add-runtime-device-packs, design D1).

use clap::{Args, Subcommand};
use orlum_client::Client;
use orlum_core::{Error, Result};
use orlum_proto::types::{
    DriverDevice, DriverEntry, DriverStability, DriversListParams, DriversListResult,
    DriversSetParams, DriversSetResult, Request,
};

use crate::output::Output;

#[derive(Debug, Args)]
pub(crate) struct DriverArgs {
    #[command(subcommand)]
    pub command: DriverCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum DriverCommand {
    /// List the drivers of your connected devices, and whether each one is on.
    List {
        /// Every driver Orlum has, also those without a connected device.
        #[arg(long)]
        all: bool,
    },

    /// Switch a driver on, without a restart. All drivers are on unless you switched them off;
    /// a driver you name here also comes first for a device that several drivers know. Needs an
    /// elevated terminal when Orlum runs as a service.
    Enable {
        /// Driver name, as `orlum driver list` shows it.
        name: String,
    },

    /// Switch a driver off, without a restart. Its devices are released. Needs an elevated
    /// terminal when Orlum runs as a service.
    Disable {
        /// Driver name, as `orlum driver list` shows it.
        name: String,
    },
}

/// Validate arguments before connecting.
pub(crate) fn check(args: &DriverArgs) -> Result<()> {
    match &args.command {
        DriverCommand::Enable { name } | DriverCommand::Disable { name }
            if name.trim().is_empty() =>
        {
            Err(Error::usage("the driver name cannot be empty")
                .with_hint("Run `orlum driver list` for the names."))
        }
        _ => Ok(()),
    }
}

/// Run a `driver` subcommand against an open session.
pub(crate) async fn run(args: DriverArgs, client: &Client, out: &Output) -> Result<()> {
    let (name, enabled) = match args.command {
        DriverCommand::List { all } => return list(client, all, out).await,
        DriverCommand::Enable { name } => (name, true),
        DriverCommand::Disable { name } => (name, false),
    };
    let result: DriversSetResult = client
        .call(Request::DriversSet(DriversSetParams { name, enabled }))
        .await?;
    let warnings = result.warnings.clone();
    out.emit(&result, &warnings, || render_set(&result));
    Ok(())
}

async fn list(client: &Client, all: bool, out: &Output) -> Result<()> {
    // The first scan decides which drivers have a device.
    client
        .devices_list(orlum_proto::types::DevicesListParams {
            selector: None,
            wait_scan: Some(true),
        })
        .await?;
    let mut result: DriversListResult = client
        .call(Request::DriversList(DriversListParams {}))
        .await?;
    if !all {
        result.drivers.retain(|d| !d.devices.is_empty());
    }
    out.emit(&result, &[], || {
        if result.drivers.is_empty() {
            println!("No driver has a connected device. `--all` lists every driver.");
        }
        let width = result.drivers.iter().map(|d| d.name.len()).max();
        for d in &result.drivers {
            println!("{}", line(d, width.unwrap_or(0)));
        }
    });
    Ok(())
}

/// `aula_sc900  on   experimental  Aula SC900 Pro`.
fn line(d: &DriverEntry, width: usize) -> String {
    let stability = match d.stability {
        DriverStability::Verified => "verified",
        DriverStability::Experimental => "experimental",
    };
    let devices: Vec<&str> = d.devices.iter().map(|d| d.name.as_str()).collect();
    format!(
        "{:<width$}  {:<3}  {stability:<12}  {}",
        d.name,
        if d.enabled { "on" } else { "off" },
        devices.join(", ")
    )
    .trim_end()
    .to_owned()
}

fn render_set(r: &DriversSetResult) {
    let state = if r.driver.enabled { "on" } else { "off" };
    let already = if r.previous == r.driver.enabled {
        "already "
    } else {
        ""
    };
    println!("{} is {already}{state}", r.driver.name);
    print_devices(&r.driver.devices);
}

/// One indented line per device: `  Aula SC900 Pro: ok`.
pub(crate) fn print_devices(devices: &[DriverDevice]) {
    for d in devices {
        println!("  {}: {}", d.name, d.status);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_show_the_switch_and_the_devices() {
        let d = DriverEntry {
            name: "aula".to_owned(),
            bus: "hid".to_owned(),
            stability: DriverStability::Experimental,
            enabled: false,
            needs_restart: false,
            devices: Vec::new(),
        };
        assert_eq!(line(&d, 6), "aula    off  experimental");
    }
}
