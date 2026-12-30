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
    /// Windows service scope (`%ProgramData%\Orlum`).
    Service,
    /// Interactive / foreground user scope (`%LOCALAPPDATA%\Orlum`).
    User,
}

/// Resolved data directory paths for Orlum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    root: PathBuf,
}

impl Paths {
    /// Resolve standard file locations for `scope`.
    ///
    /// `ORLUM_HOME` overrides both scopes when set and non-empty.
    pub fn resolve(scope: Scope) -> Result<Self> {
        if let Some(home) = std::env::var_os("ORLUM_HOME")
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
                            root: PathBuf::from(program_data).join("Orlum"),
                        });
                    }
                    Err(Error::internal(
                        "cannot resolve service data directory: neither ORLUM_HOME nor ProgramData is set",
                    ))
                }
                Scope::User => {
                    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA")
                        && !local_app_data.is_empty()
                    {
                        return Ok(Self {
                            root: PathBuf::from(local_app_data).join("Orlum"),
                        });
                    }
                    Err(Error::internal(
                        "cannot resolve user data directory: neither ORLUM_HOME nor LOCALAPPDATA is set",
                    ))
                }
            }
        }

        #[cfg(target_os = "macos")]
        {
            Ok(Self {
                root: macos_root(scope, &home_dir()?),
            })
        }

        #[cfg(all(not(windows), not(target_os = "macos")))]
        {
            match scope {
                Scope::Service => Ok(Self {
                    root: PathBuf::from("/var/lib/orlum"),
                }),
                Scope::User => {
                    let dirs = directories::ProjectDirs::from("", "Orlum", "Orlum")
                        .ok_or_else(|| {
                            Error::internal(
                                "cannot resolve user data directory: ORLUM_HOME and standard user directories are unavailable",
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

/// Name of the data folder under `Application Support` on macOS.
#[cfg(target_os = "macos")]
const MACOS_FOLDER: &str = "Library/Application Support/Orlum";

/// Data root on macOS (design D7): `~/Library/Application Support/Orlum` for the user scope,
/// `/Library/Application Support/Orlum` for the (unused) service scope.
#[cfg(target_os = "macos")]
fn macos_root(scope: Scope, home: &Path) -> PathBuf {
    match scope {
        Scope::Service => Path::new("/").join(MACOS_FOLDER),
        Scope::User => home.join(MACOS_FOLDER),
    }
}

/// The current user's home folder.
#[cfg(target_os = "macos")]
pub fn home_dir() -> Result<PathBuf> {
    directories::BaseDirs::new()
        .map(|b| b.home_dir().to_path_buf())
        // A relative `HOME` would put the socket and the lock under the current folder.
        .filter(|home| home.is_absolute())
        .ok_or_else(|| {
            Error::internal("cannot resolve the user data directory: the home folder is unknown")
        })
}

/// Folder that holds the daemon socket and the hardware ownership lock (design D3, D6).
///
/// It is user-private and never follows `ORLUM_HOME`, so a client finds the daemon without
/// knowing its data root. macOS: `~/Library/Application Support/Orlum`. Other Unix:
/// `$XDG_RUNTIME_DIR/orlum`, else `/tmp/orlum-<uid>`.
#[cfg(unix)]
pub fn runtime_dir() -> Result<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        Ok(macos_root(Scope::User, &home_dir()?))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(other_unix_runtime_dir(
            std::env::var_os("XDG_RUNTIME_DIR").as_deref(),
            current_uid(),
        ))
    }
}

/// `$XDG_RUNTIME_DIR/orlum` when that variable is an absolute path, else `/tmp/orlum-<uid>`.
#[cfg(all(unix, any(test, not(target_os = "macos"))))]
fn other_unix_runtime_dir(xdg_runtime_dir: Option<&std::ffi::OsStr>, uid: u32) -> PathBuf {
    match xdg_runtime_dir.map(Path::new) {
        Some(dir) if dir.is_absolute() => dir.join("orlum"),
        _ => PathBuf::from(format!("/tmp/orlum-{uid}")),
    }
}

/// [`runtime_dir`], created on demand with mode `0700`. Fails with `permission_denied` when
/// the folder belongs to another user or is not a plain folder (for example a symbolic link).
#[cfg(unix)]
pub fn ensure_runtime_dir() -> Result<PathBuf> {
    let dir = runtime_dir()?;
    ensure_private_dir(&dir)?;
    Ok(dir)
}

/// Create `dir` (and its parents) and make it `0700` and owned by the current user.
#[cfg(unix)]
pub fn ensure_private_dir(dir: &Path) -> Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};

    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|err| map_io_error(dir, err))?;
    let meta = std::fs::symlink_metadata(dir).map_err(|err| map_io_error(dir, err))?;
    if !meta.is_dir() {
        return Err(
            Error::permission_denied(format!("'{}' is not a folder", dir.display()))
                .with_hint("remove it so Orlum can create its folder there"),
        );
    }
    if meta.uid() != current_uid() {
        return Err(Error::permission_denied(format!(
            "the folder '{}' belongs to another user (uid {})",
            dir.display(),
            meta.uid()
        ))
        .with_hint("Orlum keeps its socket in a folder only you can open; remove that folder"));
    }
    if meta.mode() & 0o077 != 0 {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(|err| {
            Error::permission_denied(format!(
                "cannot make the folder '{}' private",
                dir.display()
            ))
            .with_source(err)
        })?;
    }
    Ok(())
}

/// The effective user id of this process.
#[cfg(unix)]
pub fn current_uid() -> u32 {
    nix::unistd::geteuid().as_raw()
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
    let msg = format!("failed to create directory '{}'", path.display());
    if err.kind() == io::ErrorKind::PermissionDenied {
        Error::permission_denied(msg).with_source(err)
    } else {
        Error::internal(msg).with_source(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_roots_follow_application_support() {
        let home = Path::new("/Users/someone");
        assert_eq!(
            macos_root(Scope::User, home),
            PathBuf::from("/Users/someone/Library/Application Support/Orlum")
        );
        assert_eq!(
            macos_root(Scope::Service, home),
            PathBuf::from("/Library/Application Support/Orlum")
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_runtime_dir_is_the_user_data_folder() {
        let dir = runtime_dir().unwrap();
        assert!(
            dir.ends_with("Library/Application Support/Orlum"),
            "{}",
            dir.display()
        );
        assert!(dir.is_absolute());
    }

    #[cfg(unix)]
    #[test]
    fn other_unix_runtime_dir_prefers_xdg() {
        use std::ffi::OsStr;

        assert_eq!(
            other_unix_runtime_dir(Some(OsStr::new("/run/user/1000")), 1000),
            PathBuf::from("/run/user/1000/orlum")
        );
        assert_eq!(
            other_unix_runtime_dir(Some(OsStr::new("relative")), 1000),
            PathBuf::from("/tmp/orlum-1000")
        );
        assert_eq!(
            other_unix_runtime_dir(None, 501),
            PathBuf::from("/tmp/orlum-501")
        );
    }

    #[cfg(unix)]
    #[test]
    fn private_dir_is_0700_and_owned() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};

        let dir = std::env::temp_dir().join(format!("orlum-private-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        ensure_private_dir(&dir).unwrap();
        let meta = std::fs::metadata(&dir).unwrap();
        assert_eq!(meta.mode() & 0o777, 0o700);
        assert_eq!(meta.uid(), current_uid());

        // A file where the folder should be is refused.
        let file = dir.join("not-a-dir");
        std::fs::write(&file, b"").unwrap();
        let err = ensure_private_dir(&file).unwrap_err();
        assert!(matches!(
            err.code(),
            crate::ErrorCode::PermissionDenied | crate::ErrorCode::Internal
        ));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn explicit_root_layout() {
        let p = Paths::from_root("/data/orlum");
        assert_eq!(p.config_file(), PathBuf::from("/data/orlum/config.toml"));
        assert_eq!(p.logs_dir(), PathBuf::from("/data/orlum/logs"));
    }
}
