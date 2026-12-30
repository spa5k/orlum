// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `orlum bridge autostart enable|disable|status` (design D7): one per-user value under
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` naming `orlum-bridge.exe`. The text
//! of the value is built and read by pure functions; only [`run`] touches the registry.

use std::path::{Path, PathBuf};

use orlum_core::{Error, Result};
use serde::Serialize;

use super::AutostartAction;
use crate::output::Output;

/// Name of the Run value.
pub(super) const VALUE_NAME: &str = "Orlum Bridge";
/// File name of the window-less launcher, next to `orlum.exe`.
pub(super) const LAUNCHER_EXE: &str = "orlum-bridge.exe";

/// The launcher that belongs to the CLI at `cli_exe`.
pub(super) fn launcher_path(cli_exe: &Path) -> PathBuf {
    cli_exe.with_file_name(LAUNCHER_EXE)
}

/// Run value data: the launcher's full path, quoted (paths may contain spaces).
pub(super) fn render_value(launcher: &Path) -> String {
    format!("\"{}\"", launcher.display())
}

/// The program path a Run value starts: the quoted part, or everything up to the first space.
pub(super) fn parse_value(data: &str) -> PathBuf {
    let data = data.trim();
    if let Some(rest) = data.strip_prefix('"') {
        PathBuf::from(rest.split('"').next().unwrap_or_default())
    } else {
        PathBuf::from(data.split(' ').next().unwrap_or_default())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum State {
    Enabled,
    Disabled,
    /// The value names a file that no longer exists.
    Stale,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct AutostartStatus {
    pub state: State,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// Classify the current Run value.
pub(super) fn classify(data: Option<&str>, exists: impl Fn(&Path) -> bool) -> AutostartStatus {
    match data {
        None => AutostartStatus {
            state: State::Disabled,
            value: VALUE_NAME.to_owned(),
            path: None,
        },
        Some(d) => {
            let path = parse_value(d);
            AutostartStatus {
                state: if exists(&path) {
                    State::Enabled
                } else {
                    State::Stale
                },
                value: VALUE_NAME.to_owned(),
                path: Some(path.display().to_string()),
            }
        }
    }
}

fn render(s: &AutostartStatus) -> String {
    match (&s.state, &s.path) {
        (State::Enabled, Some(p)) => format!("Autostart is enabled: {p}"),
        (State::Stale, Some(p)) => format!(
            "Autostart is stale: {p} no longer exists. Run `orlum bridge autostart enable` again, or `disable`."
        ),
        _ => "Autostart is disabled.".to_owned(),
    }
}

#[cfg(windows)]
pub(super) fn run(action: AutostartAction, out: &Output) -> Result<()> {
    use orlum_drivers::sdk::host_os;

    let status = match action {
        AutostartAction::Enable => {
            let cli = std::env::current_exe().map_err(|e| {
                Error::internal("cannot locate the running executable").with_source(e)
            })?;
            let launcher = launcher_path(&cli);
            if !launcher.is_file() {
                return Err(Error::not_found(format!(
                    "{LAUNCHER_EXE} is not next to {}",
                    cli.display()
                ))
                .with_hint(
                    "Reinstall Orlum from a release folder that contains orlum-bridge.exe.",
                ));
            }
            host_os::run_value_set(VALUE_NAME, &render_value(&launcher))?;
            classify(Some(&render_value(&launcher)), Path::is_file)
        }
        AutostartAction::Disable => {
            host_os::run_value_delete(VALUE_NAME)?;
            classify(None, Path::is_file)
        }
        AutostartAction::Status => classify(
            host_os::run_value_get(VALUE_NAME)?.as_deref(),
            Path::is_file,
        ),
    };
    out.emit(&status, &[], || println!("{}", render(&status)));
    Ok(())
}

#[cfg(not(windows))]
pub(super) fn run(_action: AutostartAction, _out: &Output) -> Result<()> {
    Err(Error::unsupported("autostart is available on Windows only"))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Windows paths: on other systems a backslash is part of a file name.
    #[cfg(windows)]
    #[test]
    fn run_value_text() {
        let cli = Path::new(r"C:\Program Files\Orlum\orlum.exe");
        let launcher = launcher_path(cli);
        assert_eq!(
            launcher,
            Path::new(r"C:\Program Files\Orlum\orlum-bridge.exe")
        );
        let value = render_value(&launcher);
        assert_eq!(value, r#""C:\Program Files\Orlum\orlum-bridge.exe""#);
        assert_eq!(parse_value(&value), launcher);
        assert_eq!(
            parse_value(r"C:\x\orlum-bridge.exe --flag"),
            Path::new(r"C:\x\orlum-bridge.exe")
        );
    }

    #[test]
    fn status_enabled_disabled_stale() {
        let value = render_value(Path::new(r"C:\L\orlum-bridge.exe"));
        let s = classify(Some(&value), |_| true);
        assert_eq!(s.state, State::Enabled);
        assert_eq!(s.path.as_deref(), Some(r"C:\L\orlum-bridge.exe"));
        assert_eq!(classify(Some(&value), |_| false).state, State::Stale);
        assert_eq!(classify(None, |_| true).state, State::Disabled);
        assert!(render(&classify(Some(&value), |_| false)).contains("stale"));
    }
}
