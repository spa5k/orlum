// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `Daemon::start`: the startup sequence shared by the service and `orlumd run` (design D10),
//! the host-event loop and graceful shutdown.

use std::sync::Arc;
use std::time::Duration;

use orlum_core::logging::{self, LogGuard, LogOptions};
use orlum_core::paths::{Paths, Scope};
use orlum_core::{Error, ErrorCode, Result};
use orlum_engine::config::{self, EngineConfig};
use orlum_engine::hooks::{EffectProvider, StatePersistence};
use orlum_engine::ownership::{OwnershipGuard, OwnershipMode};
use orlum_engine::persist::{ProfileStore, ProfilesHandler, StateFileStore};
use orlum_engine::{Engine, EngineOptions, HostMode};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

#[cfg(windows)]
use crate::security::SecurityAttrs;
#[cfg(windows)]
use crate::server::{self, PipeListener};
#[cfg(unix)]
use crate::unix_server::{self, SocketListener};

/// Bound for on-exit behavior, provider flush and device close.
pub const SHUTDOWN_DEADLINE: Duration = Duration::from_secs(3);

/// Which host runs the daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DaemonMode {
    /// The `Orlum` Windows service (`%ProgramData%`, service pipe DACL, no console log).
    Service,
    /// `orlumd run` (`%LOCALAPPDATA%`, owner-only pipe DACL, stderr log).
    Run,
}

impl DaemonMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Service => "service",
            Self::Run => "run",
        }
    }
}

/// Options for [`Daemon::start`].
#[derive(Debug, Clone)]
pub struct DaemonOptions {
    pub mode: DaemonMode,
    /// `--virtual`: enable the virtual bus regardless of configuration.
    pub virtual_devices: bool,
    /// `--log-level`: overrides `ORLUM_LOG` and `[daemon] log_level`.
    pub log_level: Option<String>,
    /// Test instance (`--instance`); `None` falls back to `ORLUM_INSTANCE`.
    pub instance: Option<String>,
    /// Install the global `tracing` subscriber. Set to `false` when the host process already
    /// initialized logging (in-process use from tests or dev tools).
    pub init_logging: bool,
    /// Explicit data root; `None` resolves it from the mode (`ORLUM_HOME` overrides).
    pub data_root: Option<std::path::PathBuf>,
}

impl DaemonOptions {
    pub fn new(mode: DaemonMode) -> Self {
        Self {
            mode,
            virtual_devices: false,
            log_level: None,
            instance: None,
            init_logging: true,
            data_root: None,
        }
    }
}

/// Events from the host (SCM control handler, console signals, power notifications).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostEvent {
    Stop,
    Shutdown,
    Suspend,
    Resume,
    DisplayOn,
    SessionChange { session_id: u32, reason: u32 },
}

/// Sender half of the host-event channel.
pub type HostEventSender = mpsc::UnboundedSender<HostEvent>;
/// Receiver half of the host-event channel.
pub type HostEventReceiver = mpsc::UnboundedReceiver<HostEvent>;

/// Create the host-event channel.
pub fn host_events() -> (HostEventSender, HostEventReceiver) {
    mpsc::unbounded_channel()
}

/// A running daemon: ownership mutex held, pipe bound and accepting, engine started.
pub struct Daemon {
    engine: Arc<Engine>,
    pipe_name: String,
    paths: Paths,
    mode: DaemonMode,
    stop_tx: watch::Sender<bool>,
    accept: Option<JoinHandle<()>>,
    ownership: Option<OwnershipGuard>,
    // Dropped last so shutdown messages are flushed to the log file.
    _log: Option<LogGuard>,
}

impl Daemon {
    /// Run the startup sequence. Must be called inside a multi-threaded tokio runtime.
    ///
    /// Order: paths and config, logging, ownership mutex, first pipe instance, accept loop,
    /// engine build and start (scan). A failure before the pipe exists opens no device.
    #[expect(
        clippy::unused_async,
        reason = "public API: being async keeps callers inside the tokio runtime that the accept loop and engine spawn onto"
    )]
    pub async fn start(opts: DaemonOptions) -> Result<Self> {
        // Off Windows the daemon always runs as its user (add-macos-app D1).
        #[cfg(not(windows))]
        if opts.mode == DaemonMode::Service {
            return Err(Error::unsupported(
                "the service mode exists only on Windows",
            )
            .with_hint("run the daemon with `orlumd run`, or install the launchd agent with `orlumd install`"));
        }
        let instance = resolve_instance(opts.instance.as_deref())?;
        let paths = match &opts.data_root {
            Some(root) => Paths::from_root(root.clone()),
            None => Paths::resolve(match opts.mode {
                DaemonMode::Service => Scope::Service,
                DaemonMode::Run => Scope::User,
            })?,
        };
        let (config, warnings) = config::load(&paths.config_file());

        let log = if opts.init_logging {
            // Precedence: --log-level, then ORLUM_LOG (read by `logging::init`), then
            // `[daemon] log_level`.
            let env_set = std::env::var("ORLUM_LOG").is_ok_and(|v| !v.trim().is_empty());
            let level = opts
                .log_level
                .clone()
                .or_else(|| (!env_set).then(|| config.daemon.log_level.clone()));
            #[cfg(windows)]
            let console = opts.mode == DaemonMode::Run;
            // Under launchd stderr is `launchd.log`, which nothing rotates: log to files only.
            #[cfg(not(windows))]
            let console = opts.mode == DaemonMode::Run
                && std::env::var_os("ORLUM_AGENT").is_none_or(|v| v.is_empty());
            Some(logging::init(LogOptions {
                app: "orlumd",
                console,
                file: true,
                logs_dir: Some(paths.logs_dir()),
                level,
            })?)
        } else {
            None
        };

        #[cfg(windows)]
        let pipe_name = orlum_client::pipe_name::pipe_name(instance.as_deref());
        // The socket path (design D3); it does not follow the data root.
        #[cfg(unix)]
        let pipe_name = orlum_client::pipe_name::endpoint(instance.as_deref())?;
        tracing::info!(
            version = orlum_core::version::VERSION_STRING.as_str(),
            pid = std::process::id(),
            mode = opts.mode.as_str(),
            pipe = %pipe_name,
            data_dir = %paths.root().display(),
            "orlumd starting"
        );
        // Warnings logged by `config::load` before the subscriber existed are repeated here.
        for w in &warnings {
            tracing::warn!(code = %w.code, "{}", w.message);
        }

        match Self::start_inner(&opts, instance, paths, config, warnings, pipe_name) {
            Ok(mut daemon) => {
                daemon._log = log;
                Ok(daemon)
            }
            Err(e) => {
                tracing::error!(
                    code = ?e.code(),
                    hint = e.hint().unwrap_or(""),
                    "startup failed: {e}"
                );
                Err(e)
            }
        }
    }

    fn start_inner(
        opts: &DaemonOptions,
        instance: Option<String>,
        paths: Paths,
        config: EngineConfig,
        warnings: Vec<orlum_proto::types::Warning>,
        pipe_name: String,
    ) -> Result<Self> {
        // 2. Hardware ownership.
        let ownership_mode = match opts.mode {
            DaemonMode::Service => OwnershipMode::Service,
            DaemonMode::Run => OwnershipMode::User,
        };
        let ownership = OwnershipGuard::acquire(ownership_mode, instance.as_deref())
            .map_err(|e| describe_conflict(e, instance.as_deref(), &pipe_name))?;

        // 3. First pipe instance (squatting check). The guard is released on error by drop.
        #[cfg(windows)]
        let security = match opts.mode {
            DaemonMode::Service => SecurityAttrs::service_pipe()?,
            DaemonMode::Run => SecurityAttrs::run_mode_pipe()?,
        };
        #[cfg(windows)]
        let (listener, first) = PipeListener::bind(&pipe_name, security)?;
        // 3. The socket (stale-socket handling, design D4). Released on error by drop.
        #[cfg(unix)]
        let listener = SocketListener::bind(std::path::Path::new(&pipe_name))?;

        // 4. Engine (no I/O until `start`), accept loop, then scan.
        let (effects, effect_warnings) = orlum_engine::effect_host::host_from_config(&config);
        let effect_provider: Arc<dyn EffectProvider> = effects;
        let store = StateFileStore::new(paths.state_file());
        store.set_effect_provider(Arc::clone(&effect_provider));
        let persistence: Arc<dyn StatePersistence> = store.clone();
        let engine = Engine::new(EngineOptions {
            mode: match opts.mode {
                DaemonMode::Service => HostMode::Service,
                DaemonMode::Run => HostMode::Run,
            },
            paths: paths.clone(),
            instance,
            virtual_override: opts.virtual_devices,
            daemon_version: env!("CARGO_PKG_VERSION").to_owned(),
            config,
            config_warnings: warnings,
            effect_provider: Some(effect_provider),
            persistence: Some(persistence),
            hue_backend: None,
        });
        for w in effect_warnings {
            engine.add_warning(w);
        }
        {
            let sink = Arc::downgrade(&engine);
            store.set_warning_sink(Box::new(move |w| {
                if let Some(engine) = sink.upgrade() {
                    engine.add_warning(w);
                }
            }));
        }
        let handler =
            ProfilesHandler::new(Arc::clone(&engine), ProfileStore::new(paths.profiles_dir()));

        let (stop_tx, stop_rx) = watch::channel(false);
        #[cfg(windows)]
        let accept = tokio::spawn(server::accept_loop(
            listener,
            first,
            Arc::clone(&engine),
            handler,
            stop_rx,
        ));
        #[cfg(unix)]
        let accept = tokio::spawn(unix_server::accept_loop(
            listener,
            Arc::clone(&engine),
            handler,
            stop_rx,
        ));
        tracing::info!(pipe = %pipe_name, "accepting connections");

        engine.start();

        Ok(Self {
            engine,
            pipe_name,
            paths,
            mode: opts.mode,
            stop_tx,
            accept: Some(accept),
            ownership: Some(ownership),
            _log: None,
        })
    }

    pub fn engine(&self) -> &Arc<Engine> {
        &self.engine
    }

    pub fn pipe_name(&self) -> &str {
        &self.pipe_name
    }

    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    pub fn mode(&self) -> DaemonMode {
        self.mode
    }

    /// Apply one non-stop host event to the engine.
    pub async fn apply(&self, event: HostEvent) {
        let engine = Arc::clone(&self.engine);
        let task = tokio::task::spawn_blocking(move || match event {
            HostEvent::Suspend => engine.suspend(),
            HostEvent::Resume => engine.resume(),
            HostEvent::DisplayOn => {
                tracing::info!("console display on");
                engine.resume();
            }
            HostEvent::SessionChange { session_id, reason } => {
                engine.session_changed(session_id, reason);
            }
            HostEvent::Stop | HostEvent::Shutdown => {}
        });
        let _ = task.await;
    }

    /// Process host events until `Stop`/`Shutdown` (or every sender is dropped), call
    /// `on_stopping` (the service reports `StopPending` there), then shut down gracefully.
    pub async fn run(self, mut events: HostEventReceiver, on_stopping: impl FnOnce()) {
        loop {
            match events.recv().await {
                None => break,
                Some(ev @ (HostEvent::Stop | HostEvent::Shutdown)) => {
                    tracing::info!(event = ?ev, "stop requested");
                    break;
                }
                Some(ev) => {
                    tracing::debug!(event = ?ev, "host event");
                    self.apply(ev).await;
                }
            }
        }
        on_stopping();
        self.shutdown().await;
    }

    /// Graceful shutdown: stop accepting and close every connection, then on-exit behavior,
    /// provider flush and device close (bounded to 3 s), then release the ownership mutex.
    pub async fn shutdown(mut self) {
        tracing::info!("shutting down");
        let _ = self.stop_tx.send(true);
        if let Some(accept) = self.accept.take() {
            let _ = accept.await;
        }
        let engine = Arc::clone(&self.engine);
        let _ = tokio::task::spawn_blocking(move || engine.shutdown(SHUTDOWN_DEADLINE)).await;
        drop(self.ownership.take());
        tracing::info!("orlumd stopped");
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.stop_tx.send(true);
    }
}

fn resolve_instance(flag: Option<&str>) -> Result<Option<String>> {
    let instance = match flag {
        Some(i) => Some(i.to_owned()),
        None => orlum_client::pipe_name::instance_from_env()?,
    };
    if let Some(i) = &instance {
        config::validate_instance(i)
            .map_err(|e| Error::usage(e.to_string()).with_hint(e.hint().unwrap_or_default()))?;
    }
    Ok(instance)
}

/// Make an ownership conflict name its holder: the running service, or a daemon on our pipe.
#[cfg(windows)]
fn describe_conflict(e: Error, instance: Option<&str>, pipe_name: &str) -> Error {
    if e.code() != ErrorCode::OwnershipConflict {
        return e;
    }
    if instance.is_none()
        && let orlum_client::scm::ServiceState::Running { pid } = orlum_client::scm::query_service()
    {
        return Error::ownership_conflict(format!(
            "the Orlum service (pid {pid}) owns the hardware"
        ))
        .with_hint("stop the service with `orlumd stop` from an elevated prompt");
    }
    if let Some(pid) = server::pipe_server_pid(pipe_name) {
        return Error::ownership_conflict(format!(
            "an Orlum daemon is already running (pid {pid}) on {pipe_name}"
        ))
        .with_hint("stop that daemon first (Ctrl+C in its console)");
    }
    Error::ownership_conflict("another Orlum process owns the hardware")
        .with_hint("stop the other Orlum process (for example `orlum --standalone watch`) first")
}

/// Make an ownership conflict name its holder: a daemon on our socket, or another process.
#[cfg(unix)]
fn describe_conflict(e: Error, instance: Option<&str>, socket: &str) -> Error {
    if e.code() != ErrorCode::OwnershipConflict {
        return e;
    }
    if unix_server::socket_in_use(std::path::Path::new(socket)) {
        let hint = if instance.is_none() && cfg!(target_os = "macos") {
            "stop it with `orlumd stop` (the launchd agent) or Ctrl+C in its terminal"
        } else {
            "stop that daemon first (Ctrl+C in its terminal)"
        };
        return Error::ownership_conflict(format!(
            "an Orlum daemon is already running on {socket}"
        ))
        .with_hint(hint);
    }
    Error::ownership_conflict("another Orlum process owns the hardware")
        .with_hint("stop the other Orlum process (for example `orlum --standalone watch`) first")
}
