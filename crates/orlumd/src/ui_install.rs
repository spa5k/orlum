// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Optional WinUI 3 app installation (`ui\` folder copy and all-users Start Menu shortcut).

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use orlum_core::{Error, Result};
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IPersistFile,
};
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink,
};
use windows::core::{Interface, PCWSTR};

pub(crate) const UI_DIR: &str = "ui";
pub(crate) const UI_EXE: &str = "Orlum.UI.exe";
const SHORTCUT_NAME: &str = "Orlum.lnk";
const SHORTCUT_DESCRIPTION: &str = "Orlum RGB lighting control";

#[derive(Default)]
pub(crate) struct UiInstallOutcome {
    pub created_ui_dir: bool,
    pub created_shortcut: Option<PathBuf>,
    pub ui_present: bool,
}

/// Copy `<src_dir>\ui\` to `<install_dir>\ui\` if present, and create the all-users Start Menu
/// shortcut when `<install_dir>\ui\Orlum.UI.exe` exists.
pub(crate) fn install_ui(
    src_dir: &Path,
    install_dir: &Path,
    force: bool,
) -> Result<UiInstallOutcome> {
    let mut outcome = UiInstallOutcome::default();
    let src_ui = src_dir.join(UI_DIR);
    let src_exe = src_ui.join(UI_EXE);
    let dst_ui = install_dir.join(UI_DIR);
    let dst_exe = dst_ui.join(UI_EXE);

    if src_exe.is_file() && !same_dir(src_dir, install_dir) {
        if dst_ui.exists() {
            if force {
                // Overwrite in place rather than deleting first: a running UI locks its files,
                // and a half-deleted folder would leave it unable to start again.
                if let Err(e) = copy_dir_recursive(&src_ui, &dst_ui) {
                    tracing::warn!(
                        error = %e,
                        path = %dst_ui.display(),
                        "could not replace UI files; Orlum.UI.exe may be running"
                    );
                    eprintln!(
                        "warning: the Windows app in {} was not fully replaced (is {UI_EXE} running?): {e}; close it and run `orlumd install --force` again",
                        dst_ui.display()
                    );
                }
            } else {
                copy_dir_recursive(&src_ui, &dst_ui).map_err(|e| {
                    Error::internal(format!("cannot copy UI files to {}", dst_ui.display()))
                        .with_source(e)
                })?;
            }
        } else {
            outcome.created_ui_dir = true;
            if let Err(e) = copy_dir_recursive(&src_ui, &dst_ui) {
                if force {
                    tracing::warn!(
                        error = %e,
                        path = %dst_ui.display(),
                        "could not copy UI files during upgrade"
                    );
                    eprintln!(
                        "warning: could not copy UI files to {}: {e}",
                        dst_ui.display()
                    );
                } else {
                    return Err(Error::internal(format!(
                        "cannot copy UI files to {}: {e}",
                        dst_ui.display()
                    )));
                }
            }
        }
    }

    if dst_exe.is_file() {
        outcome.ui_present = true;
        let lnk = shortcut_path()?;
        let existed = lnk.exists();
        create_shortcut(&lnk, &dst_exe, &dst_ui, SHORTCUT_DESCRIPTION)?;
        if !existed {
            outcome.created_shortcut = Some(lnk);
        }
    }

    Ok(outcome)
}

/// Remove the all-users Start Menu shortcut if it exists.
pub(crate) fn remove_shortcut() {
    remove_shortcut_named(SHORTCUT_NAME);
}

/// Remove the all-users Start Menu shortcut `name` if it exists.
pub(crate) fn remove_shortcut_named(name: &str) {
    let Ok(lnk) = common_programs_dir().map(|dir| dir.join(name)) else {
        return;
    };
    match std::fs::remove_file(&lnk) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            tracing::warn!(error = %e, path = %lnk.display(), "cannot remove Start Menu shortcut");
            eprintln!(
                "warning: cannot remove Start Menu shortcut {}: {e}",
                lnk.display()
            );
        }
    }
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

fn shortcut_path() -> Result<PathBuf> {
    Ok(common_programs_dir()?.join(SHORTCUT_NAME))
}

fn common_programs_dir() -> Result<PathBuf> {
    // SAFETY: FOLDERID_CommonPrograms is a valid KNOWNFOLDERID; the returned PWSTR is freed
    // below via CoTaskMemFree.
    let pwstr = unsafe { SHGetKnownFolderPath(&FOLDERID_CommonPrograms, KF_FLAG_DEFAULT, None) }
        .map_err(|e| {
            Error::internal("SHGetKnownFolderPath(CommonPrograms) failed").with_source(e)
        })?;
    // SAFETY: `pwstr` is a valid NUL-terminated UTF-16 string allocated by SHGetKnownFolderPath.
    let path_str = unsafe { pwstr.to_string() }
        .map_err(|e| Error::internal("invalid UTF-16 in CommonPrograms path").with_source(e));
    // SAFETY: `pwstr.0` was allocated by SHGetKnownFolderPath and must be freed with CoTaskMemFree.
    unsafe { CoTaskMemFree(Some(pwstr.0.cast())) };
    Ok(PathBuf::from(path_str?))
}

struct ComGuard(bool);

impl ComGuard {
    fn init() -> Result<Self> {
        // SAFETY: CoInitializeEx is safe to call on the current thread; CoUninitialize is called
        // on drop only when this call succeeded (S_OK or S_FALSE).
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr.is_ok() {
            Ok(Self(true))
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self(false))
        } else {
            Err(Error::internal(format!("CoInitializeEx failed: {hr}")))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: matches the successful CoInitializeEx call on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

fn create_shortcut(
    lnk_path: &Path,
    target: &Path,
    working_dir: &Path,
    description: &str,
) -> Result<()> {
    let _com = ComGuard::init()?;

    // SAFETY: COM is initialized on this thread and ShellLink is a standard in-proc shell CLSID.
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
        .map_err(|e| Error::internal("cannot create ShellLink COM object").with_source(e))?;

    let target_w = to_wide(target);
    let work_w = to_wide(working_dir);
    let desc_w = wide_str(description);
    // SAFETY: all wide buffers are NUL-terminated and outlive the COM method calls.
    unsafe {
        link.SetPath(PCWSTR(target_w.as_ptr()))
            .map_err(|e| Error::internal("IShellLinkW::SetPath failed").with_source(e))?;
        link.SetWorkingDirectory(PCWSTR(work_w.as_ptr()))
            .map_err(|e| {
                Error::internal("IShellLinkW::SetWorkingDirectory failed").with_source(e)
            })?;
        link.SetDescription(PCWSTR(desc_w.as_ptr()))
            .map_err(|e| Error::internal("IShellLinkW::SetDescription failed").with_source(e))?;
    }

    let persist: IPersistFile = link
        .cast()
        .map_err(|e| Error::internal("cannot query IPersistFile").with_source(e))?;
    let lnk_w = to_wide(lnk_path);
    // SAFETY: `lnk_w` is a NUL-terminated UTF-16 path that outlives the Save call.
    unsafe {
        persist.Save(PCWSTR(lnk_w.as_ptr()), true).map_err(|e| {
            Error::internal(format!(
                "IPersistFile::Save failed for {}",
                lnk_path.display()
            ))
            .with_source(e)
        })?;
    }
    Ok(())
}

fn to_wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

fn wide_str(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
