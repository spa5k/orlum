// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `get_properties` and `set_property` (openspec change add-device-capabilities, design D7).

use std::collections::BTreeMap;

use orlum_core::property::ids;
use orlum_core::{Error, ParamValue};
use orlum_proto::types::{PropertiesGetParams, PropertiesSetParams};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::errors::Topic;
use crate::text::SELECTOR_GRAMMAR;
use crate::tools::{DeviceOutcomeOut, ToolOutput, Tools, fail, ok, outcomes};

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct GetPropertiesArgs {
    /// Which devices to read (default `all`). See the selector grammar in the description.
    #[serde(default)]
    pub selector: Option<String>,
    /// Property ids to read, e.g. `["battery.level"]` (default: every property).
    #[serde(default)]
    pub ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetPropertyArgs {
    /// Target devices, e.g. a device id or `kind:mouse`.
    pub selector: String,
    /// Property id from list_devices, e.g. `pointer.dpi`.
    pub property: String,
    /// New value: a boolean, a number, or one of the property's option values as a string.
    pub value: Value,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct DevicePropertiesOut {
    pub id: String,
    /// Current values by property id.
    pub values: Map<String, Value>,
    /// Property ids that could not be read right now.
    pub unavailable: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct GetPropertiesOut {
    pub devices: Vec<DevicePropertiesOut>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub(crate) struct SetPropertyOut {
    pub devices: Vec<DeviceOutcomeOut>,
    pub property: String,
    pub value: Value,
}

fn to_param(v: &Value) -> Result<ParamValue, Error> {
    match v {
        Value::Bool(b) => Ok(ParamValue::Bool(*b)),
        Value::Number(n) => n
            .as_f64()
            .map(ParamValue::Number)
            .ok_or_else(|| Error::invalid_params(format!("{n} is not a usable number"))),
        Value::String(s) => Ok(ParamValue::Enum(s.clone())),
        other => Err(Error::invalid_params(format!(
            "value {other} is not a boolean, number or string"
        ))
        .with_hint("Pass true/false, a number, or an option value such as \"click\".")),
    }
}

impl Tools {
    pub(crate) async fn get_properties(&self, args: GetPropertiesArgs) -> ToolOutput {
        let result = self
            .backend
            .with(|c| async move {
                c.properties_get(PropertiesGetParams {
                    selector: args.selector,
                    ids: args.ids,
                })
                .await
            })
            .await;
        let result = match result {
            Ok(r) => r,
            Err(e) => return fail(&e, Topic::General),
        };
        let devices = result
            .devices
            .into_iter()
            .map(|d| DevicePropertiesOut {
                id: d.id.to_string(),
                values: d
                    .values
                    .iter()
                    .map(|(k, v)| (k.clone(), serde_json::to_value(v).unwrap_or(Value::Null)))
                    .collect(),
                unavailable: d.unavailable,
            })
            .collect();
        ok(&GetPropertiesOut { devices })
    }

    pub(crate) async fn set_property(&self, args: SetPropertyArgs) -> ToolOutput {
        let value = match to_param(&args.value) {
            Ok(v) => v,
            Err(e) => return fail(&e, Topic::General),
        };
        if let Err(out) = self.rate_check() {
            return out;
        }
        let property = args.property.clone();
        let result = self
            .backend
            .with(|c| async move {
                c.properties_set(PropertiesSetParams {
                    selector: args.selector,
                    values: BTreeMap::from([(args.property, value)]),
                })
                .await
            })
            .await;
        let devices = match result.and_then(|m| outcomes(&m)) {
            Ok(d) => d,
            Err(e) => return fail(&e, Topic::General),
        };
        ok(&SetPropertyOut {
            devices,
            property,
            value: args.value,
        })
    }
}

/// Well-known ids, listed in the tool descriptions.
fn well_known() -> String {
    ids::WELL_KNOWN.join(", ")
}

pub(crate) fn get_properties_description() -> String {
    format!(
        "Read device properties that are not lighting: battery level and charging, connection, pointer DPI and polling rate, button mapping, audio and microphone settings, and sensor readings (temperatures, loads, fan speeds). \
list_devices reports each device's property ids. Returns {{devices: [{{id, values: {{<property id>: value}}, unavailable: [ids]}}]}}. Reading never changes a device. \
Well-known ids: {}; numbered families `buttons.<n>.action`, `audio.eq.band<n>`, `fan.<n>.rpm`, `fan.<n>.duty`, `temp.<name>`, `load.<name>`.\n\n\
The optional `selector` picks devices (default `all`); the optional `ids` limits which properties are read.\n\n{SELECTOR_GRAMMAR}",
        well_known()
    )
}

pub(crate) fn set_property_description() -> String {
    format!(
        "Change one device property, e.g. pointer DPI (`pointer.dpi`, 1600), polling rate (`pointer.polling_rate_hz`, \"1000\"), a button mapping (`buttons.2.action`, \"back\"), sidetone (`audio.sidetone`, true). \
Only properties marked read_write in list_devices can be set; sensor readings are read-only. The value must match the property's type, range, step or options; on `invalid_params` the hint states what it accepts. \
A mouse always keeps at least one button mapped to click. Counts toward the same limit of 10 changes per second as the lighting tools. \
Returns {{devices: [{{id, outcome, code?, message?}}], property, value}}.\n\n{SELECTOR_GRAMMAR}"
    )
}
