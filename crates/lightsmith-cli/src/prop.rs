// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! `lightsmith prop list|get|set` (openspec change add-device-capabilities, design D7).

use std::collections::BTreeMap;

use clap::{Args, Subcommand};
use lightsmith_client::Client;
use lightsmith_core::{
    DeviceId, Error, ParamValue, PropertyAccess, PropertySpec, Result, parse_selectors,
};
use lightsmith_engine::Engine;
use lightsmith_proto::types::{
    DeviceSummary, DevicesListParams, PropertiesGetParams, PropertiesGetResult, PropertiesSetParams,
};
use serde::Serialize;

use crate::commands::{ExitRule, mutation_exit};
use crate::output::Output;

#[derive(Debug, Args)]
pub struct PropArgs {
    #[command(subcommand)]
    pub command: PropCommand,
}

#[derive(Debug, Subcommand)]
pub enum PropCommand {
    /// List each device's properties with label, value, unit and whether it can be changed.
    List {
        /// Device selector (default: all).
        selector: Option<String>,
    },
    /// Read property values.
    Get {
        /// Device selector, e.g. `kind:mouse` or a device id.
        selector: String,
        /// Property ids to read (default: all of them), e.g. `battery.level`.
        ids: Vec<String>,
    },
    /// Change properties, e.g. `lightsmith prop set kind:mouse pointer.dpi=1600`.
    Set {
        /// Device selector, e.g. `kind:mouse` or a device id.
        selector: String,
        /// One or more `<id>=<value>` assignments.
        #[arg(required = true, value_name = "ID=VALUE")]
        values: Vec<String>,
    },
}

/// Validate arguments before connecting.
pub fn check(args: &PropArgs) -> Result<()> {
    match &args.command {
        PropCommand::List { selector } => {
            if let Some(sel) = selector {
                parse_selectors(sel)?;
            }
        }
        PropCommand::Get { selector, .. } => {
            parse_selectors(selector)?;
        }
        PropCommand::Set { selector, values } => {
            parse_selectors(selector)?;
            for v in values {
                split_assignment(v)?;
            }
        }
    }
    Ok(())
}

/// `<id>=<value>`, both sides non-empty.
fn split_assignment(arg: &str) -> Result<(&str, &str)> {
    match arg.split_once('=') {
        Some((id, value)) if !id.trim().is_empty() && !value.trim().is_empty() => {
            Ok((id.trim(), value.trim()))
        }
        _ => Err(
            Error::usage(format!("'{arg}' is not an <id>=<value> assignment"))
                .with_hint("Example: `lightsmith prop set kind:mouse pointer.dpi=1600`."),
        ),
    }
}

/// One row of `prop list`.
#[derive(Debug, Serialize)]
struct ListedProperty {
    #[serde(flatten)]
    spec: PropertySpec,
    /// Current value; absent when it could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<ParamValue>,
}

#[derive(Debug, Serialize)]
struct ListedDevice {
    id: DeviceId,
    name: String,
    properties: Vec<ListedProperty>,
}

#[derive(Debug, Serialize)]
struct PropListResult {
    devices: Vec<ListedDevice>,
}

/// Run a `prop` subcommand against an open session.
pub async fn run(
    args: PropArgs,
    client: &Client,
    engine: Option<&Engine>,
    out: &Output,
) -> Result<()> {
    match args.command {
        PropCommand::List { selector } => {
            let devices = list_devices(client, selector.as_deref()).await?;
            let values = client
                .properties_get(PropertiesGetParams {
                    selector: selector.clone(),
                    ids: None,
                })
                .await?;
            let result = merge(&devices, &values);
            out.emit(&result, &[], || render_list(&result));
            Ok(())
        }
        PropCommand::Get { selector, ids } => {
            let result = client
                .properties_get(PropertiesGetParams {
                    selector: Some(selector.clone()),
                    ids: (!ids.is_empty()).then_some(ids),
                })
                .await?;
            let devices = list_devices(client, Some(&selector)).await?;
            out.emit(&result, &[], || render_get(&devices, &result));
            Ok(())
        }
        PropCommand::Set { selector, values } => {
            let devices = list_devices(client, Some(&selector)).await?;
            let mut parsed = BTreeMap::new();
            for arg in &values {
                let (id, raw) = split_assignment(arg)?;
                // Parse by the descriptor's type; the daemon validates range and access.
                let value = match find_spec(&devices, id) {
                    Some(spec) => spec.parse_value(raw)?,
                    None => ParamValue::Enum(raw.to_owned()),
                };
                parsed.insert(id.to_owned(), value);
            }
            let result = client
                .properties_set(PropertiesSetParams {
                    selector,
                    values: parsed,
                })
                .await?;
            mutation_exit(&result, ExitRule::AnyAppliedOrDeferred, engine, out)
        }
    }
}

async fn list_devices(client: &Client, selector: Option<&str>) -> Result<Vec<DeviceSummary>> {
    Ok(client
        .devices_list(DevicesListParams {
            selector: selector.map(str::to_owned),
            wait_scan: Some(true),
        })
        .await?
        .devices)
}

fn find_spec<'a>(devices: &'a [DeviceSummary], id: &str) -> Option<&'a PropertySpec> {
    devices
        .iter()
        .flat_map(|d| d.properties.iter())
        .find(|p| p.id == id)
}

fn merge(devices: &[DeviceSummary], values: &PropertiesGetResult) -> PropListResult {
    let by_id: BTreeMap<&DeviceId, &BTreeMap<String, ParamValue>> =
        values.devices.iter().map(|d| (&d.id, &d.values)).collect();
    PropListResult {
        devices: devices
            .iter()
            .filter(|d| !d.properties.is_empty())
            .map(|d| ListedDevice {
                id: d.id.clone(),
                name: d.name.clone(),
                properties: d
                    .properties
                    .iter()
                    .map(|spec| ListedProperty {
                        spec: spec.clone(),
                        value: by_id.get(&d.id).and_then(|v| v.get(&spec.id)).cloned(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

fn render_list(result: &PropListResult) {
    if result.devices.is_empty() {
        println!("No matching device has properties.");
        return;
    }
    for (i, d) in result.devices.iter().enumerate() {
        if i > 0 {
            println!();
        }
        println!("{}  {}", d.id, d.name);
        let w_label = d
            .properties
            .iter()
            .map(|p| p.spec.label.chars().count())
            .max()
            .unwrap_or(0);
        let w_id = d
            .properties
            .iter()
            .map(|p| p.spec.id.len())
            .max()
            .unwrap_or(0);
        let shown: Vec<String> = d
            .properties
            .iter()
            .map(|p| {
                p.value
                    .as_ref()
                    .map_or_else(|| "-".to_owned(), |v| p.spec.display(v))
            })
            .collect();
        let w_value = shown.iter().map(|s| s.chars().count()).max().unwrap_or(0);
        for (p, value) in d.properties.iter().zip(&shown) {
            let access = match p.spec.access {
                PropertyAccess::ReadWrite => "settable",
                PropertyAccess::Read => "read-only",
            };
            println!(
                "  {:<w_label$}  {:<w_id$}  {:<w_value$}  {access}",
                p.spec.label, p.spec.id, value
            );
        }
    }
}

fn render_get(devices: &[DeviceSummary], result: &PropertiesGetResult) {
    for (i, d) in result.devices.iter().enumerate() {
        if i > 0 {
            println!();
        }
        let summary = devices.iter().find(|s| s.id == d.id);
        match summary {
            Some(s) => println!("{}  {}", d.id, s.name),
            None => println!("{}", d.id),
        }
        let w = d
            .values
            .keys()
            .chain(d.unavailable.iter())
            .map(String::len)
            .max()
            .unwrap_or(0);
        for (id, value) in &d.values {
            let shown = summary
                .and_then(|s| s.properties.iter().find(|p| &p.id == id))
                .map_or_else(|| format!("{value:?}"), |spec| spec.display(value));
            println!("  {id:<w$}  {shown}");
        }
        for id in &d.unavailable {
            println!("  {id:<w$}  unavailable");
        }
    }
}
