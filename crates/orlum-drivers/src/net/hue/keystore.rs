// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The Hue key store: one TOML file per paired bridge (`<bridge_id>.toml`) under
//! `<data_root>\hue`, holding the bridge id, host, name, model, application key and client
//! key.
//!
//! The folder is created on first write. On Windows, when it is created under
//! `%ProgramData%` (service scope), it gets a protected DACL with full access for SYSTEM,
//! Administrators and the folder's owner only: the service data root grants Users read
//! access, which must not reach these keys. Elsewhere (user scope under `%LOCALAPPDATA%`, or
//! `ORLUM_HOME`) the folder inherits its parent's ACL unchanged. On other systems the
//! folder is created with mode 0700 and the files with mode 0600. Nothing grants access to
//! anyone new.
//!
//! Keys never appear in `Debug` output, logs or errors; parse errors do not quote the file.

use std::fmt;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use orlum_core::{Error, Result};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use super::{BridgeInfo, DRIVER, KeyStore};
use crate::net::lights::BUS;

/// A secret string (application key or client key). `Debug` prints `<redacted>`; the memory
/// is zeroized on drop.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub(crate) fn new(s: impl Into<String>) -> Self {
        Self(Zeroizing::new(s.into()))
    }

    /// The secret itself, for the one place that sends it to its bridge.
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

/// Whether `id` looks like a bridge id (16 hex digits); returns it in lower case.
pub fn normalize_bridge_id(id: &str) -> Option<String> {
    let id = id.trim();
    (id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit())).then(|| id.to_ascii_lowercase())
}

/// Whether `key` is a usable client key (32 hex digits = 16 bytes).
pub(crate) fn valid_client_key(key: &str) -> bool {
    key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The 16 raw bytes of a client key.
pub(crate) fn client_key_bytes(key: &Secret) -> Result<Zeroizing<Vec<u8>>> {
    let s = key.expose();
    if !valid_client_key(s) {
        return Err(Error::device_io("the stored Hue client key is malformed")
            .with_hint("Pair the bridge again with `orlum hue pair`."));
    }
    let mut out = Zeroizing::new(Vec::with_capacity(16));
    for i in (0..32).step_by(2) {
        let b = u8::from_str_radix(&s[i..i + 2], 16)
            .map_err(|_| Error::device_io("the stored Hue client key is malformed"))?;
        out.push(b);
    }
    Ok(out)
}

/// A paired bridge with its keys.
#[derive(Clone)]
pub struct StoredBridge {
    pub bridge_id: String,
    pub host: String,
    pub name: Option<String>,
    pub model: Option<String>,
    pub(crate) app_key: Secret,
    pub(crate) client_key: Option<Secret>,
}

impl fmt::Debug for StoredBridge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoredBridge")
            .field("bridge_id", &self.bridge_id)
            .field("host", &self.host)
            .field("name", &self.name)
            .field("model", &self.model)
            .field("app_key", &self.app_key)
            .field("client_key", &self.client_key)
            .finish()
    }
}

impl StoredBridge {
    /// What clients may see.
    pub fn info(&self) -> BridgeInfo {
        BridgeInfo {
            bridge_id: self.bridge_id.clone(),
            host: self.host.clone(),
            name: self.name.clone(),
            model: self.model.clone(),
            paired: true,
        }
    }
}

/// On-disk form. The key strings are zeroized on drop.
#[derive(Serialize, Deserialize, Default)]
pub(crate) struct KeyFile {
    bridge_id: String,
    host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    application_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    client_key: Option<String>,
}

impl Drop for KeyFile {
    fn drop(&mut self) {
        self.application_key.zeroize();
        if let Some(k) = self.client_key.as_mut() {
            k.zeroize();
        }
    }
}

impl fmt::Debug for KeyFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeyFile")
            .field("bridge_id", &self.bridge_id)
            .field("host", &self.host)
            .field("application_key", &"<redacted>")
            .field(
                "client_key",
                &self.client_key.as_ref().map(|_| "<redacted>"),
            )
            .finish_non_exhaustive()
    }
}

impl KeyFile {
    pub(crate) fn from_bridge(b: &StoredBridge) -> Self {
        Self {
            bridge_id: b.bridge_id.clone(),
            host: b.host.clone(),
            name: b.name.clone(),
            model: b.model.clone(),
            application_key: b.app_key.expose().to_owned(),
            client_key: b.client_key.as_ref().map(|k| k.expose().to_owned()),
        }
    }

    fn into_bridge(mut self) -> Option<StoredBridge> {
        let bridge_id = normalize_bridge_id(&self.bridge_id)?;
        let host = self.host.trim().to_owned();
        let app_key = std::mem::take(&mut self.application_key);
        if host.is_empty() || app_key.trim().is_empty() {
            return None;
        }
        Some(StoredBridge {
            bridge_id,
            host,
            name: self.name.take(),
            model: self.model.take(),
            app_key: Secret::new(app_key),
            client_key: self.client_key.take().map(Secret::new),
        })
    }
}

fn io_err(what: &str, path: &Path, e: &std::io::Error) -> Error {
    let msg = format!("cannot {what} the Hue key store {}: {e}", path.display());
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        Error::permission_denied(msg)
    } else {
        Error::internal(msg)
    }
}

fn invalid_id(bridge_id: &str) -> Error {
    Error::invalid_params(format!(
        "'{bridge_id}' is not a Hue bridge id (16 hexadecimal digits)"
    ))
}

impl KeyStore {
    /// The file of one bridge.
    pub(crate) fn path_of(&self, bridge_id: &str) -> Result<PathBuf> {
        let id = normalize_bridge_id(bridge_id).ok_or_else(|| invalid_id(bridge_id))?;
        Ok(self.dir.join(format!("{id}.toml")))
    }

    /// Whether a key for `bridge_id` is stored.
    pub fn is_paired(&self, bridge_id: &str) -> bool {
        self.path_of(bridge_id).is_ok_and(|p| p.is_file())
    }

    fn read_file(path: &Path) -> Result<Option<StoredBridge>> {
        let text = match fs::read_to_string(path) {
            Ok(t) => Zeroizing::new(t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io_err("read", path, &e)),
        };
        // The parse error is not shown: it could quote a key.
        let parsed = toml::from_str::<KeyFile>(&text)
            .ok()
            .and_then(KeyFile::into_bridge);
        if parsed.is_none() {
            tracing::warn!(
                bus = BUS,
                driver = DRIVER,
                file = %path.display(),
                "ignoring an unreadable Hue key file"
            );
        }
        Ok(parsed)
    }

    /// Every paired bridge with its keys, sorted by bridge id. A missing folder is an empty
    /// store.
    pub(crate) fn load_all(&self) -> Result<Vec<StoredBridge>> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(io_err("read", &self.dir, &e)),
        };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(stem) = path
                .extension()
                .filter(|e| *e == "toml")
                .and_then(|_| path.file_stem())
                .and_then(|s| s.to_str())
            else {
                continue;
            };
            let Some(id) = normalize_bridge_id(stem) else {
                continue;
            };
            if let Some(b) = Self::read_file(&path)?
                && b.bridge_id == id
            {
                out.push(b);
            }
        }
        out.sort_by(|a, b| a.bridge_id.cmp(&b.bridge_id));
        Ok(out)
    }

    /// One paired bridge.
    pub(crate) fn load(&self, bridge_id: &str) -> Result<Option<StoredBridge>> {
        Self::read_file(&self.path_of(bridge_id)?)
    }

    /// Store (or replace) a bridge's keys.
    pub(crate) fn save(&self, b: &StoredBridge) -> Result<()> {
        let path = self.path_of(&b.bridge_id)?;
        self.ensure_dir()?;
        let text = Zeroizing::new(
            toml::to_string(&KeyFile::from_bridge(b))
                .map_err(|e| Error::internal("cannot encode a Hue key file").with_source(e))?,
        );
        let tmp = path.with_extension("toml.tmp");
        write_private_file(&tmp, text.as_bytes()).map_err(|e| io_err("write", &tmp, &e))?;
        if let Err(e) = fs::rename(&tmp, &path) {
            let _ = fs::remove_file(&tmp);
            return Err(io_err("write", &path, &e));
        }
        Ok(())
    }

    /// Record a new address for a paired bridge. Returns whether it changed.
    pub(crate) fn update_host(&self, bridge_id: &str, host: &str) -> Result<bool> {
        let Some(mut b) = self.load(bridge_id)? else {
            return Ok(false);
        };
        if b.host.eq_ignore_ascii_case(host) {
            return Ok(false);
        }
        host.clone_into(&mut b.host);
        self.save(&b)?;
        Ok(true)
    }

    fn ensure_dir(&self) -> Result<()> {
        if self.dir.is_dir() {
            return Ok(());
        }
        if let Some(parent) = self.dir.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| io_err("create", parent, &e))?;
        }
        create_private_dir(&self.dir, under_program_data(&self.dir))
            .map_err(|e| io_err("create", &self.dir, &e))
    }

    /// Paired bridges (without keys).
    pub(crate) fn list_impl(&self) -> Result<Vec<BridgeInfo>> {
        Ok(self.load_all()?.iter().map(StoredBridge::info).collect())
    }

    /// Remove the key file of `bridge_id`.
    pub(crate) fn forget_impl(&self, bridge_id: &str) -> Result<bool> {
        let path = self.path_of(bridge_id)?;
        match fs::remove_file(&path) {
            Ok(()) => {
                tracing::info!(bus = BUS, driver = DRIVER, bridge_id = %bridge_id, "forgot Hue bridge key");
                Ok(true)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(io_err("remove from", &path, &e)),
        }
    }
}

/// Whether `dir` lies under `%ProgramData%` (the service-scope data root).
#[cfg(windows)]
fn under_program_data(dir: &Path) -> bool {
    let Some(pd) = std::env::var_os("ProgramData") else {
        return false;
    };
    let pd = pd
        .to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_lowercase();
    let d = dir.to_string_lossy().to_lowercase();
    !pd.is_empty() && d.starts_with(&pd) && d[pd.len()..].starts_with(['\\', '/'])
}

#[cfg(not(windows))]
fn under_program_data(_dir: &Path) -> bool {
    false
}

/// Create the key folder. `restrict` (Windows): protected DACL instead of inheritance.
pub(crate) fn create_private_dir(path: &Path, restrict: bool) -> std::io::Result<()> {
    let result = create_dir_impl(path, restrict);
    match result {
        Err(_) if path.is_dir() => Ok(()),
        other => other,
    }
}

#[cfg(windows)]
fn create_dir_impl(path: &Path, restrict: bool) -> std::io::Result<()> {
    if restrict {
        acl::create_dir_restricted(path)
    } else {
        fs::create_dir(path)
    }
}

#[cfg(unix)]
fn create_dir_impl(path: &Path, _restrict: bool) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(path)
}

#[cfg(not(any(windows, unix)))]
fn create_dir_impl(path: &Path, _restrict: bool) -> std::io::Result<()> {
    fs::create_dir(path)
}

fn write_private_file(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path)?;
    f.write_all(data)?;
    f.sync_all()
}

#[cfg(windows)]
pub(crate) mod acl {
    //! The protected DACL of the key folder in service scope.

    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows::Win32::Storage::FileSystem::CreateDirectoryW;
    use windows::core::PCWSTR;

    /// Protected DACL, inherited by the key files: full access for SYSTEM, Administrators and
    /// the owner (OWNER RIGHTS); no entry for Users or anyone else.
    pub(crate) const HUE_DIR_SDDL: &str = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;OW)";

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(Some(0)).collect()
    }

    fn free(ptr: *mut core::ffi::c_void) {
        if !ptr.is_null() {
            // SAFETY: `ptr` was allocated with LocalAlloc by a Win32 API and is freed once.
            unsafe {
                LocalFree(Some(HLOCAL(ptr)));
            }
        }
    }

    pub(crate) fn create_dir_restricted(path: &Path) -> std::io::Result<()> {
        let sddl = wide(std::ffi::OsStr::new(HUE_DIR_SDDL));
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `sddl` is NUL-terminated and outlives the call; `sd` receives a
        // LocalAlloc'd descriptor that is freed below.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl.as_ptr()),
                SDDL_REVISION_1,
                &raw mut sd,
                None,
            )
        }
        .map_err(|e| std::io::Error::other(e.to_string()))?;
        let attrs = SECURITY_ATTRIBUTES {
            nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
            lpSecurityDescriptor: sd.0,
            bInheritHandle: false.into(),
        };
        let p = wide(path.as_os_str());
        // SAFETY: `p` is NUL-terminated; `attrs` and the descriptor it points to are valid for
        // the duration of the call.
        let r = unsafe { CreateDirectoryW(PCWSTR(p.as_ptr()), Some(&raw const attrs)) };
        free(sd.0);
        r.map_err(|e| std::io::Error::other(e.to_string()))
    }

    /// The DACL of `path` as SDDL (tests).
    #[cfg(test)]
    pub(crate) fn dacl_sddl(path: &Path) -> String {
        use windows::Win32::Security::Authorization::{
            ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW,
            SE_FILE_OBJECT,
        };
        use windows::Win32::Security::DACL_SECURITY_INFORMATION;
        use windows::core::PWSTR;

        let p = wide(path.as_os_str());
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `p` is NUL-terminated; `sd` receives a LocalAlloc'd descriptor freed below.
        let status = unsafe {
            GetNamedSecurityInfoW(
                PCWSTR(p.as_ptr()),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                None,
                None,
                &raw mut sd,
            )
        };
        assert!(status.is_ok(), "GetNamedSecurityInfoW failed: {status:?}");
        let mut s = PWSTR::null();
        // SAFETY: `sd` is a valid descriptor; `s` receives a LocalAlloc'd string freed below.
        unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                sd,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &raw mut s,
                None,
            )
        }
        .expect("descriptor to SDDL");
        // SAFETY: `s` is a valid NUL-terminated wide string returned by the call above.
        let text = unsafe { s.to_string() }.unwrap_or_default();
        free(s.0.cast());
        free(sd.0);
        text
    }
}
