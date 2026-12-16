// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `hue.*` wire types and bridge selection.

use orlum_core::Error;
use serde::{Deserialize, Serialize};

use super::Warning;

/// One Philips Hue bridge as the `hue.*` methods report it. Never contains a key: the
/// application and client keys of a paired bridge stay in the daemon's key store.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HueBridge {
    /// Bridge id (16 lowercase hex digits), stable across address changes.
    pub bridge_id: String,
    /// Host name or IP address the bridge was last reached at.
    pub host: String,
    /// The name the bridge was given in the Hue app, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Bridge model id (for example `BSB002`), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Whether the daemon holds a key for this bridge.
    pub paired: bool,
}

/// `error.data.reason` values of the `hue.*` methods. Clients branch on these.
pub mod hue_reasons {
    /// `hue.pair`: the bridge's link button was not pressed (`permission_denied`). Each
    /// call is one attempt; retry about once per second.
    pub const LINK_BUTTON: &str = "link_button_not_pressed";
    /// `not_found`: no bridge was found, or the bridge named by id is not known.
    pub const NO_BRIDGE: &str = "no_bridge";
    /// `invalid_params`: `hue.pair` named no bridge and several unpaired ones were found.
    pub const AMBIGUOUS: &str = "ambiguous_bridge";
}

/// Parameters for `hue.discover`. `timeout_ms` defaults to 3000 and is clamped to 500..=10000.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HueDiscoverParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

/// Result of `hue.discover` and `hue.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HueBridgesResult {
    pub bridges: Vec<HueBridge>,
}

/// Parameters for `hue.pair`: one attempt. `host` pairs with the bridge at that address;
/// `bridge_id` with the bridge of that id, wherever it is now; with neither, with the only
/// bridge `hue.discover` finds that is not paired yet. When both are given, `host` is the
/// address and `bridge_id` is checked against the bridge that answers there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HuePairParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bridge_id: Option<String>,
}

/// Result of `hue.pair`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HuePairResult {
    /// The paired bridge (`paired: true`).
    pub bridge: HueBridge,
    /// Notes, for example that `[hue]` is still switched off. Absent when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<Warning>,
}

/// Parameters for `hue.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HueListParams {}

/// Parameters for `hue.forget`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HueForgetParams {
    pub bridge_id: String,
}

/// Result of `hue.forget`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HueForgetResult {
    /// The id as the daemon stores it (lowercase), not necessarily as it was given.
    pub bridge_id: String,
    pub removed: bool,
}

/// The bridge `hue.pair {bridge_id}` names. Ids are matched case-insensitively, ignoring
/// surrounding blanks. `not_found` with reason `no_bridge` when no bridge has the id.
pub fn find_hue_bridge<'a>(
    bridges: &'a [HueBridge],
    bridge_id: &str,
) -> orlum_core::Result<&'a HueBridge> {
    hue_bridge_by_id(bridges, bridge_id).ok_or_else(|| {
        let wanted = bridge_id.trim();
        Error::not_found(format!("no Hue bridge with id '{wanted}' was found"))
            .with_reason(hue_reasons::NO_BRIDGE)
            .with_hint(
                "Run `orlum hue discover` to look for bridges on the network, or pair by address (`--host <host>`).",
            )
    })
}

/// The bridge with id `bridge_id`, matched case-insensitively and ignoring surrounding
/// blanks (discovery advertises ids in upper case; the daemon stores them in lower case).
pub fn hue_bridge_by_id<'a>(bridges: &'a [HueBridge], bridge_id: &str) -> Option<&'a HueBridge> {
    let wanted = bridge_id.trim();
    bridges
        .iter()
        .find(|b| b.bridge_id.eq_ignore_ascii_case(wanted))
}

/// The bridge a `hue.pair` call that names none pairs with: the only bridge found that is
/// not paired yet. `not_found` with reason `no_bridge` when there is none (nothing found,
/// or every bridge is paired already); `invalid_params` with reason `ambiguous_bridge` when
/// there are several.
pub fn select_unpaired_hue_bridge(bridges: &[HueBridge]) -> orlum_core::Result<&HueBridge> {
    let unpaired: Vec<&HueBridge> = bridges.iter().filter(|b| !b.paired).collect();
    match unpaired.as_slice() {
        [one] => Ok(one),
        [] => {
            let paired: Vec<&str> = bridges.iter().map(|b| b.bridge_id.as_str()).collect();
            let (message, hint) = if paired.is_empty() {
                (
                    "no Hue bridge was found on the local network".to_owned(),
                    "Check that the bridge is powered on and on this network (`orlum hue discover` looks again), or name its address with `--host <host>`.".to_owned(),
                )
            } else {
                (
                    format!(
                        "every Hue bridge found is already paired ({})",
                        paired.join(", ")
                    ),
                    "To pair one of them again, name it with `--host <host>` or `--bridge <id>`."
                        .to_owned(),
                )
            };
            Err(Error::not_found(message)
                .with_reason(hue_reasons::NO_BRIDGE)
                .with_hint(hint))
        }
        many => {
            let hosts: Vec<&str> = many.iter().map(|b| b.host.as_str()).collect();
            Err(Error::invalid_params(format!(
                "found {} Hue bridges that are not paired yet",
                many.len()
            ))
            .with_reason(hue_reasons::AMBIGUOUS)
            .with_hint(format!(
                "Name the one to pair with `--host <host>` (or `--bridge <id>`): {}.",
                hosts.join(", ")
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use orlum_core::ErrorCode;
    use serde_json::Value;

    use super::*;
    use crate::rpc::{RpcId, decode_request, encode_response, rpc_error_from};
    use crate::types::{METHODS, Request, Response, Warning};

    fn bridge(paired: bool) -> HueBridge {
        HueBridge {
            bridge_id: "001788fffe123456".to_owned(),
            host: "192.168.1.2".to_owned(),
            name: Some("Hue Bridge 1".to_owned()),
            model: Some("BSB002".to_owned()),
            paired,
        }
    }

    #[test]
    fn hue_bridge_matches_the_wire_shape() {
        let json = serde_json::to_value(bridge(false)).expect("serialize");
        assert_eq!(
            json,
            serde_json::json!({
                "bridge_id": "001788fffe123456",
                "host": "192.168.1.2",
                "name": "Hue Bridge 1",
                "model": "BSB002",
                "paired": false,
            })
        );
        // Unknown fields are ignored and absent optional fields deserialize as `None`.
        let back: HueBridge = serde_json::from_value(serde_json::json!({
            "bridge_id": "001788fffe123456",
            "host": "192.168.1.2",
            "paired": true,
            "key": "not a real field",
        }))
        .expect("deserialize");
        assert_eq!(
            back,
            HueBridge {
                name: None,
                model: None,
                ..bridge(true)
            }
        );
        // `name` and `model` are left out when unknown; no key field exists.
        let json = serde_json::to_value(&back).expect("serialize");
        assert!(json.get("name").is_none() && json.get("model").is_none());
        assert!(json.get("key").is_none());
    }

    #[test]
    fn hue_params_round_trip() {
        let empty: HueDiscoverParams = serde_json::from_str("{}").expect("params");
        assert_eq!(empty.timeout_ms, None);
        assert_eq!(
            serde_json::to_value(HueDiscoverParams {
                timeout_ms: Some(5000)
            })
            .expect("params"),
            serde_json::json!({ "timeout_ms": 5000 })
        );
        assert_eq!(
            serde_json::to_value(HueDiscoverParams::default()).expect("params"),
            serde_json::json!({})
        );
        assert_eq!(
            serde_json::to_value(HuePairParams {
                host: Some("192.168.1.2".to_owned()),
                bridge_id: Some("001788fffe123456".to_owned()),
            })
            .expect("params"),
            serde_json::json!({ "host": "192.168.1.2", "bridge_id": "001788fffe123456" })
        );
        assert_eq!(
            serde_json::to_value(HuePairParams::default()).expect("params"),
            serde_json::json!({})
        );
        assert_eq!(
            serde_json::to_value(HueListParams {}).expect("params"),
            serde_json::json!({})
        );
        assert_eq!(
            serde_json::to_value(HueForgetParams {
                bridge_id: "001788fffe123456".to_owned()
            })
            .expect("params"),
            serde_json::json!({ "bridge_id": "001788fffe123456" })
        );
        assert!(
            serde_json::from_str::<HueForgetParams>("{}").is_err(),
            "bridge_id is required"
        );
    }

    #[test]
    fn hue_results_round_trip() {
        let list = HueBridgesResult {
            bridges: vec![
                bridge(true),
                HueBridge {
                    name: None,
                    model: None,
                    ..bridge(false)
                },
            ],
        };
        assert_eq!(
            serde_json::to_value(&list).expect("result"),
            serde_json::json!({ "bridges": [
                { "bridge_id": "001788fffe123456", "host": "192.168.1.2", "name": "Hue Bridge 1", "model": "BSB002", "paired": true },
                { "bridge_id": "001788fffe123456", "host": "192.168.1.2", "paired": false },
            ] })
        );
        assert_eq!(
            serde_json::to_value(HueBridgesResult::default()).expect("result"),
            serde_json::json!({ "bridges": [] })
        );
        let back: HueBridgesResult =
            serde_json::from_value(serde_json::to_value(&list).expect("result")).expect("result");
        assert_eq!(back, list);

        // `warnings` is left out when empty and defaults back to empty.
        let plain = HuePairResult {
            bridge: bridge(true),
            warnings: Vec::new(),
        };
        assert_eq!(
            serde_json::to_value(&plain).expect("result"),
            serde_json::json!({ "bridge": {
                "bridge_id": "001788fffe123456", "host": "192.168.1.2",
                "name": "Hue Bridge 1", "model": "BSB002", "paired": true,
            } })
        );
        let with_warning = HuePairResult {
            bridge: bridge(true),
            warnings: vec![Warning {
                code: "hue_disabled".to_owned(),
                message: "switched off".to_owned(),
                hint: Some("enable it".to_owned()),
            }],
        };
        let json = serde_json::to_value(&with_warning).expect("result");
        assert_eq!(json["warnings"][0]["code"], "hue_disabled");
        assert_eq!(json["warnings"][0]["hint"], "enable it");
        assert_eq!(json["bridge"]["paired"], true);
        let back: HuePairResult = serde_json::from_value(json).expect("result");
        assert_eq!(back, with_warning);
        let back: HuePairResult =
            serde_json::from_value(serde_json::to_value(&plain).expect("result")).expect("result");
        assert_eq!(back, plain);

        let forgotten = HueForgetResult {
            bridge_id: "001788fffe123456".to_owned(),
            removed: true,
        };
        assert_eq!(
            serde_json::to_value(&forgotten).expect("result"),
            serde_json::json!({ "bridge_id": "001788fffe123456", "removed": true })
        );
        assert_eq!(
            serde_json::to_value(HueForgetResult::default()).expect("result"),
            serde_json::json!({ "bridge_id": "", "removed": false })
        );
        let back: HueForgetResult =
            serde_json::from_value(serde_json::to_value(&forgotten).expect("result"))
                .expect("result");
        assert_eq!(back, forgotten);
    }

    #[test]
    fn hue_methods_decode_and_keep_their_names() {
        let cases: [(&str, Request, Value); 4] = [
            (
                "hue.discover",
                Request::HueDiscover(HueDiscoverParams {
                    timeout_ms: Some(1000),
                }),
                serde_json::json!({ "timeout_ms": 1000 }),
            ),
            (
                "hue.pair",
                Request::HuePair(HuePairParams {
                    host: Some("192.168.1.2".to_owned()),
                    bridge_id: None,
                }),
                serde_json::json!({ "host": "192.168.1.2" }),
            ),
            (
                "hue.list",
                Request::HueList(HueListParams {}),
                serde_json::json!({}),
            ),
            (
                "hue.forget",
                Request::HueForget(HueForgetParams {
                    bridge_id: "001788fffe123456".to_owned(),
                }),
                serde_json::json!({ "bridge_id": "001788fffe123456" }),
            ),
        ];
        for (name, request, params) in cases {
            assert!(METHODS.contains(&name), "{name} is a contract method");
            assert_eq!(request.method(), name);
            let bytes = serde_json::to_vec(
                &serde_json::json!({ "jsonrpc": "2.0", "id": 7, "method": name, "params": params }),
            )
            .expect("request");
            let (id, decoded) = decode_request(&bytes).expect("decode");
            assert_eq!(id, Some(RpcId::Number(7)));
            assert_eq!(decoded, request, "{name}");
            // The typed request serializes back to the same envelope.
            assert_eq!(
                serde_json::to_value(&request).expect("request"),
                serde_json::json!({ "method": name, "params": params })
            );
        }
        // No params at all means `{}`.
        let (id, decoded) =
            decode_request(br#"{"jsonrpc":"2.0","id":"a","method":"hue.list"}"#).expect("decode");
        assert_eq!(id, Some(RpcId::String("a".to_owned())));
        assert_eq!(decoded, Request::HueList(HueListParams {}));
        // A bad value is `invalid_params` for that method, with the request id.
        let (id, err) = decode_request(
            br#"{"jsonrpc":"2.0","id":3,"method":"hue.discover","params":{"timeout_ms":"soon"}}"#,
        )
        .expect_err("a string is not a timeout");
        assert_eq!(id, Some(RpcId::Number(3)));
        assert_eq!(err.code(), ErrorCode::InvalidParams);
        assert!(err.message().contains("hue.discover"), "{}", err.message());
    }

    #[test]
    fn hue_responses_and_reasons_encode() {
        let pair = HuePairResult {
            bridge: bridge(true),
            warnings: Vec::new(),
        };
        let bytes = encode_response(Some(RpcId::Number(1)), &Ok(Response::HuePair(pair.clone())));
        let value: Value = serde_json::from_slice(&bytes).expect("response");
        assert_eq!(
            value["result"],
            serde_json::to_value(&pair).expect("result")
        );
        let bytes = encode_response(
            Some(RpcId::Number(1)),
            &Ok(Response::HueBridges(HueBridgesResult::default())),
        );
        let value: Value = serde_json::from_slice(&bytes).expect("response");
        assert_eq!(value["result"], serde_json::json!({ "bridges": [] }));
        let bytes = encode_response(
            Some(RpcId::Number(1)),
            &Ok(Response::HueForget(HueForgetResult::default())),
        );
        let value: Value = serde_json::from_slice(&bytes).expect("response");
        assert_eq!(
            value["result"],
            serde_json::json!({ "bridge_id": "", "removed": false })
        );

        // The link-button refusal keeps its code, reason and hint on the wire.
        let err = Error::permission_denied("the link button was not pressed")
            .with_reason(hue_reasons::LINK_BUTTON)
            .with_hint("Press the button on the bridge.");
        let wire = rpc_error_from(&err);
        assert_eq!(wire.code, -32003);
        assert_eq!(wire.data.code, ErrorCode::PermissionDenied);
        assert_eq!(wire.data.reason.as_deref(), Some(hue_reasons::LINK_BUTTON));
        assert_eq!(
            wire.data.hint.as_deref(),
            Some("Press the button on the bridge.")
        );
        assert_eq!(wire.into_error().reason(), Some(hue_reasons::LINK_BUTTON));
    }

    #[test]
    fn hue_selection_picks_the_only_unpaired_bridge() {
        let a = HueBridge {
            bridge_id: "aaaaaaaaaaaaaaaa".to_owned(),
            host: "192.168.1.2".to_owned(),
            ..bridge(true)
        };
        let b = HueBridge {
            bridge_id: "bbbbbbbbbbbbbbbb".to_owned(),
            host: "192.168.1.3".to_owned(),
            ..bridge(false)
        };
        let c = HueBridge {
            bridge_id: "cccccccccccccccc".to_owned(),
            host: "192.168.1.4".to_owned(),
            ..bridge(false)
        };

        // One unpaired bridge among paired ones, whichever order they come in.
        assert_eq!(
            select_unpaired_hue_bridge(&[a.clone(), b.clone()])
                .expect("one unpaired")
                .host,
            "192.168.1.3"
        );
        assert_eq!(
            select_unpaired_hue_bridge(&[b.clone(), a.clone()])
                .expect("one unpaired")
                .bridge_id,
            b.bridge_id
        );

        // None: nothing found, or everything paired already.
        for bridges in [&[][..], &[a.clone(), a.clone()][..]] {
            let err = select_unpaired_hue_bridge(bridges).expect_err("nothing to pair");
            assert_eq!(err.code(), ErrorCode::NotFound);
            assert_eq!(err.reason(), Some(hue_reasons::NO_BRIDGE));
        }
        let err = select_unpaired_hue_bridge(std::slice::from_ref(&a)).expect_err("already paired");
        assert!(
            err.message().contains("already paired"),
            "{}",
            err.message()
        );

        // Several: the hint lists their hosts and only theirs.
        let err = select_unpaired_hue_bridge(&[a.clone(), b.clone(), c]).expect_err("ambiguous");
        assert_eq!(err.code(), ErrorCode::InvalidParams);
        assert_eq!(err.reason(), Some(hue_reasons::AMBIGUOUS));
        let hint = err.hint().expect("a hint");
        assert!(
            hint.contains("192.168.1.3") && hint.contains("192.168.1.4"),
            "{hint}"
        );
        assert!(!hint.contains("192.168.1.2"), "{hint}");

        // Ids match case-insensitively; an unknown id is `no_bridge`.
        let bridges = [a.clone(), b];
        let found = find_hue_bridge(&bridges, " BBBBBBBBBBBBBBBB ").expect("found");
        assert_eq!(found.bridge_id, "bbbbbbbbbbbbbbbb");
        assert!(hue_bridge_by_id(&bridges, "AAAAAAAAAAAAAAAA").is_some());
        let err =
            find_hue_bridge(std::slice::from_ref(&a), "dddddddddddddddd").expect_err("unknown");
        assert_eq!(
            (err.code(), err.reason()),
            (ErrorCode::NotFound, Some(hue_reasons::NO_BRIDGE))
        );
    }
}
