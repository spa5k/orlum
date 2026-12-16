// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The request and response unions. The [`Request`] enum, its serde renames,
//! [`Request::method`], [`METHODS`] and the params decoder all come from the one
//! `methods!` table below, so adding an IPC method is one line.

use orlum_core::Error;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::{
    ConflictsParams, ConflictsResult, DevicesGetParams, DevicesGetResult, DevicesListParams,
    DevicesListResult, DevicesRescanParams, DevicesRescanResult, DriversListParams,
    DriversListResult, DriversSetParams, DriversSetResult, EffectsListParams, EffectsListResult,
    HelloParams, HelloResult, HueBridgesResult, HueDiscoverParams, HueForgetParams,
    HueForgetResult, HueListParams, HuePairParams, HuePairResult, MutationResult, OffParams,
    PackIdParams, PackResult, PacksListParams, PacksListResult, PacksRemoveResult, PacksTryParams,
    ProfileSummary, ProfilesAddParams, ProfilesAddResult, ProfilesDeleteParams,
    ProfilesDeleteResult, ProfilesListParams, ProfilesListResult, ProfilesLoadParams,
    ProfilesReadyMadeParams, ProfilesReadyMadeResult, ProfilesSaveParams, ProfilesSaveResult,
    ProfilesSetMetaParams, PropertiesGetParams, PropertiesGetResult, PropertiesSetParams,
    ResizeZoneParams, ResizeZoneResult, SetColorParams, SetEffectParams, SetModeParams,
    StateGetParams, StateGetResult, StatusParams, StatusResult, SubscribeParams, SubscribeResult,
};
use crate::bridge::{
    BridgeAttachParams, BridgeAttachResult, BridgeConfigParams, BridgeConfigResult,
    BridgePollParams, BridgePollResult, BridgeStatusParams, BridgeStatusResult,
};

/// Declare every contract IPC method once: `"wire.name" => Variant(Params),`.
///
/// Generates the [`Request`] union (adjacently tagged, one serde rename per method),
/// [`Request::method`], [`METHODS`] in table order, and [`Request::decode_params`].
macro_rules! methods {
    ($($name:literal => $variant:ident($params:ty),)+) => {
        /// All contract IPC method names.
        pub const METHODS: &[&str] = &[$($name),+];

        /// Typed IPC request union.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(tag = "method", content = "params")]
        pub enum Request {
            $(
                #[serde(rename = $name)]
                $variant($params),
            )+
        }

        impl Request {
            /// Wire method name for this request.
            pub const fn method(&self) -> &'static str {
                match self {
                    $(Self::$variant(_) => $name,)+
                }
            }

            /// Decode the params of `method` (an absent `params` member is `{}`). `None` when
            /// the method is unknown.
            pub(crate) fn decode_params(
                method: &str,
                params: Option<&RawValue>,
            ) -> Option<orlum_core::Result<Self>> {
                let json = params.map_or("{}", RawValue::get);
                match method {
                    $($name => Some(parse::<$params>(method, json).map(Self::$variant)),)+
                    _ => None,
                }
            }
        }
    };
}

methods! {
    "daemon.hello" => Hello(HelloParams),
    "daemon.status" => Status(StatusParams),
    "devices.list" => DevicesList(DevicesListParams),
    "devices.get" => DevicesGet(DevicesGetParams),
    "devices.rescan" => DevicesRescan(DevicesRescanParams),
    "devices.resize_zone" => DevicesResizeZone(ResizeZoneParams),
    "state.get" => StateGet(StateGetParams),
    "state.set_color" => StateSetColor(SetColorParams),
    "state.set_mode" => StateSetMode(SetModeParams),
    "state.set_effect" => StateSetEffect(SetEffectParams),
    "state.off" => StateOff(OffParams),
    "effects.list" => EffectsList(EffectsListParams),
    "profiles.list" => ProfilesList(ProfilesListParams),
    "profiles.load" => ProfilesLoad(ProfilesLoadParams),
    "profiles.save" => ProfilesSave(ProfilesSaveParams),
    "profiles.delete" => ProfilesDelete(ProfilesDeleteParams),
    "profiles.set_meta" => ProfilesSetMeta(ProfilesSetMetaParams),
    "profiles.ready_made" => ProfilesReadyMade(ProfilesReadyMadeParams),
    "profiles.add" => ProfilesAdd(ProfilesAddParams),
    "events.subscribe" => EventsSubscribe(SubscribeParams),
    "diagnostics.conflicts" => DiagnosticsConflicts(ConflictsParams),
    "properties.get" => PropertiesGet(PropertiesGetParams),
    "properties.set" => PropertiesSet(PropertiesSetParams),
    "hue.discover" => HueDiscover(HueDiscoverParams),
    "hue.pair" => HuePair(HuePairParams),
    "hue.list" => HueList(HueListParams),
    "hue.forget" => HueForget(HueForgetParams),
    "bridge.config" => BridgeConfig(BridgeConfigParams),
    "bridge.attach" => BridgeAttach(BridgeAttachParams),
    "bridge.poll" => BridgePoll(BridgePollParams),
    "bridge.status" => BridgeStatus(BridgeStatusParams),
    "drivers.list" => DriversList(DriversListParams),
    "drivers.set" => DriversSet(DriversSetParams),
    "packs.list" => PacksList(PacksListParams),
    "packs.try" => PacksTry(PacksTryParams),
    "packs.keep" => PacksKeep(PackIdParams),
    "packs.remove" => PacksRemove(PackIdParams),
}

/// Parse one method's params; a failure is `invalid_params` naming the method.
fn parse<T: serde::de::DeserializeOwned>(method: &str, json: &str) -> orlum_core::Result<T> {
    serde_json::from_str(json)
        .map_err(|e| Error::invalid_params(format!("invalid params for '{method}'")).with_source(e))
}

/// Typed IPC response union (serialized untagged as the JSON-RPC `result` value).
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum Response {
    Hello(HelloResult),
    Status(StatusResult),
    DevicesList(DevicesListResult),
    DevicesGet(DevicesGetResult),
    DevicesRescan(DevicesRescanResult),
    DevicesResizeZone(ResizeZoneResult),
    StateGet(StateGetResult),
    Mutation(MutationResult),
    EffectsList(EffectsListResult),
    ProfilesList(ProfilesListResult),
    ProfilesSave(ProfilesSaveResult),
    ProfilesDelete(ProfilesDeleteResult),
    /// `profiles.set_meta`: the updated summary.
    ProfilesSetMeta(ProfileSummary),
    ProfilesReadyMade(ProfilesReadyMadeResult),
    ProfilesAdd(ProfilesAddResult),
    Subscribe(SubscribeResult),
    Conflicts(ConflictsResult),
    PropertiesGet(PropertiesGetResult),
    /// `hue.discover` and `hue.list`.
    HueBridges(HueBridgesResult),
    HuePair(HuePairResult),
    HueForget(HueForgetResult),
    BridgeConfig(BridgeConfigResult),
    BridgeAttach(BridgeAttachResult),
    BridgePoll(BridgePollResult),
    BridgeStatus(BridgeStatusResult),
    DriversList(DriversListResult),
    DriversSet(DriversSetResult),
    PacksList(PacksListResult),
    /// `packs.try` and `packs.keep`.
    Pack(PackResult),
    PacksRemove(PacksRemoveResult),
}

#[cfg(test)]
mod tests {
    use orlum_core::ErrorCode;
    use serde_json::Value;

    use super::*;
    use crate::rpc::{RpcId, decode_request};

    /// The contract method names, in order (`openspec/config.yaml`). The `methods!` table
    /// must produce exactly these strings.
    const CONTRACT: &[&str] = &[
        "daemon.hello",
        "daemon.status",
        "devices.list",
        "devices.get",
        "devices.rescan",
        "devices.resize_zone",
        "state.get",
        "state.set_color",
        "state.set_mode",
        "state.set_effect",
        "state.off",
        "effects.list",
        "profiles.list",
        "profiles.load",
        "profiles.save",
        "profiles.delete",
        "profiles.set_meta",
        "profiles.ready_made",
        "profiles.add",
        "events.subscribe",
        "diagnostics.conflicts",
        "properties.get",
        "properties.set",
        "hue.discover",
        "hue.pair",
        "hue.list",
        "hue.forget",
        "bridge.config",
        "bridge.attach",
        "bridge.poll",
        "bridge.status",
        "drivers.list",
        "drivers.set",
        "packs.list",
        "packs.try",
        "packs.keep",
        "packs.remove",
    ];

    /// Minimal valid params for each method, so every one decodes.
    fn sample_params(method: &str) -> Value {
        match method {
            "daemon.hello" => {
                serde_json::json!({ "protocol": 1, "client": { "name": "t", "kind": "cli" } })
            }
            "devices.get" => serde_json::json!({ "id": "virtual:0000:0000:a" }),
            "devices.resize_zone" => {
                serde_json::json!({ "id": "virtual:0000:0000:a", "zone": "strip", "led_count": 10 })
            }
            "state.set_color" => serde_json::json!({ "selector": "all", "color": "#ff0000" }),
            "state.set_mode" => serde_json::json!({ "selector": "all", "mode_name": "static" }),
            "state.set_effect" => serde_json::json!({ "selector": "all", "effect_id": "rainbow" }),
            "state.off" => serde_json::json!({ "selector": "all" }),
            "profiles.load" | "profiles.delete" | "profiles.set_meta" => {
                serde_json::json!({ "name": "evening" })
            }
            "profiles.add" => serde_json::json!({ "names": ["ocean"] }),
            "profiles.save" => serde_json::json!({ "name": "evening", "overwrite": false }),
            "properties.set" => serde_json::json!({ "selector": "all", "values": {} }),
            "hue.forget" => serde_json::json!({ "bridge_id": "001788fffe123456" }),
            "bridge.config" | "bridge.attach" => serde_json::json!({ "protocol": 1 }),
            "drivers.set" => serde_json::json!({ "name": "qmk_via", "enabled": true }),
            "packs.try" => serde_json::json!({ "content": "schema = 1" }),
            "packs.keep" | "packs.remove" => serde_json::json!({ "id": "my_keyboard" }),
            _ => serde_json::json!({}),
        }
    }

    #[test]
    fn method_names_match_the_contract() {
        assert_eq!(METHODS, CONTRACT);
    }

    #[test]
    fn every_method_round_trips_its_name() {
        for &name in METHODS {
            let params = sample_params(name);
            let bytes = serde_json::to_vec(
                &serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": name, "params": params }),
            )
            .expect("request");
            let (id, request) = decode_request(&bytes).expect(name);
            assert_eq!(id, Some(RpcId::Number(1)));
            assert_eq!(request.method(), name);
            // serde's rename agrees with `method()`, and the typed request decodes back.
            let value = serde_json::to_value(&request).expect("serialize");
            assert_eq!(value["method"], name);
            let back: Request = serde_json::from_value(value).expect("deserialize");
            assert_eq!(back, request, "{name}");
            // Bad params are `invalid_params` naming the method, never `method_not_found`.
            let bytes = serde_json::to_vec(
                &serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": name, "params": "x" }),
            )
            .expect("request");
            let (_, err) = decode_request(&bytes).expect_err(name);
            assert_eq!(err.code(), ErrorCode::InvalidParams, "{name}");
            assert!(err.message().contains(name), "{}", err.message());
        }
    }

    #[test]
    fn unknown_methods_are_not_decoded() {
        assert!(Request::decode_params("daemon.nope", None).is_none());
        let (id, err) = decode_request(br#"{"jsonrpc":"2.0","id":2,"method":"daemon.nope"}"#)
            .expect_err("unknown");
        assert_eq!(id, Some(RpcId::Number(2)));
        assert_eq!(err.code(), ErrorCode::Unsupported);
        assert_eq!(err.reason(), Some("method_not_found"));
    }
}
