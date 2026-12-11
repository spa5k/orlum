// SPDX-License-Identifier: GPL-3.0-or-later
//! Standard data directory resolution, on-demand directory creation, and profile-name validation.

use std::io;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Deployment scope selecting the base data directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    /// Windows service scope (`%ProgramData%\Lightsmith`).
    Service,
    /// Interactive / foreground user scope (`%LOCALAPPDATA%\Lightsmith`).
    User,
}

/// Resolved data directory paths for Lightsmith.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    root: PathBuf,
}

impl Paths {
    /// Resolve standard file locations for `scope`.
    ///
    /// `LIGHTSMITH_HOME` overrides both scopes when set and non-empty.
    pub fn resolve(scope: Scope) -> Result<Self> {
        if let Some(home) = std::env::var_os("LIGHTSMITH_HOME")
            && !home.is_empty()
        {
            return Ok(Self {
                root: PathBuf::from(home),
            });
        }

        #[cfg(windows)]
        {
            match scope {
                Scope::Service => {
                    if let Some(program_data) = std::env::var_os("ProgramData")
                        && !program_data.is_empty()
                    {
                        return Ok(Self {
                            root: PathBuf::from(program_data).join("Lightsmith"),
                        });
                    }
                    Err(Error::internal(
                        "cannot resolve service data directory: neither LIGHTSMITH_HOME nor ProgramData is set",
                    ))
                }
                Scope::User => {
                    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA")
                        && !local_app_data.is_empty()
                    {
                        return Ok(Self {
                            root: PathBuf::from(local_app_data).join("Lightsmith"),
                        });
                    }
                    Err(Error::internal(
                        "cannot resolve user data directory: neither LIGHTSMITH_HOME nor LOCALAPPDATA is set",
                    ))
                }
            }
        }

        #[cfg(not(windows))]
        {
            match scope {
                Scope::Service => Ok(Self {
                    root: PathBuf::from("/var/lib/lightsmith"),
                }),
                Scope::User => {
                    let dirs = directories::ProjectDirs::from("", "Lightsmith", "Lightsmith")
                        .ok_or_else(|| {
                            Error::internal(
                                "cannot resolve user data directory: LIGHTSMITH_HOME and standard user directories are unavailable",
                            )
                        })?;
                    Ok(Self {
                        root: dirs.data_local_dir().to_path_buf(),
                    })
                }
            }
        }
    }

    /// Construct [`Paths`] rooted at an explicit directory.
    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config_file(&self) -> PathBuf {
        self.root.join("config.toml")
    }

    pub fn state_file(&self) -> PathBuf {
        self.root.join("state.toml")
    }

    pub fn profiles_dir(&self) -> PathBuf {
        self.root.join("profiles")
    }

    /// Resolve `<root>/profiles/<name>.toml` after validating `name`.
    pub fn profile_file(&self, name: &str) -> Result<PathBuf> {
        validate_profile_name(name)?;
        Ok(self.profiles_dir().join(format!("{name}.toml")))
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    /// Create the root, `profiles`, and `logs` directories on demand (without setting ACLs).
    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [self.root(), &self.profiles_dir(), &self.logs_dir()] {
            std::fs::create_dir_all(dir).map_err(|err| map_io_error(dir, err))?;
        }
        Ok(())
    }
}

/// Validate a profile name against path traversal, invalid characters, length limits, and
/// Windows reserved device names (`CON`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`, etc.).
pub fn validate_profile_name(name: &str) -> Result<()> {
    if name.is_empty() {
        return Err(Error::invalid_params("profile name cannot be empty"));
    }
    if name.len() > 64 {
        return Err(Error::invalid_params(format!(
            "profile name '{name}' exceeds maximum length of 64 characters"
        )));
    }
    if name.contains("..") || name.contains('/') || name.contains('\\') {
        return Err(Error::invalid_params(format!(
            "profile name '{name}' must not contain path separators or '..'"
        )));
    }

    let bytes = name.as_bytes();
    if !bytes[0].is_ascii_alphanumeric() {
        return Err(Error::invalid_params(format!(
            "profile name '{name}' must start with an ASCII letter or digit"
        ))
        .with_hint(
            "Use 1-64 characters from a-z, 0-9, '-' and '_', starting with a letter or digit.",
        ));
    }
    if !bytes[1..]
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(Error::invalid_params(format!(
            "profile name '{name}' contains invalid characters"
        ))
        .with_hint(
            "Use 1-64 characters from a-z, 0-9, '-' and '_', starting with a letter or digit.",
        ));
    }

    let lower = name.to_ascii_lowercase();
    if WINDOWS_RESERVED_NAMES.contains(&lower.as_str()) {
        return Err(Error::invalid_params(format!(
            "profile name '{name}' is a reserved Windows device name"
        )));
    }

    Ok(())
}

/// Validate and normalize a profile name to lowercase.
pub fn normalize_profile_name(name: &str) -> Result<String> {
    validate_profile_name(name)?;
    Ok(name.to_ascii_lowercase())
}

fn map_io_error(path: &Path, err: io::Error) -> Error {
    let msg = format!("failed to create directory '{}': {err}", path.display());
    if err.kind() == io::ErrorKind::PermissionDenied {
        Error::permission_denied(msg).with_source(err)
    } else {
        Error::internal(msg).with_source(err)
    }
}
