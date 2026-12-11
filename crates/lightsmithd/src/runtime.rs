// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Daemon runtime entry points: `lightsmithd run` (foreground) and `lightsmithd service`.
//!
//! In-process use (tests, dev tools): build a tokio runtime, then
//! `Daemon::start(DaemonOptions { init_logging: false, .. }).await`, create a channel with
//! [`host_events`], and `daemon.run(rx, || {}).await` (send [`HostEvent::Stop`] to end it).

use lightsmith_core::Result;

#[cfg(windows)]
pub use crate::daemon::{
    Daemon, DaemonMode, DaemonOptions, HostEvent, HostEventReceiver, HostEventSender,
    SHUTDOWN_DEADLINE, host_events,
};

/// Arguments of `lightsmithd run`.
#[derive(Debug, Clone, Default)]
pub struct RunArgs {
    pub virtual_devices: bool,
    pub log_level: Option<String>,
    pub instance: Option<String>,
}

/// Foreground run mode: runs until Ctrl+C, Ctrl+Break or console close, then shuts down
/// gracefully and returns `Ok(())` (exit 0).
#[cfg(windows)]
pub fn run(args: RunArgs) -> Result<()> {
    use std::time::Duration;

    use lightsmith_core::Error;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| Error::internal(format!("cannot start the async runtime: {e}")))?;

    let result = runtime.block_on(async move {
        let daemon = Daemon::start(DaemonOptions {
            virtual_devices: args.virtual_devices,
            log_level: args.log_level,
            instance: args.instance,
            ..DaemonOptions::new(DaemonMode::Run)
        })
        .await?;

        let (tx, rx) = host_events();
        spawn_console_signals(tx.clone())?;
        let _power = crate::power::register(tx);
        daemon.run(rx, || {}).await;
        Ok(())
    });
    // Do not wait for blocking tasks a hung device may still occupy.
    runtime.shutdown_timeout(Duration::from_millis(500));
    result
}

#[cfg(windows)]
fn spawn_console_signals(tx: HostEventSender) -> Result<()> {
    use lightsmith_core::Error;
    use tokio::signal::windows::{ctrl_break, ctrl_c, ctrl_close};

    let map = |e: std::io::Error| Error::internal(format!("cannot listen for console events: {e}"));
    let mut c = ctrl_c().map_err(map)?;
    let mut b = ctrl_break().map_err(map)?;
    let mut x = ctrl_close().map_err(map)?;
    tokio::spawn(async move {
        let what = tokio::select! {
            _ = c.recv() => "Ctrl+C",
            _ = b.recv() => "Ctrl+Break",
            _ = x.recv() => "console close",
        };
        tracing::info!("{what} received");
        let _ = tx.send(HostEvent::Stop);
        // Keep the handlers installed so a second signal does not kill the process mid-shutdown.
        loop {
            tokio::select! {
                _ = c.recv() => {}
                _ = b.recv() => {}
                _ = x.recv() => {}
            }
        }
    });
    Ok(())
}

/// Windows service entry point (`lightsmithd service`).
#[cfg(windows)]
pub fn service_main() -> Result<()> {
    crate::service::dispatch()
}

#[cfg(not(windows))]
pub fn run(args: RunArgs) -> Result<()> {
    let _ = args;
    Err(lightsmith_core::Error::unsupported(
        "the Lightsmith daemon is only available on Windows",
    ))
}

#[cfg(not(windows))]
pub fn service_main() -> Result<()> {
    Err(lightsmith_core::Error::unsupported(
        "the Lightsmith service is only available on Windows",
    ))
}
