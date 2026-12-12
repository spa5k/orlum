// SPDX-License-Identifier: GPL-3.0-or-later
//! Per-connection IPC session state machine (hello handshake, version negotiation, subscriptions).

use std::any::Any;

use lightsmith_core::{Error, Result};

use crate::PROTOCOL_VERSION;
use crate::types::{
    ClientInfo, ClientKind, EVENT_NAMES, HelloParams, HelloResult, PROPERTY_CHANGED,
    PROPERTY_CHANGED_NON_VOLATILE, Request, Response, SubscribeParams, SubscribeResult,
};

/// What the transport knows about the caller's privilege, passed with each request
/// (add-zone-resize-cli design D3). Only `devices.resize_zone` reads it, and only in service
/// scope. The default is "not elevated" so an unknown caller fails closed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct CallerPrivilege {
    /// The caller's token is an elevated member of Administrators.
    pub elevated: bool,
}

impl CallerPrivilege {
    /// A caller with an elevated Administrators token.
    pub const ELEVATED: Self = Self { elevated: true };
    /// A caller without elevation (or whose privilege is unknown).
    pub const UNPRIVILEGED: Self = Self { elevated: false };
}

/// Engine-side handler invoked by [`Session`] for authenticated requests.
pub trait RequestHandler: Send + Sync {
    fn daemon_version(&self) -> String;
    fn capabilities(&self) -> Vec<String>;
    /// Called once after a successful hello; the returned guard is dropped when the session ends.
    fn register_client(&self, client: &ClientInfo) -> Box<dyn Any + Send>;
    /// Every method except `daemon.hello` and `events.subscribe`. May block up to ~2 s (wait options).
    fn handle(&self, client: &ClientInfo, request: Request) -> Result<Response>;
    /// [`RequestHandler::handle`] with the caller's privilege. Handlers that check
    /// privilege (or wrap one that does) override it; the default ignores it.
    fn handle_as(
        &self,
        client: &ClientInfo,
        privilege: CallerPrivilege,
        request: Request,
    ) -> Result<Response> {
        let _ = privilege;
        self.handle(client, request)
    }
}

/// Outcome of handling one request in [`Session::handle`].
#[derive(Debug)]
pub enum SessionReply {
    /// Normal JSON-RPC response.
    Response(Response),
    /// Response to `events.subscribe`, with the filtered list of event names to attach.
    Subscribe {
        events: Vec<String>,
        response: Response,
    },
}

/// Per-connection IPC session enforcing the `daemon.hello` handshake and `events.subscribe`.
pub struct Session {
    client: Option<ClientInfo>,
    _guard: Option<Box<dyn Any + Send>>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    /// Create a new unauthenticated session.
    pub fn new() -> Self {
        Self {
            client: None,
            _guard: None,
        }
    }

    /// Return the authenticated client identity, if `daemon.hello` has succeeded.
    pub fn client(&self) -> Option<&ClientInfo> {
        self.client.as_ref()
    }

    /// Return `true` once `daemon.hello` has completed.
    pub fn is_ready(&self) -> bool {
        self.client.is_some()
    }

    /// Process one decoded [`Request`] against `handler` with an unknown (unprivileged)
    /// caller.
    pub fn handle(
        &mut self,
        handler: &dyn RequestHandler,
        request: Request,
    ) -> Result<SessionReply> {
        self.handle_as(handler, request, CallerPrivilege::UNPRIVILEGED)
    }

    /// Process one decoded [`Request`] against `handler` on behalf of a caller with
    /// `privilege`.
    pub fn handle_as(
        &mut self,
        handler: &dyn RequestHandler,
        request: Request,
        privilege: CallerPrivilege,
    ) -> Result<SessionReply> {
        match request {
            Request::Hello(params) => self.handle_hello(handler, params),
            other => {
                let Some(client) = self.client.as_ref() else {
                    return Err(Error::invalid_params(
                        "daemon.hello must be the first request on a connection",
                    )
                    .with_reason("handshake_required"));
                };
                match other {
                    Request::EventsSubscribe(params) => Ok(handle_subscribe(params)),
                    req => {
                        let response = handler.handle_as(client, privilege, req)?;
                        Ok(SessionReply::Response(response))
                    }
                }
            }
        }
    }

    fn handle_hello(
        &mut self,
        handler: &dyn RequestHandler,
        params: HelloParams,
    ) -> Result<SessionReply> {
        if self.client.is_some() {
            return Err(Error::invalid_params(
                "daemon.hello has already been completed on this connection",
            ));
        }

        if params.protocol < PROTOCOL_VERSION {
            return Err(Error::unsupported(format!(
                "unsupported protocol version {}",
                params.protocol
            ))
            .with_reason("protocol_version")
            .with_hint(format!(
                "Supported protocol versions: min {PROTOCOL_VERSION}, max {PROTOCOL_VERSION}."
            )));
        }
        let negotiated = params.protocol.min(PROTOCOL_VERSION);

        validate_client_name(&params.client.name)?;
        let kind: ClientKind = params.client.kind.parse()?;

        let info = ClientInfo {
            name: params.client.name,
            kind,
        };
        let guard = handler.register_client(&info);
        self.client = Some(info);
        self._guard = Some(guard);

        let result = HelloResult {
            protocol: negotiated,
            daemon_version: handler.daemon_version(),
            capabilities: handler.capabilities(),
        };
        Ok(SessionReply::Response(Response::Hello(result)))
    }
}

fn validate_client_name(name: &str) -> Result<()> {
    let char_count = name.chars().count();
    if !(1..=64).contains(&char_count) {
        return Err(Error::invalid_params(
            "invalid client.name: must be between 1 and 64 characters",
        ));
    }
    if name.chars().any(char::is_control) {
        return Err(Error::invalid_params(
            "invalid client.name: must not contain control characters",
        ));
    }
    Ok(())
}

fn handle_subscribe(params: SubscribeParams) -> SessionReply {
    let default_list = params.events.is_none();
    let events: Vec<String> = match params.events {
        None => EVENT_NAMES.iter().map(|&s| s.to_owned()).collect(),
        Some(requested) => {
            let mut out = Vec::new();
            for name in requested {
                if EVENT_NAMES.contains(&name.as_str()) && !out.contains(&name) {
                    out.push(name);
                }
            }
            out
        }
    };
    let response = Response::Subscribe(SubscribeResult {
        subscribed: events.clone(),
    });
    // Volatile readings are opt-in: a subscription that named no events gets only the
    // non-volatile `property.changed` (add-device-capabilities design D5).
    let events = if default_list {
        events
            .into_iter()
            .map(|e| {
                if e == PROPERTY_CHANGED {
                    PROPERTY_CHANGED_NON_VOLATILE.to_owned()
                } else {
                    e
                }
            })
            .collect()
    } else {
        events
    };
    SessionReply::Subscribe { events, response }
}
