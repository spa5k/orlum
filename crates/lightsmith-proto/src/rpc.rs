// SPDX-License-Identifier: GPL-3.0-or-later
//! JSON-RPC 2.0 envelope, two-stage request decoder, and error mapping.

use lightsmith_core::{Error, ErrorCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Map, Value};

use crate::PROTOCOL_VERSION;
use crate::types::{
    ConflictsParams, DevicesGetParams, DevicesListParams, DevicesRescanParams, EffectsListParams,
    HelloParams, HueDiscoverParams, HueForarParams, HueListParams, HuePairParams, Notification,
    OffParams, ProfilesDeleteParams, ProfilesListParams, ProfilesLoadParams, ProfilesSaveParams,
    ProfilesSetMetaParams, PropertiesGetParams, PropertiesSetParams, Request, ResizeZoneParams,
    Response, SetColorParams, SetEffectParams, SetModeParams, StateGetParams, StatusParams,
    SubscribeParams,
};

/// JSON-RPC protocol version string.
pub const JSONRPC_VERSION: &str = "2.0";

/// JSON-RPC request/response identifier (number or string).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RpcId {
    Number(i64),
    String(String),
}

/// Stage-1 raw JSON-RPC 2.0 request envelope.
#[derive(Debug, Deserialize)]
pub struct RawRequest {
    pub jsonrpc: String,
    #[serde(default)]
    pub id: Option<RpcId>,
    pub method: String,
    #[serde(default)]
    pub params: Option<Box<RawValue>>,
}

/// Structured `error.data` payload on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcErrorData {
    pub code: ErrorCode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// JSON-RPC 2.0 error object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: RpcErrorData,
}

impl RpcError {
    /// Convert a wire [`RpcError`] back into a [`lightsmith_core::Error`],
    /// branching on `data.code` and preserving `message`, `hint`, and `reason`.
    pub fn into_error(self) -> Error {
        let mut err = Error::new(self.data.code, self.message);
        if let Some(hint) = self.data.hint {
            err = err.with_hint(hint);
        }
        if let Some(reason) = self.data.reason {
            err = err.with_reason(reason);
        }
        err
    }
}

/// JSON-RPC 2.0 response envelope.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcResponse {
    pub jsonrpc: String,
    pub id: Option<RpcId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

/// JSON-RPC 2.0 notification envelope.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcNotification {
    pub jsonrpc: String,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

/// Map a [`lightsmith_core::Error`] to a wire [`RpcError`] using the contract numeric code table.
///
/// Client-local errors (`daemon_unavailable`, `untrusted_server`) are never encoded on the wire
/// and are mapped defensively to `internal` (-32603).
pub fn rpc_error_from(err: &Error) -> RpcError {
    let is_client_local =
        err.code() == ErrorCode::DaemonUnavailable || err.reason() == Some("untrusted_server");

    let wire_code = if is_client_local {
        ErrorCode::Internal
    } else {
        err.code()
    };

    let reason = if is_client_local {
        None
    } else {
        err.reason().map(str::to_owned)
    };

    let numeric = match reason.as_deref() {
        Some("parse_error") => -32700,
        Some("invalid_request" | "handshake_required" | "frame_too_large" | "empty_frame") => {
            -32600
        }
        Some("method_not_found") => -32601,
        _ => match wire_code {
            ErrorCode::InvalidParams | ErrorCode::Usage => -32602,
            ErrorCode::NotFound => -32001,
            ErrorCode::PermissionDenied => -32003,
            ErrorCode::DeviceIo => -32004,
            ErrorCode::OwnershipConflict => -32005,
            ErrorCode::Unsupported => -32006,
            ErrorCode::AlreadyExists => -32009,
            ErrorCode::RateLimited => -32010,
            ErrorCode::Internal | ErrorCode::DaemonUnavailable => -32603,
        },
    };

    let mut extra = Map::new();
    if wire_code == ErrorCode::Unsupported && reason.as_deref() == Some("protocol_version") {
        extra.insert(
            "supported".to_owned(),
            serde_json::json!({
                "min": PROTOCOL_VERSION,
                "max": PROTOCOL_VERSION,
            }),
        );
    }

    RpcError {
        code: numeric,
        message: err.message().to_owned(),
        data: RpcErrorData {
            code: wire_code,
            hint: err.hint().map(str::to_owned),
            reason,
            extra,
        },
    }
}

fn decode_params<T: DeserializeOwned>(
    method: &str,
    raw: Option<Box<RawValue>>,
) -> Result<T, Error> {
    let json = match raw.as_deref() {
        Some(rv) => rv.get(),
        None => "{}",
    };
    serde_json::from_str(json)
        .map_err(|e| Error::invalid_params(format!("invalid params for '{method}': {e}")))
}

/// Two-stage JSON-RPC 2.0 request decoder.
///
/// Stage 1 parses the raw envelope so that errors in Stage 2 can echo the request `id`.
/// A request without an `id` is a client notification and is returned as `Ok((None, req))`
/// so the caller can ignore it.
pub fn decode_request(bytes: &[u8]) -> Result<(Option<RpcId>, Request), (Option<RpcId>, Error)> {
    // Validate JSON syntax and reject batch arrays / non-objects before envelope decode.
    let value: Value = serde_json::from_slice(bytes).map_err(|e| {
        (
            None,
            Error::invalid_params(format!("invalid JSON: {e}")).with_reason("parse_error"),
        )
    })?;

    if !value.is_object() {
        return Err((
            None,
            Error::invalid_params(
                "expected a JSON-RPC 2.0 request object (batch arrays are not supported)",
            )
            .with_reason("invalid_request"),
        ));
    }

    let raw: RawRequest = serde_json::from_slice(bytes).map_err(|e| {
        (
            None,
            Error::invalid_params(format!("invalid JSON-RPC request: {e}"))
                .with_reason("invalid_request"),
        )
    })?;

    if raw.jsonrpc != JSONRPC_VERSION {
        return Err((
            raw.id,
            Error::invalid_params("jsonrpc field must be \"2.0\"").with_reason("invalid_request"),
        ));
    }

    let id = raw.id;
    let method = raw.method;
    let params = raw.params;

    let req = match method.as_str() {
        "daemon.hello" => decode_params::<HelloParams>(&method, params).map(Request::Hello),
        "daemon.status" => decode_params::<StatusParams>(&method, params).map(Request::Status),
        "devices.list" => {
            decode_params::<DevicesListParams>(&method, params).map(Request::DevicesList)
        }
        "devices.get" => {
            decode_params::<DevicesGetParams>(&method, params).map(Request::DevicesGet)
        }
        "devices.rescan" => {
            decode_params::<DevicesRescanParams>(&method, params).map(Request::DevicesRescan)
        }
        "devices.resize_zone" => {
            decode_params::<ResizeZoneParams>(&method, params).map(Request::DevicesResizeZone)
        }
        "state.get" => decode_params::<StateGetParams>(&method, params).map(Request::StateGet),
        "state.set_color" => {
            decode_params::<SetColorParams>(&method, params).map(Request::StateSetColor)
        }
        "state.set_mode" => {
            decode_params::<SetModeParams>(&method, params).map(Request::StateSetMode)
        }
        "state.set_effect" => {
            decode_params::<SetEffectParams>(&method, params).map(Request::StateSetEffect)
        }
        "state.off" => decode_params::<OffParams>(&method, params).map(Request::StateOff),
        "effects.list" => {
            decode_params::<EffectsListParams>(&method, params).map(Request::EffectsList)
        }
        "profiles.list" => {
            decode_params::<ProfilesListParams>(&method, params).map(Request::ProfilesList)
        }
        "profiles.load" => {
            decode_params::<ProfilesLoadParams>(&method, params).map(Request::ProfilesLoad)
        }
        "profiles.save" => {
            decode_params::<ProfilesSaveParams>(&method, params).map(Request::ProfilesSave)
        }
        "profiles.delete" => {
            decode_params::<ProfilesDeleteParams>(&method, params).map(Request::ProfilesDelete)
        }
        "profiles.set_meta" => {
            decode_params::<ProfilesSetMetaParams>(&method, params).map(Request::ProfilesSetMeta)
        }
        "events.subscribe" => {
            decode_params::<SubscribeParams>(&method, params).map(Request::EventsSubscribe)
        }
        "diagnostics.conflicts" => {
            decode_params::<ConflictsParams>(&method, params).map(Request::DiagnosticsConflicts)
        }
        "properties.get" => {
            decode_params::<PropertiesGetParams>(&method, params).map(Request::PropertiesGet)
        }
        "properties.set" => {
            decode_params::<PropertiesSetParams>(&method, params).map(Request::PropertiesSet)
        }
        "hue.discover" => {
            decode_params::<HueDiscoverParams>(&method, params).map(Request::HueDiscover)
        }
        "hue.pair" => decode_params::<HuePairParams>(&method, params).map(Request::HuePair),
        "hue.list" => decode_params::<HueListParams>(&method, params).map(Request::HueList),
        "hue.forget" => decode_params::<HueForarParams>(&method, params).map(Request::HueForget),
        "bridge.config" => decode_params(&method, params).map(Request::BridgeConfig),
        "bridge.attach" => decode_params(&method, params).map(Request::BridgeAttach),
        "bridge.poll" => decode_params(&method, params).map(Request::BridgePoll),
        "bridge.status" => decode_params(&method, params).map(Request::BridgeStatus),
        _ => Err(Error::unsupported(format!("unknown method '{method}'"))
            .with_reason("method_not_found")),
    };

    match req {
        Ok(r) => Ok((id, r)),
        Err(e) => Err((id, e)),
    }
}

/// Encode a JSON-RPC 2.0 response frame payload.
pub fn encode_response(id: Option<RpcId>, result: &lightsmith_core::Result<Response>) -> Vec<u8> {
    #[derive(Serialize)]
    struct OkEnvelope<'a> {
        jsonrpc: &'static str,
        id: &'a Option<RpcId>,
        result: &'a Response,
    }

    #[derive(Serialize)]
    struct ErrEnvelope<'a> {
        jsonrpc: &'static str,
        id: &'a Option<RpcId>,
        error: RpcError,
    }

    match result {
        Ok(res) => serde_json::to_vec(&OkEnvelope {
            jsonrpc: JSONRPC_VERSION,
            id: &id,
            result: res,
        })
        .expect("Response serialization cannot fail"),
        Err(err) => serde_json::to_vec(&ErrEnvelope {
            jsonrpc: JSONRPC_VERSION,
            id: &id,
            error: rpc_error_from(err),
        })
        .expect("RpcError serialization cannot fail"),
    }
}

/// Encode a JSON-RPC 2.0 server notification frame payload.
pub fn encode_notification(notification: &Notification) -> Vec<u8> {
    #[derive(Serialize)]
    struct NotifEnvelope<'a> {
        jsonrpc: &'static str,
        #[serde(flatten)]
        notification: &'a Notification,
    }

    serde_json::to_vec(&NotifEnvelope {
        jsonrpc: JSONRPC_VERSION,
        notification,
    })
    .expect("Notification serialization cannot fail")
}
