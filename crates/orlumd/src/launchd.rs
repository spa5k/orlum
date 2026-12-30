// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `orlumd install|uninstall|start|stop` on macOS (add-macos-app D1, D2): a per-user launchd
//! agent that runs `orlumd run` from the binary that installed it. No elevation is needed.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use orlum_core::paths::{Paths, Scope};
use orlum_core::{Error, Result};

/// The agent's launchd label.
pub const LABEL: &str = "io.github.spa5k.orlum.daemon";

/// Set in the agent's environment. The daemon then writes its log to the rotating log files
/// only: stderr goes to `launchd.log`, which nothing rotates, so it must stay nearly empty.
pub const AGENT_ENV: &str = "ORLUM_AGENT";

/// How long `install`, `start` and `stop` wait for the daemon to come up or go away.
const WAIT: Duration = Duration::from_secs(10);

/// `~/Library/LaunchAgents/io.github.spa5k.orlum.daemon.plist`.
pub fn plist_path() -> Result<PathBuf> {
    Ok(orlum_core::paths::home_dir()?
        .join("Library/LaunchAgents")
        .join(format!("{LABEL}.plist")))
}

/// Escape `text` for XML character data.
fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// The agent's property list: run `<program> run` at load, restart it after a crash (not
/// after a clean exit), and send its stderr to `log`. [`AGENT_ENV`] tells the daemon that
/// launchd started it. `orlum_home` is passed on as `ORLUM_HOME` when the installing shell
/// had one.
pub fn plist_text(program: &str, log: &str, orlum_home: Option<&str>) -> String {
    let home = orlum_home.map_or_else(String::new, |home| {
        format!(
            "\t\t<key>ORLUM_HOME</key>\n\t\t<string>{}</string>\n",
            xml_escape(home)
        )
    });
    let env = format!(
        "\t<key>EnvironmentVariables</key>\n\t<dict>\n\t\t<key>{AGENT_ENV}</key>\n\t\t<string>1</string>\n{home}\t</dict>\n"
    );
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{label}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{program}</string>
		<string>run</string>
	</array>
{env}	<key>RunAtLoad</key>
	<true/>
	<key>KeepAlive</key>
	<dict>
		<key>SuccessfulExit</key>
		<false/>
	</dict>
	<key>ProcessType</key>
	<string>Interactive</string>
	<key>StandardOutPath</key>
	<string>/dev/null</string>
	<key>StandardErrorPath</key>
	<string>{log}</string>
</dict>
</plist>
"#,
        label = xml_escape(LABEL),
        program = xml_escape(program),
        log = xml_escape(log),
    )
}

/// `gui/<uid>`: the login session's launchd domain.
fn domain() -> String {
    format!("gui/{}", orlum_core::paths::current_uid())
}

/// `gui/<uid>/<label>`.
fn target() -> String {
    format!("{}/{LABEL}", domain())
}

/// Run `launchctl` and return its stdout, or an `internal` error with its stderr.
fn launchctl(args: &[&str]) -> Result<String> {
    let out = Command::new("/bin/launchctl")
        .args(args)
        .output()
        .map_err(|e| Error::internal("cannot run launchctl").with_source(e))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let detail = [stderr.trim(), stdout.trim()]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or("no output");
        Err(Error::internal(format!(
            "`launchctl {}` failed ({}): {detail}",
            args.join(" "),
            out.status
        )))
    }
}

/// What launchd knows about the agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AgentState {
    NotLoaded,
    Loaded { running: bool },
}

fn agent_state() -> AgentState {
    match launchctl(&["print", &target()]) {
        Ok(text) => AgentState::Loaded {
            running: is_running(&text),
        },
        Err(_) => AgentState::NotLoaded,
    }
}

/// Whether `launchctl print` output says the job runs (`state = running`).
fn is_running(print_output: &str) -> bool {
    print_output.lines().any(|l| l.trim() == "state = running")
}

/// Whether the default daemon answers on its socket.
fn daemon_listening() -> bool {
    orlum_client::pipe_name::socket_path(None)
        .is_ok_and(|p| std::os::unix::net::UnixStream::connect(p).is_ok())
}

fn wait_for(mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + WAIT;
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn not_installed() -> Error {
    Error::not_found("the Orlum launchd agent is not installed")
        .with_hint("install it with `orlumd install`")
}

fn path_str(path: &Path) -> Result<&str> {
    path.to_str().ok_or_else(|| {
        Error::internal(format!(
            "the path '{}' is not valid Unicode and cannot go into a property list",
            path.display()
        ))
    })
}

/// Load the agent into the login session; a job still being torn down makes launchd answer
/// with an I/O error for a moment, so retry briefly.
fn bootstrap(plist: &Path) -> Result<()> {
    let domain = domain();
    let plist = path_str(plist)?;
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match launchctl(&["bootstrap", &domain, plist]) {
            Ok(_) => return Ok(()),
            Err(e) if Instant::now() < deadline => {
                tracing::debug!(error = %e, "bootstrap failed; retrying");
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(e) => return Err(e),
        }
    }
}

fn bootout() -> Result<()> {
    launchctl(&["bootout", &target()])?;
    if !wait_for(|| agent_state() == AgentState::NotLoaded) {
        return Err(Error::internal(
            "the Orlum launchd agent did not unload in time",
        ));
    }
    Ok(())
}

fn report_started(log: &Path) {
    if wait_for(daemon_listening) {
        println!("The Orlum daemon is running.");
    } else {
        eprintln!(
            "warning: the Orlum daemon did not answer within {} s; see {}",
            WAIT.as_secs(),
            log.display()
        );
    }
}

fn launchd_log(paths: &Paths) -> PathBuf {
    paths.logs_dir().join("launchd.log")
}

/// One string of the installed property list, by `plutil` key path (`ProgramArguments.0`).
fn plist_value(plist: &Path, key_path: &str) -> Option<String> {
    let out = Command::new("/usr/bin/plutil")
        .args(["-extract", key_path, "raw", "-o", "-"])
        .arg(plist)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&out.stdout)
        .trim_end_matches('\n')
        .to_owned();
    (!value.is_empty()).then_some(value)
}

/// A `*.lock` file in `dir` that another process holds: an Orlum process that still owns the
/// hardware (`orlum --standalone`, a daemon of a test instance).
fn held_lock(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    entries.flatten().map(|entry| entry.path()).find(|path| {
        path.extension().is_some_and(|ext| ext == "lock")
            && std::fs::File::open(path)
                .is_ok_and(|file| matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)))
    })
}

/// `--purge`: delete the standard data directory. It is never taken from `ORLUM_HOME`: that
/// variable can name any folder, and a folder Orlum did not make is not Orlum's to delete.
fn purge(custom_home: Option<&str>) -> Result<()> {
    // On macOS the standard user data directory is also the socket and lock folder.
    let data_dir = orlum_core::paths::runtime_dir()?;
    if let Some(home) = custom_home
        && Path::new(home) != data_dir
    {
        println!(
            "The agent kept its data in {home} (ORLUM_HOME). That folder is not deleted; remove it yourself if you want."
        );
    }
    if let Some(lock) = held_lock(&data_dir) {
        return Err(Error::ownership_conflict(format!(
            "the data directory {} was not deleted: another Orlum process is still running (it holds {})",
            data_dir.display(),
            lock.display()
        ))
        .with_hint("the agent is removed; stop that process, then delete the folder yourself"));
    }
    match std::fs::remove_dir_all(&data_dir) {
        Ok(()) => println!("Deleted the data directory {}.", data_dir.display()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(Error::internal(format!(
                "cannot delete the data directory {}: {e}",
                data_dir.display()
            )));
        }
    }
    Ok(())
}

/// `orlumd install [--force]`: write the plist and load the agent, which starts the daemon.
pub fn install(force: bool) -> Result<()> {
    let plist = plist_path()?;
    if plist.exists() && !force {
        return Err(
            Error::already_exists("the Orlum launchd agent is already installed").with_hint(
                "run `orlumd install --force` to rewrite it, or `orlumd start` to start it",
            ),
        );
    }

    // As invoked, without resolving symbolic links: a link such as Homebrew's `bin/orlumd`
    // keeps working after an upgrade replaces its target.
    let exe = std::env::current_exe()
        .map_err(|e| Error::internal("cannot locate the running executable").with_source(e))?;
    if !exe.is_absolute() {
        return Err(Error::internal(format!(
            "the running executable has a relative path ({})",
            exe.display()
        )));
    }
    let paths = Paths::resolve(Scope::User)?;
    paths.ensure_dirs()?;
    let log = launchd_log(&paths);
    let orlum_home = std::env::var("ORLUM_HOME").ok().filter(|h| !h.is_empty());
    let text = plist_text(path_str(&exe)?, path_str(&log)?, orlum_home.as_deref());

    if agent_state() != AgentState::NotLoaded {
        bootout()?;
    }
    if let Some(dir) = plist.parent() {
        std::fs::create_dir_all(dir).map_err(|e| {
            Error::internal(format!("cannot create {}", dir.display())).with_source(e)
        })?;
    }
    std::fs::write(&plist, text)
        .map_err(|e| Error::internal(format!("cannot write {}", plist.display())).with_source(e))?;
    bootstrap(&plist)?;
    println!(
        "Installed the Orlum launchd agent ({LABEL}); it runs {} at login.",
        exe.display()
    );
    report_started(&log);
    Ok(())
}

/// `orlumd uninstall [--purge]`: unload the agent (stopping the daemon) and remove the plist.
pub fn uninstall(purge: bool) -> Result<()> {
    let plist = plist_path()?;
    let state = agent_state();
    if !plist.exists() && state == AgentState::NotLoaded {
        return Err(not_installed());
    }
    let custom_home = plist_value(&plist, "EnvironmentVariables.ORLUM_HOME");
    if state != AgentState::NotLoaded {
        bootout()?;
    }
    match std::fs::remove_file(&plist) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(
                Error::internal(format!("cannot remove {}", plist.display())).with_source(e),
            );
        }
    }
    println!("Removed the Orlum launchd agent.");

    if purge {
        return self::purge(custom_home.as_deref());
    }
    let data_dir = match custom_home {
        Some(home) => PathBuf::from(home),
        None => orlum_core::paths::runtime_dir()?,
    };
    println!(
        "Kept the data directory {} (use --purge to delete it).",
        data_dir.display()
    );
    Ok(())
}

/// `orlumd start`: load the agent if needed and start the daemon.
pub fn start() -> Result<()> {
    let plist = plist_path()?;
    if !plist.exists() {
        return Err(not_installed());
    }
    if let Some(program) = plist_value(&plist, "ProgramArguments.0")
        && !Path::new(&program).exists()
    {
        return Err(Error::not_found(format!(
            "the Orlum launchd agent points at {program}, which no longer exists"
        ))
        .with_hint(
            "the app or the binary was moved; run `orlumd install --force` from its new place",
        ));
    }
    match agent_state() {
        AgentState::Loaded { running: true } => {
            println!("The Orlum daemon is already running.");
            return Ok(());
        }
        AgentState::Loaded { running: false } => {
            launchctl(&["kickstart", &target()])?;
        }
        // Loading runs it (`RunAtLoad`).
        AgentState::NotLoaded => bootstrap(&plist)?,
    }
    let log = match plist_value(&plist, "StandardErrorPath") {
        Some(log) => PathBuf::from(log),
        None => launchd_log(&Paths::resolve(Scope::User)?),
    };
    report_started(&log);
    Ok(())
}

/// `orlumd stop`: send `SIGTERM` and wait for the daemon to exit. A clean exit is not
/// restarted (`KeepAlive` restarts only after a failure); it starts again at the next login
/// or with `orlumd start`.
pub fn stop() -> Result<()> {
    if !plist_path()?.exists() {
        return Err(not_installed());
    }
    if agent_state() != (AgentState::Loaded { running: true }) {
        println!("The Orlum daemon is already stopped.");
        return Ok(());
    }
    launchctl(&["kill", "SIGTERM", &target()])?;
    let stopped = wait_for(|| agent_state() != AgentState::Loaded { running: true });
    if !stopped {
        return Err(Error::internal(format!(
            "the Orlum daemon did not stop within {} s",
            WAIT.as_secs()
        )));
    }
    println!("The Orlum daemon is stopped.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plist_escapes_paths() {
        let text = plist_text(
            "/Users/a b/Apps & Tools/Orlum.app/Contents/Helpers/orlumd",
            "/Users/a b/Library/Application Support/Orlum/logs/launchd.log",
            None,
        );
        assert!(text.contains(
            "<string>/Users/a b/Apps &amp; Tools/Orlum.app/Contents/Helpers/orlumd</string>"
        ));
        assert!(text.contains("<string>run</string>"));
        assert!(text.contains(&format!("<string>{LABEL}</string>")));
        assert!(text.contains("<key>RunAtLoad</key>\n\t<true/>"));
        assert!(text.contains("<key>SuccessfulExit</key>\n\t\t<false/>"));
        assert!(text.contains(
            "<key>StandardErrorPath</key>\n\t<string>/Users/a b/Library/Application Support/Orlum/logs/launchd.log</string>"
        ));
        assert!(text.contains("<key>ORLUM_AGENT</key>\n\t\t<string>1</string>"));
        assert!(!text.contains("ORLUM_HOME"));
        assert!(!text.contains(" & "));
    }

    #[test]
    fn plist_passes_orlum_home() {
        let text = plist_text("/bin/orlumd", "/tmp/l.log", Some("/tmp/<home>"));
        assert!(text.contains("<key>ORLUM_HOME</key>\n\t\t<string>/tmp/&lt;home&gt;</string>"));
    }

    #[test]
    fn plist_is_well_formed() {
        // plutil ships with macOS; it rejects bad XML and bad plist structure.
        let dir = std::env::temp_dir().join(format!("orlumd-plist-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("t.plist");
        std::fs::write(
            &file,
            plist_text("/a & b/'orlumd\"", "/l <x>.log", Some("/h&")),
        )
        .unwrap();
        let out = Command::new("/usr/bin/plutil")
            .arg("-lint")
            .arg(&file)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        let json = Command::new("/usr/bin/plutil")
            .args(["-extract", "ProgramArguments.0", "raw", "-o", "-"])
            .arg(&file)
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&json.stdout).trim(),
            "/a & b/'orlumd\""
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn installed_plist_values_are_read_back() {
        let dir = std::env::temp_dir().join(format!("orlumd-plist-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("t.plist");
        std::fs::write(&file, plist_text("/a & b/orlumd", "/l.log", Some("/h & x"))).unwrap();
        assert_eq!(
            plist_value(&file, "ProgramArguments.0").as_deref(),
            Some("/a & b/orlumd")
        );
        assert_eq!(
            plist_value(&file, "EnvironmentVariables.ORLUM_HOME").as_deref(),
            Some("/h & x")
        );
        assert_eq!(
            plist_value(&file, "EnvironmentVariables.ORLUM_AGENT").as_deref(),
            Some("1")
        );
        assert_eq!(plist_value(&file, "Missing"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_held_lock_is_found_and_a_free_one_is_not() {
        let dir = std::env::temp_dir().join(format!("orlumd-held-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("orlum-x.lock");
        let file = std::fs::File::create(&path).unwrap();
        assert_eq!(held_lock(&dir), None);
        file.try_lock().unwrap();
        assert_eq!(held_lock(&dir), Some(path));
        drop(file);
        assert_eq!(held_lock(&dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn running_state_is_read_from_print() {
        assert!(is_running("\tstate = running\n\tpid = 42\n"));
        assert!(!is_running("\tstate = not running\n"));
        assert!(!is_running(""));
    }

    #[test]
    fn xml_escape_covers_markup() {
        assert_eq!(
            xml_escape(r#"a&b<c>"d"'e'"#),
            "a&amp;b&lt;c&gt;&quot;d&quot;&apos;e&apos;"
        );
    }
}
