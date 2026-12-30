// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Hardware ownership mutex (`Global\Orlum.HardwareOwner[-<instance>]`).
//!
//! Win32 mutex ownership is per thread, so the guard owns a dedicated thread that creates or
//! opens the mutex, waits on it without blocking, and parks until the guard is dropped, at which
//! point it releases the mutex and closes the handle.

use orlum_core::Result;

/// Base name of the machine-wide hardware ownership mutex.
pub const MUTEX_BASE_NAME: &str = r"Global\Orlum.HardwareOwner";

/// SDDL of the mutex in service mode: SYSTEM and Administrators full access, Interactive Users
/// `SYNCHRONIZE` only (so user processes can detect the owner but not take or release it).
pub const SERVICE_MUTEX_SDDL: &str = "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x00100000;;;IU)";

/// Which kind of process takes the ownership mutex.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnershipMode {
    /// The `Orlum` Windows service: restricted DACL.
    Service,
    /// `orlumd run` or `orlum --standalone`: the token's default DACL.
    User,
}

/// Full mutex name for an optional test instance.
pub fn mutex_name(instance: Option<&str>) -> String {
    match instance {
        Some(i) => format!("{MUTEX_BASE_NAME}-{i}"),
        None => MUTEX_BASE_NAME.to_owned(),
    }
}

/// Holds the hardware ownership mutex until dropped.
#[derive(Debug)]
pub struct OwnershipGuard {
    #[cfg(windows)]
    inner: Option<imp::Holder>,
    /// The locked `orlum[-<instance>].lock` (Unix); the lock goes with the open file.
    #[cfg(unix)]
    _lock: std::fs::File,
    name: String,
}

/// Path of the Unix hardware ownership lock (design D6): `orlum.lock`, or
/// `orlum-<instance>.lock`, next to the daemon socket in [`orlum_core::paths::runtime_dir`].
#[cfg(unix)]
pub fn lock_path(instance: Option<&str>) -> Result<std::path::PathBuf> {
    Ok(orlum_core::paths::runtime_dir()?.join(lock_file_name(instance)))
}

#[cfg(unix)]
fn lock_file_name(instance: Option<&str>) -> String {
    match instance {
        Some(i) => format!("orlum-{i}.lock"),
        None => "orlum.lock".to_owned(),
    }
}

/// Open (creating it `0600` if needed) and exclusively lock `path` without blocking. A lock
/// held by another open file is `ownership_conflict`. The file is never deleted; the lock is
/// released when the returned file is closed, however the process ends.
#[cfg(unix)]
fn lock_file(path: &std::path::Path) -> Result<std::fs::File> {
    use std::fs::TryLockError;
    use std::os::unix::fs::OpenOptionsExt;

    use orlum_core::Error;

    // The lock belongs to the file, not to its name. If the file is deleted and made again
    // between our open and our lock, we would hold a lock that nobody else can see: check
    // that the name still leads to the locked file, and start again if it does not.
    for _ in 0..4 {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)
            .map_err(|e| {
                Error::internal(format!("cannot open the ownership lock {}", path.display()))
                    .with_source(e)
            })?;
        match file.try_lock() {
            Ok(()) if is_file_at(&file, path) => {
                tracing::debug!(lock = %path.display(), "acquired hardware ownership lock");
                return Ok(file);
            }
            Ok(()) => {
                tracing::debug!(lock = %path.display(), "ownership lock file was replaced; retrying");
            }
            Err(TryLockError::WouldBlock) => {
                return Err(Error::ownership_conflict(
                    "another Orlum process already owns the hardware",
                )
                .with_hint("stop the other Orlum process (or the Orlum daemon) first"));
            }
            Err(TryLockError::Error(e)) => {
                return Err(Error::internal(format!(
                    "cannot lock the ownership lock {}",
                    path.display()
                ))
                .with_source(e));
            }
        }
    }
    Err(Error::internal(format!(
        "the ownership lock {} keeps being replaced",
        path.display()
    )))
}

/// Whether `path` still names the open `file` (same device and inode).
#[cfg(unix)]
fn is_file_at(file: &std::fs::File, path: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    match (file.metadata(), std::fs::metadata(path)) {
        (Ok(open), Ok(named)) => open.dev() == named.dev() && open.ino() == named.ino(),
        _ => false,
    }
}

impl OwnershipGuard {
    /// Acquire the ownership mutex, failing with `ownership_conflict` if another process holds it.
    pub fn acquire(mode: OwnershipMode, instance: Option<&str>) -> Result<Self> {
        let name = mutex_name(instance);
        #[cfg(windows)]
        {
            let holder = imp::Holder::spawn(mode, &name)?;
            Ok(Self {
                inner: Some(holder),
                name,
            })
        }
        #[cfg(unix)]
        {
            let _ = (mode, name);
            orlum_core::paths::ensure_runtime_dir()?;
            Self::acquire_at(&lock_path(instance)?)
        }
        #[cfg(not(any(windows, unix)))]
        {
            let _ = mode;
            Ok(Self { name })
        }
    }

    /// Take the lock at an explicit path (Unix; tests and [`OwnershipGuard::acquire`]).
    #[cfg(unix)]
    pub fn acquire_at(path: &std::path::Path) -> Result<Self> {
        Ok(Self {
            _lock: lock_file(path)?,
            name: path.display().to_string(),
        })
    }

    /// Name of the held mutex (Windows) or the path of the held lock file (Unix).
    pub fn name(&self) -> &str {
        &self.name
    }
}

// Only Windows holds an OS mutex; elsewhere the guard owns nothing to release.
#[cfg(windows)]
impl Drop for OwnershipGuard {
    fn drop(&mut self) {
        if let Some(holder) = self.inner.take() {
            holder.release();
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::sync::mpsc;
    use std::thread::JoinHandle;

    use orlum_core::{Error, Result};
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, HANDLE, HLOCAL, LocalFree, WAIT_ABANDONED, WAIT_OBJECT_0,
        WAIT_TIMEOUT,
    };
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows::Win32::System::Threading::{
        CreateMutexW, OpenMutexW, ReleaseMutex, SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject,
    };
    use windows::core::PCWSTR;

    use super::{OwnershipMode, SERVICE_MUTEX_SDDL};

    #[derive(Debug)]
    pub(super) struct Holder {
        stop: mpsc::Sender<()>,
        thread: JoinHandle<()>,
    }

    impl Holder {
        pub(super) fn spawn(mode: OwnershipMode, name: &str) -> Result<Self> {
            let (result_tx, result_rx) = mpsc::channel::<Result<()>>();
            let (stop_tx, stop_rx) = mpsc::channel::<()>();
            let name = name.to_owned();
            let thread = std::thread::Builder::new()
                .name("orlum-ownership".into())
                .spawn(move || {
                    let handle = match acquire(mode, &name) {
                        Ok(h) => {
                            let _ = result_tx.send(Ok(()));
                            h
                        }
                        Err(e) => {
                            let _ = result_tx.send(Err(e));
                            return;
                        }
                    };
                    // Park until the guard is dropped (sender dropped or a message sent).
                    let _ = stop_rx.recv();
                    release_and_close(handle, &name);
                })
                .map_err(|e| Error::internal("cannot spawn ownership thread").with_source(e))?;

            match result_rx.recv() {
                Ok(Ok(())) => Ok(Self {
                    stop: stop_tx,
                    thread,
                }),
                Ok(Err(e)) => {
                    let _ = thread.join();
                    Err(e)
                }
                Err(_) => {
                    let _ = thread.join();
                    Err(Error::internal("ownership thread exited unexpectedly"))
                }
            }
        }

        pub(super) fn release(self) {
            let _ = self.stop.send(());
            let _ = self.thread.join();
        }
    }

    fn acquire(mode: OwnershipMode, name: &str) -> Result<HANDLE> {
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let handle = match create_mutex(mode, &wide) {
            Ok(h) => h,
            Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => {
                // The mutex exists with a stricter DACL (typically the service's): open it
                // with SYNCHRONIZE only to test it. Never fall back to another name.
                open_mutex_sync(&wide).map_err(|e| {
                    Error::internal(format!("cannot open ownership mutex {name}")).with_source(e)
                })?
            }
            Err(e) => {
                return Err(Error::internal(format!(
                    "cannot create ownership mutex {name}: {e}"
                )));
            }
        };

        // SAFETY: `handle` is a valid mutex handle owned by this function.
        let wait = unsafe { WaitForSingleObject(handle, 0) };
        if wait == WAIT_OBJECT_0 {
            tracing::debug!(mutex = name, "acquired hardware ownership mutex");
            Ok(handle)
        } else if wait == WAIT_ABANDONED {
            tracing::warn!(
                mutex = name,
                "acquired abandoned hardware ownership mutex; the previous owner exited without releasing it"
            );
            Ok(handle)
        } else {
            close(handle);
            if wait == WAIT_TIMEOUT {
                Err(
                    Error::ownership_conflict("another Orlum process already owns the hardware")
                        .with_hint("stop the other Orlum process (or the Orlum service) first"),
                )
            } else {
                Err(Error::internal(format!(
                    "waiting on ownership mutex {name} failed: {}",
                    windows::core::Error::from_thread()
                )))
            }
        }
    }

    fn create_mutex(mode: OwnershipMode, wide_name: &[u16]) -> windows::core::Result<HANDLE> {
        match mode {
            OwnershipMode::User => {
                // SAFETY: `wide_name` is a NUL-terminated UTF-16 buffer that outlives the call.
                unsafe { CreateMutexW(None, false, PCWSTR(wide_name.as_ptr())) }
            }
            OwnershipMode::Service => {
                let sd = SddlDescriptor::new(SERVICE_MUTEX_SDDL)?;
                let attrs = SECURITY_ATTRIBUTES {
                    nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: sd.0.0,
                    bInheritHandle: false.into(),
                };
                // SAFETY: `attrs` points at a valid self-relative descriptor kept alive by `sd`
                // for the duration of the call; `wide_name` is NUL-terminated.
                unsafe { CreateMutexW(Some(&raw const attrs), false, PCWSTR(wide_name.as_ptr())) }
            }
        }
    }

    fn open_mutex_sync(wide_name: &[u16]) -> windows::core::Result<HANDLE> {
        // SAFETY: `wide_name` is a NUL-terminated UTF-16 buffer that outlives the call.
        unsafe {
            OpenMutexW(
                SYNCHRONIZATION_SYNCHRONIZE,
                false,
                PCWSTR(wide_name.as_ptr()),
            )
        }
    }

    fn release_and_close(handle: HANDLE, name: &str) {
        // SAFETY: `handle` is a mutex this thread owns (acquired by the wait above).
        if let Err(e) = unsafe { ReleaseMutex(handle) } {
            tracing::warn!(mutex = name, error = %e, "ReleaseMutex failed");
        }
        close(handle);
    }

    fn close(handle: HANDLE) {
        // SAFETY: `handle` is an open handle owned by the caller and not used afterwards.
        let _ = unsafe { CloseHandle(handle) };
    }

    /// A security descriptor parsed from SDDL, freed with `LocalFree`.
    struct SddlDescriptor(PSECURITY_DESCRIPTOR);

    impl SddlDescriptor {
        fn new(sddl: &str) -> windows::core::Result<Self> {
            let wide: Vec<u16> = sddl.encode_utf16().chain(Some(0)).collect();
            let mut psd = PSECURITY_DESCRIPTOR::default();
            // SAFETY: `wide` is NUL-terminated; `psd` receives a LocalAlloc'd descriptor that
            // `Drop` frees.
            unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    PCWSTR(wide.as_ptr()),
                    SDDL_REVISION_1,
                    &raw mut psd,
                    None,
                )?;
            }
            Ok(Self(psd))
        }
    }

    impl Drop for SddlDescriptor {
        fn drop(&mut self) {
            // SAFETY: the pointer came from ConvertStringSecurityDescriptorToSecurityDescriptorW
            // and is freed exactly once.
            unsafe {
                LocalFree(Some(HLOCAL(self.0.0)));
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use orlum_core::ErrorCode;

    use super::*;

    #[test]
    fn lock_names() {
        assert_eq!(lock_file_name(None), "orlum.lock");
        assert_eq!(lock_file_name(Some("dev")), "orlum-dev.lock");
        let p = lock_path(Some("dev")).unwrap();
        assert!(p.ends_with("orlum-dev.lock"));
        assert_eq!(
            p.parent(),
            Some(orlum_core::paths::runtime_dir().unwrap().as_path())
        );
    }

    #[test]
    fn second_acquire_fails_and_drop_frees() {
        let dir = std::env::temp_dir().join(format!("orlum-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("orlum-t.lock");

        let first = OwnershipGuard::acquire_at(&path).unwrap();
        let err = OwnershipGuard::acquire_at(&path).unwrap_err();
        assert_eq!(err.code(), ErrorCode::OwnershipConflict);
        drop(first);
        let again = OwnershipGuard::acquire_at(&path).unwrap();
        assert_eq!(again.name(), path.display().to_string());
        drop(again);
        // The file stays; only the lock goes.
        assert!(path.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
