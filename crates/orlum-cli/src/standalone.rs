// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Reusable in-process engine construction for `--standalone` (and future embedded hosts).

use std::sync::Arc;
use std::time::Duration;

use orlum_client::Client;
use orlum_client::pipe_name::{instance_from_env, validate_instance};
use orlum_core::paths::{Paths, Scope};
use orlum_core::{Error, ErrorCode, Result};
use orlum_engine::config::{self, OnExitConfig};
use orlum_engine::hooks::EffectProvider;
use orlum_engine::ownership::{OwnershipGuard, OwnershipMode};
use orlum_engine::persist::{ProfileStore, ProfilesHandler};
use orlum_engine::{Engine, EngineOptions, HostMode, WAIT_SCAN_BOUND};
use orlum_proto::RequestHandler;
use orlum_proto::types::{ClientInfo, ClientKind};

/// How long a standalone engine may take to close its devices on exit.
const SHUTDOWN_BOUND: Duration = Duration::from_secs(3);

/// Options for starting an in-process standalone engine.
#[derive(Debug, Clone)]
pub(crate) struct StandaloneOptions {
    /// Optional explicit `--instance` name (`None` falls back to `ORLUM_INSTANCE`).
    pub instance: Option<String>,
    /// Whether `--virtual` was specified.
    pub virtual_override: bool,
    /// Client identity used for the embedded session handshake.
    pub client_name: String,
    pub client_kind: ClientKind,
}

impl StandaloneOptions {
    /// Options for the `orlum` binary (`cli:orlum-cli` attribution).
    pub(crate) fn cli(instance: Option<String>, virtual_override: bool) -> Self {
        Self {
            instance,
            virtual_override,
            client_name: "orlum-cli".to_owned(),
            client_kind: ClientKind::Cli,
        }
    }
}

/// A running in-process engine with its hardware ownership guard and embedded client.
pub(crate) struct StandaloneEngine {
    pub engine: Arc<Engine>,
    pub guard: OwnershipGuard,
    pub client: Client,
    /// The request handler behind `client` (engine plus profiles), for other embedded front ends.
    pub handler: Arc<dyn RequestHandler>,
}

impl StandaloneEngine {
    /// Stop any running effects, close device handles cleanly, and release hardware ownership.
    ///
    /// Standalone never applies on-exit behavior: the engine is built with `on_exit = keep`, so
    /// closing only releases handles (static colors and hardware modes stay on the devices).
    pub(crate) fn shutdown(self) {
        self.engine.shutdown(SHUTDOWN_BOUND);
        drop(self.client);
        drop(self.engine);
        drop(self.guard);
    }
}

/// Acquire hardware ownership, start the embedded engine, wait for the initial scan, and
/// connect an embedded [`Client`].
pub(crate) async fn start(opts: StandaloneOptions) -> Result<StandaloneEngine> {
    let instance = resolve_instance(opts.instance)?;
    let guard = acquire_ownership(instance.as_deref())?;

    let paths = Paths::resolve(Scope::User)?;
    let (mut config, config_warnings) = config::load(&paths.config_file());
    // A standalone command exits without applying on-exit behavior, whatever config.toml says.
    config.on_exit = OnExitConfig::default();

    // Standalone never installs state persistence: `state.toml` is neither read nor written.
    let (effects, effect_warnings) = orlum_engine::effect_host::host_from_config(&config);
    let effect_provider: Arc<dyn EffectProvider> = effects;
    let profiles = ProfileStore::new(paths.profiles_dir());
    let engine = Engine::new(EngineOptions {
        mode: HostMode::Standalone,
        paths,
        instance,
        virtual_override: opts.virtual_override,
        daemon_version: env!("CARGO_PKG_VERSION").to_owned(),
        config,
        config_warnings,
        effect_provider: Some(effect_provider),
        persistence: None,
        hue_backend: None,
    });
    for w in effect_warnings {
        engine.add_warning(w);
    }
    engine.start();

    let scan_engine = Arc::clone(&engine);
    tokio::task::spawn_blocking(move || scan_engine.wait_scan(WAIT_SCAN_BOUND))
        .await
        .map_err(|e| Error::internal("initial device scan failed").with_source(e))?;

    let handler: Arc<dyn RequestHandler> = ProfilesHandler::new(Arc::clone(&engine), profiles);
    let rpc = Arc::clone(&handler);
    let client = Client::embedded(
        handler,
        ClientInfo {
            name: opts.client_name,
            kind: opts.client_kind,
            connection: 0,
        },
    )
    .await?;

    Ok(StandaloneEngine {
        engine,
        guard,
        client,
        handler: rpc,
    })
}

/// Resolve and validate `--instance`, falling back to `ORLUM_INSTANCE`.
pub(crate) fn resolve_instance(explicit: Option<String>) -> Result<Option<String>> {
    match explicit {
        Some(name) => {
            validate_instance(&name)?;
            Ok(Some(name))
        }
        None => instance_from_env(),
    }
}

fn acquire_ownership(instance: Option<&str>) -> Result<OwnershipGuard> {
    OwnershipGuard::acquire(OwnershipMode::User, instance).map_err(|err| {
        if err.code() == ErrorCode::OwnershipConflict {
            ownership_conflict_error(instance)
        } else {
            err
        }
    })
}

fn ownership_conflict_error(instance: Option<&str>) -> Error {
    let err = Error::ownership_conflict("another Orlum process already owns the hardware");
    if let Some(i) = instance {
        return err.with_hint(format!(
            "Drop `--standalone` to use the running daemon (for example `orlumd run --virtual --instance {i}`), or stop that process first."
        ));
    }
    #[cfg(windows)]
    {
        use orlum_client::scm::{ServiceState, query_service};

        if let ServiceState::Running { pid } = query_service() {
            return Error::ownership_conflict(format!(
                "the Orlum service (pid {pid}) already owns the hardware"
            ))
            .with_hint("Drop `--standalone` to run this command against the running daemon.");
        }
    }
    err.with_hint(
        "Drop `--standalone` to use the running daemon, or stop the other Orlum process first.",
    )
}
