// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Embedded backend (standalone mode): an in-process `Session` against a `RequestHandler`.
//! Requests and responses still go through the wire encoders so wire shapes are exercised.

use std::sync::{Arc, Mutex};

use lightsmith_core::{Error, Result};
use lightsmith_proto::PROTOCOL_VERSION;
use lightsmith_proto::rpc::{RpcId, decode_request, encode_response};
use lightsmith_proto::session::{RequestHandler, Session, SessionReply};
use lightsmith_proto::types::{
    ClientInfo, HelloClient, HelloParams, HelloResult, Request, Response,
};
use serde_json::Value;

use crate::pipe::{encode_request, parse_response};

pub(crate) struct Embedded {
    handler: Arc<dyn RequestHandler>,
    client: ClientInfo,
    /// Holds the registration guard for the client's lifetime.
    _session: Mutex<Session>,
}

impl Embedded {
    pub(crate) fn start(
        handler: Arc<dyn RequestHandler>,
        client: ClientInfo,
    ) -> Result<(Self, HelloResult)> {
        let mut session = Session::new();
        let hello = Request::Hello(HelloParams {
            protocol: PROTOCOL_VERSION,
            client: HelloClient {
                name: client.name.clone(),
                kind: client.kind.as_str().to_owned(),
            },
        });
        let hello = match session.handle(&*handler, hello)? {
            SessionReply::Response(Response::Hello(h)) => h,
            other => {
                return Err(Error::internal(format!(
                    "unexpected reply to daemon.hello: {other:?}"
                )));
            }
        };
        let client = session.client().cloned().unwrap_or(client);
        Ok((
            Self {
                handler,
                client,
                _session: Mutex::new(session),
            },
            hello,
        ))
    }

    pub(crate) async fn request(&self, request: &Request) -> Result<Value> {
        let bytes = encode_request(1, request)?;
        let (id, request) = decode_request(&bytes).map_err(|(_, e)| e)?;
        match request {
            Request::Hello(_) => {
                return Err(Error::invalid_params(
                    "daemon.hello has already been completed on this connection",
                ));
            }
            Request::EventsSubscribe(_) => {
                return Err(Error::unsupported(
                    "events are not available in standalone mode",
                ));
            }
            _ => {}
        }
        let handler = Arc::clone(&self.handler);
        let client = self.client.clone();
        let result = tokio::task::spawn_blocking(move || handler.handle(&client, request))
            .await
            .map_err(|e| Error::internal(format!("request handler failed: {e}")))?;
        let wire = encode_response(id.or(Some(RpcId::Number(1))), &result);
        let value: Value = serde_json::from_slice(&wire)
            .map_err(|e| Error::internal(format!("cannot re-read encoded response: {e}")))?;
        parse_response(value)?.1
    }
}
