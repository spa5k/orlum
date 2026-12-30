// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `orlum bridge run`: the supervisor (design D1). It loads no SDK and holds no daemon
//! connection. It starts the worker in a kill-on-close job, reads its heartbeat and call
//! breadcrumbs, terminates it when a vendor call or the heartbeat stops for 10 s, and restarts
//! it with backoff. A bridge that crashed or hung twice within 10 minutes is left out.
//!
//! [`Watchdog`] is the pure state machine; [`run`] drives it with a real process.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::{Duration, Instant};

#[cfg(not(windows))]
use orlum_core::Error;
use orlum_core::Result;

use super::RunArgs;

/// A vendor call or the heartbeat may stop this long before the worker is terminated.
pub(super) const HANG_AFTER: Duration = Duration::from_secs(10);
/// Two failures of one bridge within this window leave it out.
pub(super) const FAILURE_WINDOW: Duration = Duration::from_secs(600);
pub(super) const BACKOFF_START: Duration = Duration::from_secs(1);
pub(super) const BACKOFF_MAX: Duration = Duration::from_secs(60);
/// A worker that ran this long resets the backoff.
pub(super) const BACKOFF_RESET_AFTER: Duration = Duration::from_secs(300);
/// A gap this long between two supervisor wake-ups means the machine slept.
const SLEEP_GAP: Duration = Duration::from_secs(5);

/// Something that happened to the worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Event {
    Started,
    /// One line from the worker's stdout.
    Line(String),
    /// Periodic wake-up of the supervisor.
    Tick,
    /// The worker exited (`None`: killed or no exit code).
    Exited(Option<i32>),
}

/// What the supervisor must do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Action {
    None,
    /// Terminate the worker; `culprit` is the bridge that was inside a call.
    Kill {
        culprit: Option<String>,
    },
    /// Start a new worker after `after`, leaving out `without`.
    Restart {
        after: Duration,
        without: Vec<String>,
    },
    /// Stop supervising and exit with this code.
    Exit(i32),
}

/// The supervisor's watchdog and restart policy.
pub(super) struct Watchdog {
    last_heartbeat: Instant,
    last_event: Instant,
    started_at: Instant,
    inside: BTreeMap<String, Instant>,
    failures: BTreeMap<String, VecDeque<Instant>>,
    banned: BTreeSet<String>,
    backoff: Duration,
    killed: Option<Option<String>>,
    stopping: bool,
}

impl Watchdog {
    pub(super) fn new(now: Instant, without: &[String]) -> Self {
        Self {
            last_heartbeat: now,
            last_event: now,
            started_at: now,
            inside: BTreeMap::new(),
            failures: BTreeMap::new(),
            banned: without.iter().cloned().collect(),
            backoff: BACKOFF_START,
            killed: None,
            stopping: false,
        }
    }

    /// Bridges left out of the next worker.
    pub(super) fn banned(&self) -> Vec<String> {
        self.banned.iter().cloned().collect()
    }

    /// Ctrl+C or a session end: the next exit ends the supervisor.
    pub(super) fn stop(&mut self) {
        self.stopping = true;
    }

    pub(super) fn handle(&mut self, now: Instant, ev: Event) -> Action {
        // The machine slept: nothing could run, so no deadline counts the gap.
        if now.saturating_duration_since(self.last_event) >= SLEEP_GAP {
            self.last_heartbeat = now;
            for t in self.inside.values_mut() {
                *t = now;
            }
        }
        self.last_event = now;
        match ev {
            Event::Started => {
                self.last_heartbeat = now;
                self.started_at = now;
                self.inside.clear();
                self.killed = None;
                Action::None
            }
            Event::Line(line) => {
                let line = line.trim();
                if line == "hb" {
                    self.last_heartbeat = now;
                } else if let Some(b) = line.strip_prefix("enter ") {
                    self.inside.insert(b.to_owned(), now);
                } else if let Some(b) = line.strip_prefix("leave ") {
                    self.inside.remove(b);
                }
                Action::None
            }
            Event::Tick => {
                if self.killed.is_some() {
                    return Action::None;
                }
                let hung = self
                    .inside
                    .iter()
                    .find(|(_, t)| now.saturating_duration_since(**t) >= HANG_AFTER)
                    .map(|(b, _)| b.clone());
                if hung.is_some()
                    || now.saturating_duration_since(self.last_heartbeat) >= HANG_AFTER
                {
                    let culprit = hung.or_else(|| self.inside.keys().next().cloned());
                    self.killed = Some(culprit.clone());
                    return Action::Kill { culprit };
                }
                Action::None
            }
            Event::Exited(code) => self.exited(now, code),
        }
    }

    fn exited(&mut self, now: Instant, code: Option<i32>) -> Action {
        let killed = self.killed.take();
        if killed.is_none() {
            match code {
                // Nothing enabled, or stopped on request.
                Some(0) => return Action::Exit(0),
                // The daemon is too old, or the token is elevated: restarting cannot help.
                Some(c @ (super::EXIT_TOO_OLD | 5 | 2)) => return Action::Exit(c),
                _ => {}
            }
        }
        if self.stopping {
            return Action::Exit(0);
        }
        // A hang or crash is attributed to the bridge that was inside a vendor call; an
        // ordinary exit code blames nobody.
        let culprit = blame(killed, code, self.inside.keys().next().map(String::as_str));
        if let Some(b) = culprit {
            let list = self.failures.entry(b.clone()).or_default();
            list.push_back(now);
            while list
                .front()
                .is_some_and(|t| now.saturating_duration_since(*t) > FAILURE_WINDOW)
            {
                list.pop_front();
            }
            if list.len() >= 2 && self.banned.insert(b.clone()) {
                tracing::warn!(bridge = %b, "the vendor SDK crashed or stopped answering twice; leaving it out");
            }
        }
        if now.saturating_duration_since(self.started_at) >= BACKOFF_RESET_AFTER {
            self.backoff = BACKOFF_START;
        }
        let after = self.backoff;
        self.backoff = (self.backoff * 2).min(BACKOFF_MAX);
        self.inside.clear();
        Action::Restart {
            after,
            without: self.banned(),
        }
    }
}

/// Whether a worker exit is a crash: an NTSTATUS error code (0xC0000000 and above, such as
/// an access violation inside a vendor library), or no exit code at all. The worker's own
/// exit codes (1-10) are ordinary exits.
pub(super) fn crashed(code: Option<i32>) -> bool {
    code.is_none_or(|c| u32::from_ne_bytes(c.to_ne_bytes()) >= 0xC000_0000)
}

/// The bridge a worker exit counts against (towards `--without`). After a watchdog kill
/// (`killed` is `Some`): the bridge that hung, else the one inside a call. After a crash:
/// the bridge inside a call. After an ordinary exit: nobody.
pub(super) fn blame(
    killed: Option<Option<String>>,
    code: Option<i32>,
    inside: Option<&str>,
) -> Option<String> {
    match killed {
        Some(culprit) => culprit.or_else(|| inside.map(str::to_owned)),
        None if crashed(code) => inside.map(str::to_owned),
        None => None,
    }
}

#[cfg(windows)]
pub(super) async fn run(args: RunArgs, instance: Option<String>) -> Result<()> {
    imp::run(args, instance).await
}

#[cfg(not(windows))]
#[expect(
    clippy::unused_async,
    reason = "same signature as the Windows bridge host"
)]
pub(super) async fn run(_args: RunArgs, _instance: Option<String>) -> Result<()> {
    Err(Error::unsupported("the bridge host runs on Windows only"))
}

#[cfg(windows)]
mod imp {
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use orlum_core::{Error, Result};
    use orlum_drivers::sdk::host_os::KillOnCloseJob;

    use super::{Action, Event, RunArgs, Watchdog};

    const TICK: Duration = Duration::from_millis(250);
    /// How long the output of an exited worker is read before its exit is handled.
    const EOF_WAIT: Duration = Duration::from_secs(1);
    /// How long a stopping worker may take to release its devices.
    const STOP_GRACE: Duration = Duration::from_secs(8);

    enum Msg {
        Line(String),
        Eof,
    }

    fn spawn(
        args: &RunArgs,
        instance: Option<&str>,
        without: &[String],
        job: &KillOnCloseJob,
    ) -> Result<(Child, mpsc::Receiver<Msg>)> {
        let exe = std::env::current_exe()
            .map_err(|e| Error::internal("cannot locate orlum.exe").with_source(e))?;
        let mut cmd = Command::new(exe);
        cmd.args(["bridge", "run", "--worker"]);
        if args.allow_elevated {
            cmd.arg("--allow-elevated");
        }
        if let Some(i) = instance {
            cmd.args(["--instance", i]);
        }
        for b in without {
            cmd.args(["--without", b]);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let mut child = cmd
            .spawn()
            .map_err(|e| Error::internal("cannot start the bridge worker").with_source(e))?;
        if let Err(e) = job.assign(&child) {
            let _ = child.kill();
            return Err(e);
        }
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| Error::internal("the bridge worker has no stdout"))?;
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("bridge-worker-out".to_owned())
            .spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    match line {
                        Ok(l) => {
                            if tx.send(Msg::Line(l)).is_err() {
                                return;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let _ = tx.send(Msg::Eof);
            })
            .map_err(|e| Error::internal("cannot start a reader thread").with_source(e))?;
        Ok((child, rx))
    }

    pub(super) async fn run(args: RunArgs, instance: Option<String>) -> Result<()> {
        // Every worker lives in this job: when the supervisor dies, so does the worker.
        let job = KillOnCloseJob::new()?;
        let mut dog = Watchdog::new(Instant::now(), &args.without);
        let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
        tokio::spawn(stop_signals(stop_tx));
        let mut without = dog.banned();
        loop {
            let (mut child, rx) = spawn(&args, instance.as_deref(), &without, &job)?;
            tracing::info!(pid = child.id(), ?without, "bridge worker started");
            dog.handle(Instant::now(), Event::Started);
            let mut stop_sent: Option<Instant> = None;
            let action = loop {
                tokio::time::sleep(TICK).await;
                if *stop_rx.borrow() && stop_sent.is_none() {
                    dog.stop();
                    stop_sent = Some(Instant::now());
                }
                while let Ok(msg) = rx.try_recv() {
                    if let Msg::Line(l) = msg {
                        dog.handle(Instant::now(), Event::Line(l));
                    }
                }
                if let Some(status) = child.try_wait().ok().flatten() {
                    // Read what the worker wrote before it exited (an in-flight `leave`)
                    // first, so the exit is not blamed on a bridge that had left its call.
                    let end = Instant::now() + EOF_WAIT;
                    'eof: loop {
                        loop {
                            match rx.try_recv() {
                                Ok(Msg::Line(l)) => {
                                    dog.handle(Instant::now(), Event::Line(l));
                                }
                                Ok(Msg::Eof) | Err(mpsc::TryRecvError::Disconnected) => {
                                    break 'eof;
                                }
                                Err(mpsc::TryRecvError::Empty) => break,
                            }
                        }
                        if Instant::now() >= end {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                    break dog.handle(Instant::now(), Event::Exited(status.code()));
                }
                if stop_sent.is_some_and(|t| t.elapsed() >= STOP_GRACE) {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Action::Exit(0);
                }
                if stop_sent.is_none()
                    && let Action::Kill { culprit } = dog.handle(Instant::now(), Event::Tick)
                {
                    tracing::warn!(?culprit, "bridge worker stopped answering; terminating it");
                    let _ = child.kill();
                }
            };
            match action {
                Action::Exit(0) => return Ok(()),
                Action::Exit(code) => {
                    return Err(match code {
                        super::super::EXIT_TOO_OLD => super::super::too_old(),
                        5 => Error::permission_denied("the bridge worker refused to run elevated"),
                        _ => Error::internal(format!("the bridge worker exited with code {code}")),
                    });
                }
                Action::Restart { after, without: w } => {
                    tracing::warn!(delay_ms = after.as_millis() as u64, without = ?w, "restarting the bridge worker");
                    without = w;
                    let mut stop = stop_rx.clone();
                    tokio::select! {
                        () = tokio::time::sleep(after) => {}
                        _ = stop.wait_for(|s| *s) => return Ok(()),
                    }
                }
                Action::None | Action::Kill { .. } => {}
            }
        }
    }

    /// Ctrl+C, closing the console, sign-out and shutdown all stop the host. The worker gets
    /// the same console events and releases its devices; the supervisor waits for it.
    async fn stop_signals(tx: tokio::sync::watch::Sender<bool>) {
        use tokio::signal::windows;
        let (Ok(mut c), Ok(mut close), Ok(mut logoff), Ok(mut shutdown)) = (
            windows::ctrl_c(),
            windows::ctrl_close(),
            windows::ctrl_logoff(),
            windows::ctrl_shutdown(),
        ) else {
            return;
        };
        tokio::select! {
            _ = c.recv() => {}
            _ = close.recv() => {}
            _ = logoff.recv() => {}
            _ = shutdown.recv() => {}
        }
        let _ = tx.send(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn heartbeat_and_breadcrumbs() {
        let t0 = Instant::now();
        let mut d = Watchdog::new(t0, &[]);
        assert_eq!(d.handle(t0, Event::Started), Action::None);
        // Heartbeats every second keep it alive.
        for i in 1..=20 {
            d.handle(t0 + s(i), Event::Line("hb".into()));
            assert_eq!(d.handle(t0 + s(i), Event::Tick), Action::None);
        }
        // A vendor call that does not return for 10 s.
        d.handle(t0 + s(21), Event::Line("enter icue".into()));
        for i in 22..31 {
            d.handle(t0 + s(i), Event::Line("hb".into()));
            assert_eq!(d.handle(t0 + s(i), Event::Tick), Action::None);
        }
        d.handle(t0 + s(31), Event::Line("hb".into()));
        assert_eq!(
            d.handle(t0 + s(31), Event::Tick),
            Action::Kill {
                culprit: Some("icue".into())
            }
        );
        // The killed worker exits; restart after the first backoff step.
        assert_eq!(
            d.handle(t0 + s(31), Event::Exited(None)),
            Action::Restart {
                after: s(1),
                without: vec![]
            }
        );
    }

    #[test]
    fn heartbeat_stop_kills_without_culprit() {
        let t0 = Instant::now();
        let mut d = Watchdog::new(t0, &[]);
        d.handle(t0, Event::Started);
        for i in 1..10 {
            d.handle(t0 + Duration::from_millis(i * 1000), Event::Tick);
        }
        assert_eq!(
            d.handle(t0 + s(10), Event::Tick),
            Action::Kill { culprit: None }
        );
    }

    #[test]
    fn repeated_hang_leaves_the_bridge_out_and_backoff_doubles() {
        let t0 = Instant::now();
        let mut d = Watchdog::new(t0, &[]);
        let mut now = t0;
        let mut delays = Vec::new();
        for round in 0..3 {
            d.handle(now, Event::Started);
            d.handle(now, Event::Line("enter chroma".into()));
            for _ in 0..10 {
                now += s(1);
                d.handle(now, Event::Line("hb".into()));
                d.handle(now, Event::Tick);
            }
            match d.handle(now, Event::Exited(None)) {
                Action::Restart { after, without } => {
                    delays.push(after);
                    if round == 0 {
                        assert!(without.is_empty());
                    } else {
                        assert_eq!(without, ["chroma"], "second hang within 10 minutes");
                    }
                }
                other => panic!("unexpected {other:?}"),
            }
        }
        assert_eq!(delays, [s(1), s(2), s(4)]);
    }

    #[test]
    fn crash_inside_a_call_is_attributed_and_old_failures_expire() {
        let t0 = Instant::now();
        let mut d = Watchdog::new(t0, &[]);
        d.handle(t0, Event::Started);
        d.handle(t0, Event::Line("enter aura".into()));
        // Access violation: exit code 0xC0000005.
        let r = d.handle(t0, Event::Exited(Some(-1073741819)));
        assert!(matches!(r, Action::Restart { ref without, .. } if without.is_empty()));
        // The next crash comes 11 minutes later: the first one no longer counts.
        let later = t0 + s(660);
        d.handle(later, Event::Started);
        d.handle(later, Event::Line("hb".into()));
        d.handle(later, Event::Line("enter aura".into()));
        let r = d.handle(later, Event::Exited(Some(-1073741819)));
        assert!(
            matches!(r, Action::Restart { ref without, .. } if without.is_empty()),
            "{r:?}"
        );
    }

    #[test]
    fn clean_exits_and_backoff_reset() {
        let t0 = Instant::now();
        let mut d = Watchdog::new(t0, &["aura".into()]);
        assert_eq!(d.banned(), ["aura"]);
        d.handle(t0, Event::Started);
        assert_eq!(
            d.handle(t0, Event::Exited(Some(0))),
            Action::Exit(0),
            "nothing enabled"
        );
        d.handle(t0, Event::Started);
        assert_eq!(
            d.handle(t0, Event::Exited(Some(8))),
            Action::Exit(8),
            "daemon too old"
        );
        // A crash after 5 minutes of running restarts after 1 s again.
        d.handle(t0, Event::Started);
        let _ = d.handle(t0, Event::Exited(Some(1)));
        let start = t0 + s(1);
        d.handle(start, Event::Started);
        let mut now = start;
        while now < start + s(301) {
            now += s(1);
            d.handle(now, Event::Line("hb".into()));
        }
        assert!(
            matches!(d.handle(now, Event::Exited(Some(1))), Action::Restart { after, .. } if after == s(1))
        );
        // Stop requested: the next exit ends the supervisor.
        d.handle(now, Event::Started);
        d.stop();
        assert_eq!(d.handle(now, Event::Exited(Some(1))), Action::Exit(0));
    }

    #[test]
    fn blame_only_hangs_and_crashes() {
        let icue = Some("icue");
        // Watchdog kill: the hung bridge, else the one inside a call.
        assert_eq!(
            blame(Some(Some("chroma".into())), None, icue),
            Some("chroma".into())
        );
        assert_eq!(blame(Some(None), Some(1), icue), Some("icue".into()));
        assert_eq!(blame(Some(None), None, None), None);
        // Crash: NTSTATUS error codes (access violation, stack overflow, fail-fast).
        for code in [0xC000_0005u32, 0xC000_00FD, 0xC000_0409, 0xFFFF_FFFF] {
            let code = i32::from_ne_bytes(code.to_ne_bytes());
            assert!(crashed(Some(code)), "{code:#x}");
            assert_eq!(blame(None, Some(code), icue), Some("icue".into()));
        }
        assert!(crashed(None));
        // Ordinary exits (already_exists, internal, usage, ...) blame nobody.
        for code in 0..=10 {
            assert!(!crashed(Some(code)));
            assert_eq!(blame(None, Some(code), icue), None);
        }
    }

    #[test]
    fn ordinary_exit_inside_a_call_does_not_ban() {
        let t0 = Instant::now();
        let mut d = Watchdog::new(t0, &[]);
        for i in 0..3 {
            let now = t0 + s(i * 10);
            d.handle(now, Event::Started);
            d.handle(now, Event::Line("enter icue".into()));
            match d.handle(now, Event::Exited(Some(9))) {
                Action::Restart { without, .. } => assert!(without.is_empty()),
                other => panic!("unexpected {other:?}"),
            }
        }
    }

    #[test]
    fn sleep_is_not_a_hang() {
        let t0 = Instant::now();
        let mut d = Watchdog::new(t0, &[]);
        d.handle(t0, Event::Started);
        d.handle(t0, Event::Line("enter icue".into()));
        // The machine slept for an hour inside the call: the first wake-up resets the clocks.
        let woke = t0 + s(3600);
        assert_eq!(d.handle(woke, Event::Tick), Action::None);
        assert_eq!(d.handle(woke + s(1), Event::Tick), Action::None);
    }
}
