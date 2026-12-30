// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Daemon runtime entry points: `orlumd run` (foreground) and `orlumd service`.
//!
//! In-process use (tests, dev tools): build a tokio runtime, then
//! `Daemon::start(DaemonOptions { init_logging: false, .. }).await`, create a channel with
//! [`host_events`], and `daemon.run(rx, || {}).await` (send [`HostEvent::Stop`] to end it).

use orlum_core::Result;

pub use crate::daemon::{
    Daemon, DaemonMode, DaemonOptions, HostEvent, HostEventReceiver, HostEventSender,
    SHUTDOWN_DEADLINE, host_events,
};

/// Arguments of `orlumd run`.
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

    use orlum_core::Error;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| Error::internal("cannot start the async runtime").with_source(e))?;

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
    use orlum_core::Error;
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

/// Windows service entry point (`orlumd service`).
#[cfg(windows)]
pub fn service_main() -> Result<()> {
    crate::service::dispatch()
}

/// Foreground run mode on Unix (add-macos-app D8): runs until `SIGINT`, `SIGTERM` or `SIGHUP`,
/// then shuts down gracefully and returns `Ok(())` (exit 0). A wake from sleep reapplies the
/// desired state.
#[cfg(unix)]
pub fn run(args: RunArgs) -> Result<()> {
    use std::time::Duration;

    use orlum_core::Error;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| Error::internal("cannot start the async runtime").with_source(e))?;

    let result = runtime.block_on(async move {
        // Before the daemon starts: a signal during startup must stop it cleanly (on-exit
        // behaviour, socket removed) instead of killing the process.
        let (tx, rx) = host_events();
        spawn_unix_signals(tx.clone())?;
        let daemon = Daemon::start(DaemonOptions {
            virtual_devices: args.virtual_devices,
            log_level: args.log_level,
            instance: args.instance,
            ..DaemonOptions::new(DaemonMode::Run)
        })
        .await?;

        spawn_sleep_watch(tx);
        daemon.run(rx, || {}).await;
        Ok(())
    });
    // Do not wait for blocking tasks a hung device may still occupy.
    runtime.shutdown_timeout(Duration::from_millis(500));
    result
}

#[cfg(unix)]
fn spawn_unix_signals(tx: HostEventSender) -> Result<()> {
    use orlum_core::Error;
    use tokio::signal::unix::{SignalKind, signal};

    let map = |e: std::io::Error| Error::internal(format!("cannot listen for signals: {e}"));
    let mut int = signal(SignalKind::interrupt()).map_err(map)?;
    let mut term = signal(SignalKind::terminate()).map_err(map)?;
    let mut hup = signal(SignalKind::hangup()).map_err(map)?;
    tokio::spawn(async move {
        let what = tokio::select! {
            _ = int.recv() => "SIGINT",
            _ = term.recv() => "SIGTERM",
            _ = hup.recv() => "SIGHUP",
        };
        tracing::info!("{what} received");
        if tx.send(HostEvent::Stop).is_err() {
            return;
        }
        // Keep the handlers installed so a second signal does not kill the process mid-shutdown.
        loop {
            tokio::select! {
                _ = int.recv() => {}
                _ = term.recv() => {}
                _ = hup.recv() => {}
            }
        }
    });
    Ok(())
}

/// How often the sleep watch compares the clocks.
#[cfg(unix)]
const SLEEP_POLL: std::time::Duration = std::time::Duration::from_secs(2);
/// A wall-clock advance this much larger than the monotonic one means the machine slept.
#[cfg(unix)]
const SLEEP_JUMP: std::time::Duration = std::time::Duration::from_secs(5);

/// Whether the wall clock ran ahead of the monotonic clock (which stops during sleep) by more
/// than [`SLEEP_JUMP`]. `wall` is `None` when the wall clock went backwards.
#[cfg(unix)]
fn slept(wall: Option<std::time::Duration>, mono: std::time::Duration) -> bool {
    wall.is_some_and(|w| w.saturating_sub(mono) > SLEEP_JUMP)
}

/// Sleep and wake without IOKit (design D8): compare the wall clock with the monotonic clock
/// every 2 s and send [`HostEvent::Resume`] after a sleep.
#[cfg(unix)]
fn spawn_sleep_watch(tx: HostEventSender) {
    use std::time::{Instant, SystemTime};

    tokio::spawn(async move {
        let mut tick = tokio::time::interval(SLEEP_POLL);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut wall = SystemTime::now();
        let mut mono = Instant::now();
        loop {
            tick.tick().await;
            let (now_wall, now_mono) = (SystemTime::now(), Instant::now());
            if slept(
                now_wall.duration_since(wall).ok(),
                now_mono.duration_since(mono),
            ) {
                tracing::info!("wake from sleep detected; reapplying the desired state");
                if tx.send(HostEvent::Resume).is_err() {
                    return;
                }
            }
            wall = now_wall;
            mono = now_mono;
        }
    });
}

#[cfg(not(any(windows, unix)))]
pub fn run(args: RunArgs) -> Result<()> {
    let _ = args;
    Err(orlum_core::Error::unsupported(
        "the Orlum daemon is not available on this system",
    ))
}

#[cfg(not(windows))]
pub fn service_main() -> Result<()> {
    Err(
        orlum_core::Error::unsupported("the Orlum service is only available on Windows")
            .with_hint("run the daemon with `orlumd run`"),
    )
}

#[cfg(all(test, unix))]
mod tests {
    use std::time::Duration;

    use super::slept;

    #[test]
    fn sleep_is_a_wall_clock_jump() {
        let s = Duration::from_secs;
        assert!(!slept(Some(s(2)), s(2)));
        assert!(!slept(Some(s(7)), s(2)));
        assert!(slept(Some(s(8)), s(2)));
        assert!(slept(Some(s(3600)), s(2)));
        // The wall clock went back (manual change): not a sleep.
        assert!(!slept(None, s(2)));
        // A slow tick on both clocks is not a sleep either.
        assert!(!slept(Some(s(30)), s(30)));
    }
}
