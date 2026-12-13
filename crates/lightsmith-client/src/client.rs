// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! `Client`: typed calls over the pipe or the embedded backend.

use std::sync::Arc;
use std::time::Duration;

use lightsmith_core::{DeviceId, Error, Result};
use lightsmith_proto::PROTOCOL_VERSION;
use lightsmith_proto::session::RequestHandler;
use lightsmith_proto::types::{
    ClientInfo, ClientKind, ConflictsParams, ConflictsResult, DevicesGetParams, DevicesGetResult,
    DevicesListParams, DevicesListResult, DevicesRescanParams, DevicesRescanResult,
    EffectsListParams, EffectsListResult, HelloResult, HueBridgesResult, HueDiscoverParams,
    HueForarParams, HueForgetResult, HueListParams, HuePairParams, HuePairResult, MutationResult,
    Notification, OffParams, ProfilesDeleteParams, ProfilesDeleteResult, ProfilesListParams,
    ProfilesListResult, ProfilesLoadParams, ProfilesSaveParams, ProfilesSaveResult,
    PropertiesGetParams, PropertiesGetResult, PropertiesSetParams, Request, SetColorParams,
    SetEffectParams, SetModeParams, StateGetParams, StateGetResult, StatusParams, StatusResult,
    SubscribeParams, SubscribeResult,
};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::sync::mpsc;

use crate::embedded::Embedded;
use crate::pipe::PipeConn;

/// Options for [`Client::connect`].
#[derive(Debug, Clone)]
pub struct ConnectOptions {
    /// Test instance; `None` falls back to `LIGHTSMITH_INSTANCE`, then the default pipe.
    pub instance: Option<String>,
    pub client_name: String,
    pub client_kind: ClientKind,
    /// How long to keep retrying a busy pipe.
    pub connect_timeout: Duration,
    /// How long to wait for each response.
    pub request_timeout: Duration,
}

impl Default for ConnectOptions {
    fn default() -> Self {
        Self {
            instance: None,
            client_name: "lightsmith-client".into(),
            client_kind: ClientKind::Other,
            connect_timeout: Duration::from_secs(2),
            request_timeout: Duration::from_secs(5),
        }
    }
}

enum Backend {
    Pipe(Arc<PipeConn>),
    Embedded(Embedded),
}

/// A connection to the daemon (pipe) or to an in-process engine (embedded).
pub struct Client {
    backend: Backend,
    hello: HelloResult,
}

impl Client {
    /// Connect to `\\.\pipe\lightsmith[-instance]`, verify the server, then run `daemon.hello`.
    pub async fn connect(opts: ConnectOptions) -> Result<Client> {
        let instance = match opts.instance.clone() {
            Some(i) => {
                crate::pipe_name::validate_instance(&i)?;
                Some(i)
            }
            None => crate::pipe_name::instance_from_env()?,
        };
        Self::connect_pipe(instance, opts).await
    }

    #[cfg(windows)]
    async fn connect_pipe(instance: Option<String>, opts: ConnectOptions) -> Result<Client> {
        let pipe = crate::pipe::open(instance.as_deref(), opts.connect_timeout).await?;
        let conn = PipeConn::start(pipe, opts.request_timeout);
        let hello = Request::Hello(lightsmith_proto::types::HelloParams {
            protocol: PROTOCOL_VERSION,
            client: lightsmith_proto::types::HelloClient {
                name: opts.client_name.clone(),
                kind: opts.client_kind.as_str().to_owned(),
            },
        });
        let hello: HelloResult = decode(conn.request(&hello).await?)?;
        if hello.protocol != PROTOCOL_VERSION {
            return Err(Error::unsupported(format!(
                "the daemon negotiated protocol version {}, but this client supports only {PROTOCOL_VERSION}",
                hello.protocol
            ))
            .with_reason("protocol_version")
            .with_hint("install matching versions of the Lightsmith CLI and daemon"));
        }
        Ok(Client {
            backend: Backend::Pipe(Arc::new(conn)),
            hello,
        })
    }

    #[cfg(not(windows))]
    async fn connect_pipe(_instance: Option<String>, _opts: ConnectOptions) -> Result<Client> {
        let _ = PipeConn::start::<tokio::io::DuplexStream>;
        Err(Error::daemon_unavailable(
            "connecting to the Lightsmith daemon is not supported on this platform yet",
        ))
    }

    /// Run an in-process session against `handler` (standalone mode) and perform the hello.
    pub async fn embedded(handler: Arc<dyn RequestHandler>, client: ClientInfo) -> Result<Client> {
        let (embedded, hello) = Embedded::start(handler, client)?;
        Ok(Client {
            backend: Backend::Embedded(embedded),
            hello,
        })
    }

    /// The `daemon.hello` result: negotiated protocol, daemon version, capabilities.
    pub fn hello(&self) -> &HelloResult {
        &self.hello
    }

    pub fn has_capability(&self, name: &str) -> bool {
        self.hello.capabilities.iter().any(|c| c == name)
    }

    pub fn is_embedded(&self) -> bool {
        matches!(self.backend, Backend::Embedded(_))
    }

    /// Send `request` and deserialize its result as `R` (unknown fields are ignored).
    pub async fn call<R: DeserializeOwned>(&self, request: Request) -> Result<R> {
        let value = match &self.backend {
            Backend::Pipe(conn) => conn.request(&request).await?,
            Backend::Embedded(e) => e.request(&request).await?,
        };
        decode(value)
    }

    pub async fn status(&self) -> Result<StatusResult> {
        self.call(Request::Status(StatusParams {})).await
    }

    pub async fn devices_list(&self, p: DevicesListParams) -> Result<DevicesListResult> {
        self.call(Request::DevicesList(p)).await
    }

    pub async fn devices_get(&self, id: &DeviceId) -> Result<DevicesGetResult> {
        self.call(Request::DevicesGet(DevicesGetParams { id: id.clone() }))
            .await
    }

    pub async fn devices_rescan(&self) -> Result<DevicesRescanResult> {
        self.call(Request::DevicesRescan(DevicesRescanParams {}))
            .await
    }

    pub async fn state_get(&self, p: StateGetParams) -> Result<StateGetResult> {
        self.call(Request::StateGet(p)).await
    }

    pub async fn set_color(&self, p: SetColorParams) -> Result<MutationResult> {
        self.call(Request::StateSetColor(p)).await
    }

    pub async fn set_mode(&self, p: SetModeParams) -> Result<MutationResult> {
        self.call(Request::StateSetMode(p)).await
    }

    pub async fn set_effect(&self, p: SetEffectParams) -> Result<MutationResult> {
        self.call(Request::StateSetEffect(p)).await
    }

    pub async fn off(&self, p: OffParams) -> Result<MutationResult> {
        self.call(Request::StateOff(p)).await
    }

    pub async fn effects_list(&self) -> Result<EffectsListResult> {
        self.call(Request::EffectsList(EffectsListParams {})).await
    }

    pub async fn profiles_list(&self) -> Result<ProfilesListResult> {
        self.call(Request::ProfilesList(ProfilesListParams {}))
            .await
    }

    pub async fn profiles_load(&self, p: ProfilesLoadParams) -> Result<MutationResult> {
        self.call(Request::ProfilesLoad(p)).await
    }

    pub async fn profiles_save(&self, p: ProfilesSaveParams) -> Result<ProfilesSaveResult> {
        self.call(Request::ProfilesSave(p)).await
    }

    pub async fn profiles_delete(&self, name: &str) -> Result<()> {
        let _: ProfilesDeleteResult = self
            .call(Request::ProfilesDelete(ProfilesDeleteParams {
                name: name.to_owned(),
            }))
            .await?;
        Ok(())
    }

    /// `properties.get` (add-device-capabilities).
    pub async fn properties_get(&self, p: PropertiesGetParams) -> Result<PropertiesGetResult> {
        self.call(Request::PropertiesGet(p)).await
    }

    /// `properties.set` (add-device-capabilities).
    pub async fn properties_set(&self, p: PropertiesSetParams) -> Result<MutationResult> {
        self.call(Request::PropertiesSet(p)).await
    }

    /// `hue.discover`: Hue bridges on the local network. A discovery can take up to
    /// `timeout_ms` (3000 ms unless given), so the request timeout must cover it.
    pub async fn hue_discover(&self, p: HueDiscoverParams) -> Result<HueBridgesResult> {
        self.call(Request::HueDiscover(p)).await
    }

    /// `hue.pair`: one attempt. Fails with `permission_denied`, reason `link_button_not_pressed`,
    /// until the bridge's link button was pressed; the caller retries.
    pub async fn hue_pair(&self, p: HuePairParams) -> Result<HuePairResult> {
        self.call(Request::HuePair(p)).await
    }

    /// `hue.list`: the bridges the daemon holds a key for.
    pub async fn hue_list(&self) -> Result<HueBridgesResult> {
        self.call(Request::HueList(HueListParams {})).await
    }

    /// `hue.forget`: remove the stored key of a paired bridge.
    pub async fn hue_forget(&self, bridge_id: &str) -> Result<HueForgetResult> {
        self.call(Request::HueForget(HueForarParams {
            bridge_id: bridge_id.to_owned(),
        }))
        .await
    }

    /// `bridge.config` (add-sdk-bridges).
    pub async fn bridge_config(
        &self,
        p: lightsmith_proto::bridge::BridgeConfigParams,
    ) -> Result<lightsmith_proto::bridge::BridgeConfigResult> {
        self.call(Request::BridgeConfig(p)).await
    }

    /// `bridge.attach` (add-sdk-bridges).
    pub async fn bridge_attach(
        &self,
        p: lightsmith_proto::bridge::BridgeAttachParams,
    ) -> Result<lightsmith_proto::bridge::BridgeAttachResult> {
        self.call(Request::BridgeAttach(p)).await
    }

    /// `bridge.poll` (add-sdk-bridges).
    pub async fn bridge_poll(
        &self,
        p: lightsmith_proto::bridge::BridgePollParams,
    ) -> Result<lightsmith_proto::bridge::BridgePollResult> {
        self.call(Request::BridgePoll(p)).await
    }

    /// `bridge.status` (add-sdk-bridges).
    pub async fn bridge_status(&self) -> Result<lightsmith_proto::bridge::BridgeStatusResult> {
        self.call(Request::BridgeStatus(
            lightsmith_proto::bridge::BridgeStatusParams {},
        ))
        .await
    }

    pub async fn conflicts(&self) -> Result<ConflictsResult> {
        self.call(Request::DiagnosticsConflicts(ConflictsParams {}))
            .await
    }

    /// `events.subscribe` (pipe backend only). A later subscribe replaces the earlier stream.
    pub async fn subscribe(&self, events: Option<Vec<String>>) -> Result<EventStream> {
        let conn = match &self.backend {
            Backend::Pipe(conn) => Arc::clone(conn),
            Backend::Embedded(_) => {
                return Err(
                    Error::unsupported("events are not available in standalone mode")
                        .with_hint("connect to the daemon (drop `--standalone`) to watch events"),
                );
            }
        };
        // Attach before sending so no notification after the response is missed.
        let rx = conn.attach_events();
        let result = conn
            .request(&Request::EventsSubscribe(SubscribeParams { events }))
            .await
            .and_then(decode::<SubscribeResult>);
        if let Err(e) = result {
            conn.detach_events();
            return Err(e);
        }
        Ok(EventStream { conn, rx })
    }
}

/// Notifications received after [`Client::subscribe`].
pub struct EventStream {
    conn: Arc<PipeConn>,
    rx: mpsc::UnboundedReceiver<Notification>,
}

impl EventStream {
    /// Next notification; `daemon_unavailable` once the connection is closed.
    pub async fn next(&mut self) -> Result<Notification> {
        match self.rx.recv().await {
            Some(n) => Ok(n),
            None => Err(self.conn.closed_error()),
        }
    }
}

fn decode<R: DeserializeOwned>(value: Value) -> Result<R> {
    serde_json::from_value(value)
        .map_err(|e| Error::internal(format!("unexpected result shape from the daemon: {e}")))
}
