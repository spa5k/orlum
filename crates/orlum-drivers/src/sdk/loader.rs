// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Loading a vendor SDK library safely (design D6, "Loading vendor code safely").
//!
//! A library is loaded only by absolute path from the vendor's install location
//! ([`check_library_path`]), with `LoadLibraryExW` and
//! `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32` (never the current
//! directory or `PATH`), after `WinVerifyTrust` accepted its Authenticode signature and the
//! signer's name matched the vendor's ([`signer_matches`]). The file is opened without write
//! or delete sharing for the whole check-and-load so it cannot be swapped in between, and the
//! module the loader returns must be that same file (volume and file index); a module the
//! loader took from elsewhere (an already loaded module of the same name, a redirection) is
//! unloaded and refused.
//!
//! Errors: a missing file is `not_found` with reason `app_missing`; a bad path is
//! `invalid_params` (reason `library_path`); a missing, broken or foreign signature is
//! `permission_denied` (reason `signature`). The last two make the bridge report `error`.

use std::path::{Component, Path};

use orlum_core::{Error, Result};

/// Which signatures a library must carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignerPolicy {
    /// A valid Authenticode signature whose signer's name equals one of these (compared
    /// with [`signer_matches`]).
    Signed(&'static [&'static str]),
    /// Unsigned libraries are accepted (an open-source SDK; no bridge uses this today); a
    /// signature that is present must still be valid. Only for libraries from a fixed
    /// install folder or a path the user set.
    UnsignedAllowed,
}

/// Check the path rules: an absolute path on a drive (`C:\...`), no UNC or device path,
/// no `.` or `..` component, no alternate data stream, and a file name ending in `.dll`.
pub fn check_library_path(path: &Path) -> Result<()> {
    let text = path.to_string_lossy();
    let bad = |why: &str| {
        Err(Error::invalid_params(format!(
            "the SDK library path {text} is not allowed: {why}"
        ))
        .with_reason(orlum_core::reason::LIBRARY_PATH)
        .with_hint("Give the absolute path of the vendor's DLL on a local drive, for example C:\\Program Files\\Vendor\\sdk.dll."))
    };
    let b = text.as_bytes();
    if b.len() < 4 || !b[0].is_ascii_alphabetic() || b[1] != b':' || !matches!(b[2], b'\\' | b'/') {
        return bad("it must be an absolute path on a drive");
    }
    if text[2..].contains(':') {
        return bad("it names an alternate data stream");
    }
    if text.contains(['*', '?', '"', '<', '>', '|']) || text.chars().any(char::is_control) {
        return bad("it contains characters that are not allowed in a file name");
    }
    let rest = &text[3..];
    if rest
        .split(['\\', '/'])
        .any(|c| c.is_empty() || c == "." || c == "..")
    {
        return bad("it has an empty, '.' or '..' component");
    }
    if Path::new(rest)
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return bad("it has an unexpected component");
    }
    // The last component, compared by extension: no byte slicing, so a name with
    // multi-byte characters cannot panic. `.dll` alone has no stem and is refused.
    let is_dll = rest.rsplit(['\\', '/']).next().is_some_and(|f| {
        let f = Path::new(f);
        f.file_stem().is_some()
            && f.extension()
                .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("dll"))
    });
    if !is_dll {
        return bad("it does not name a .dll file");
    }
    Ok(())
}

fn normalize(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Whether the certificate subject name `actual` (the signer's simple display name) is one
/// of `expected`. Whole-name comparison, ignoring case and runs of white space: a name that
/// merely contains the vendor's name does not match.
pub fn signer_matches(actual: &str, expected: &[&str]) -> bool {
    let actual = normalize(actual);
    !actual.is_empty() && expected.iter().any(|e| normalize(e) == actual)
}

/// Decide whether a verified signature is acceptable under `policy`. `signer` is `None` for
/// an unsigned file.
pub fn check_signer(policy: SignerPolicy, signer: Option<&str>) -> Result<()> {
    match (policy, signer) {
        (SignerPolicy::UnsignedAllowed, _) => Ok(()),
        (SignerPolicy::Signed(expected), Some(s)) if signer_matches(s, expected) => Ok(()),
        (SignerPolicy::Signed(expected), Some(s)) => Err(signature_error(format!(
            "the SDK library is signed by \"{s}\", not by {}",
            expected.join(" or ")
        ))),
        (SignerPolicy::Signed(_), None) => {
            Err(signature_error("the SDK library is not signed".to_owned()))
        }
    }
}

fn signature_error(msg: String) -> Error {
    Error::permission_denied(format!("{msg}; it was not loaded"))
        .with_reason(orlum_core::reason::SIGNATURE)
        .with_hint("Reinstall the vendor application from the vendor's website.")
}

#[cfg(windows)]
pub use imp::VendorLibrary;

#[cfg(windows)]
mod imp {
    use std::ffi::{CStr, OsString, c_void};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::{Path, PathBuf};

    use orlum_core::{Error, Result};
    use windows::Win32::Foundation::{FreeLibrary, HANDLE, HMODULE, HWND, TRUST_E_NOSIGNATURE};
    use windows::Win32::Security::Cryptography::{
        CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW,
    };
    use windows::Win32::Security::WinTrust::{
        WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
        WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE,
        WTD_STATEACTION_VERIFY, WTD_UI_NONE, WTHelperGetProvSignerFromChain,
        WTHelperProvDataFromStateData, WinVerifyTrust,
    };
    use windows::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    use windows::Win32::System::LibraryLoader::{
        GetModuleFileNameW, GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
        LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    use windows::core::{PCSTR, PCWSTR};

    use super::{SignerPolicy, check_library_path, check_signer, signature_error};

    /// `FILE_SHARE_READ`: others may read the file while it is checked and loaded, but not
    /// write, rename or delete it.
    const FILE_SHARE_READ: u32 = 0x1;

    /// A vendor library loaded by [`VendorLibrary::load`]; unloaded on drop. Not `Send`:
    /// keep it on the bridge thread that loaded it.
    pub struct VendorLibrary {
        module: HMODULE,
        path: PathBuf,
        _not_send: std::marker::PhantomData<*const ()>,
    }

    impl VendorLibrary {
        /// Check the path and the signature, then load the library (see the module docs).
        pub fn load(path: &Path, policy: SignerPolicy) -> Result<Self> {
            check_library_path(path)?;
            if !path.is_file() {
                return Err(Error::not_found(format!(
                    "the SDK library {} does not exist",
                    path.display()
                ))
                .with_reason(orlum_core::reason::APP_MISSING));
            }
            // Held until the library is loaded: no write or delete sharing.
            let file = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .open(path)
                .map_err(|e| {
                    Error::device_io(format!("cannot open {}", path.display()))
                        .with_source(e)
                        .with_reason(orlum_core::reason::LIBRARY_OPEN)
                })?;
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            let signer = verified_signer(&wide, HANDLE(file.as_raw_handle()))?;
            check_signer(policy, signer.as_deref())?;
            // SAFETY: `wide` is a NUL-terminated absolute path that outlives the call; the
            // search flags exclude the current directory and PATH.
            let module = unsafe {
                LoadLibraryExW(
                    PCWSTR(wide.as_ptr()),
                    None,
                    LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
                )
            }
            .map_err(|e| {
                Error::device_io(format!("cannot load {}", path.display()))
                    .with_source(e)
                    .with_reason(orlum_core::reason::LIBRARY_LOAD)
            })?;
            // Unloaded on drop if the identity check below fails.
            let lib = Self {
                module,
                path: path.to_owned(),
                _not_send: std::marker::PhantomData,
            };
            let verified = file_id(HANDLE(file.as_raw_handle()));
            let loaded = module_path(module)
                .and_then(|p| std::fs::File::open(p).ok())
                .and_then(|f| file_id(HANDLE(f.as_raw_handle())));
            drop(file);
            if verified.is_none() || verified != loaded {
                return Err(signature_error(format!(
                    "the module Windows loaded for {} is not the file whose signature was checked",
                    path.display()
                )));
            }
            tracing::info!(path = %path.display(), signer = signer.as_deref().unwrap_or("(unsigned)"), "vendor SDK library loaded");
            Ok(lib)
        }

        pub fn path(&self) -> &Path {
            &self.path
        }

        /// Look up an export.
        ///
        /// # Safety
        /// `T` must be the function pointer type of the export `name` (matching its
        /// documented signature and calling convention), and the returned pointer must not
        /// be used after this library is dropped.
        pub unsafe fn symbol<T: Copy>(&self, name: &CStr) -> Result<T> {
            // SAFETY: `self.module` is loaded and `name` is NUL-terminated.
            let f = unsafe { GetProcAddress(self.module, PCSTR(name.as_ptr().cast())) }
                .ok_or_else(|| {
                    Error::unsupported(format!(
                        "{} has no export {}",
                        self.path.display(),
                        name.to_string_lossy()
                    ))
                })?;
            assert_eq!(size_of::<T>(), size_of_val(&f));
            // SAFETY: `f` is a non-null code pointer and the caller guarantees `T` is the
            // export's function pointer type (same size, checked above).
            Ok(unsafe { std::mem::transmute_copy::<_, T>(&f) })
        }
    }

    impl Drop for VendorLibrary {
        fn drop(&mut self) {
            // SAFETY: the module was loaded by `load` and is freed exactly once; the caller
            // contract of `symbol` forbids using its exports afterwards.
            let _ = unsafe { FreeLibrary(self.module) };
        }
    }

    /// Volume serial number and file index of an open file: its identity on this machine.
    fn file_id(file: HANDLE) -> Option<(u32, u32, u32)> {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: `file` is an open file handle for the duration of the call; `info` is a
        // valid, writable structure.
        unsafe { GetFileInformationByHandle(file, &raw mut info) }.ok()?;
        Some((
            info.dwVolumeSerialNumber,
            info.nFileIndexHigh,
            info.nFileIndexLow,
        ))
    }

    /// The file a loaded module was mapped from.
    fn module_path(module: HMODULE) -> Option<PathBuf> {
        let mut buf = vec![0u16; 32_768];
        // SAFETY: `module` is a loaded module; `buf` is a writable buffer whose length is
        // passed with it.
        let n = unsafe { GetModuleFileNameW(Some(module), &mut buf) } as usize;
        if n == 0 || n >= buf.len() {
            return None;
        }
        Some(PathBuf::from(OsString::from_wide(&buf[..n])))
    }

    /// Run `WinVerifyTrust` on the open file. `Ok(Some(name))`: valid signature by `name`;
    /// `Ok(None)`: no signature at all; `Err`: a signature that is present but not valid.
    fn verified_signer(path: &[u16], file: HANDLE) -> Result<Option<String>> {
        let mut file_info = WINTRUST_FILE_INFO {
            cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: PCWSTR(path.as_ptr()),
            hFile: file,
            pgKnownSubject: std::ptr::null_mut(),
        };
        let mut data = WINTRUST_DATA {
            cbStruct: size_of::<WINTRUST_DATA>() as u32,
            dwUIChoice: WTD_UI_NONE,
            fdwRevocationChecks: WTD_REVOKE_NONE,
            dwUnionChoice: WTD_CHOICE_FILE,
            Anonymous: WINTRUST_DATA_0 {
                pFile: &raw mut file_info,
            },
            dwStateAction: WTD_STATEACTION_VERIFY,
            dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
            ..WINTRUST_DATA::default()
        };
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        // SAFETY: `data` and `file_info` are valid, correctly sized structures that outlive
        // the call; no UI is shown (`WTD_UI_NONE`).
        let status = unsafe {
            WinVerifyTrust(
                HWND(std::ptr::null_mut()),
                &raw mut action,
                (&raw mut data).cast::<c_void>(),
            )
        };
        let result = if status == 0 {
            Ok(Some(signer_name(data.hWVTStateData).ok_or_else(|| {
                signature_error("the SDK library's signer could not be read".to_owned())
            })?))
        } else if status == TRUST_E_NOSIGNATURE.0 {
            Ok(None)
        } else {
            Err(signature_error(format!(
                "the SDK library's signature is not valid (0x{:08x})",
                status as u32
            )))
        };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        // SAFETY: releases the state allocated by the VERIFY call above, with the same data.
        let _ = unsafe {
            WinVerifyTrust(
                HWND(std::ptr::null_mut()),
                &raw mut action,
                (&raw mut data).cast::<c_void>(),
            )
        };
        result
    }

    /// Simple display name of the leaf certificate of the first signer.
    fn signer_name(state: HANDLE) -> Option<String> {
        // SAFETY: `state` is the live state handle of a successful VERIFY call; the
        // returned structures stay valid until the CLOSE call, after this function returns.
        unsafe {
            let prov = WTHelperProvDataFromStateData(state);
            if prov.is_null() {
                return None;
            }
            let sgnr = WTHelperGetProvSignerFromChain(prov, 0, false, 0);
            if sgnr.is_null() || (*sgnr).csCertChain == 0 || (*sgnr).pasCertChain.is_null() {
                return None;
            }
            let cert = (*(*sgnr).pasCertChain).pCert;
            if cert.is_null() {
                return None;
            }
            let mut buf = [0u16; 512];
            let n =
                CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, Some(&mut buf));
            let len = (n as usize).saturating_sub(1).min(buf.len());
            let name = String::from_utf16_lossy(&buf[..len]);
            (!name.trim().is_empty()).then_some(name)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn path_rules() {
        for ok in [
            r"C:\Program Files\Corsair\CORSAIR iCUE 5 Software\iCUESDK.x64_2019.dll",
            r"d:\Vendor SDK\sdk64.DLL",
            "C:/Vendor/sdk.dll",
            "C:\\Vendör\\日本語.dll",
            "C:\\Vendor\\ü.DLL",
        ] {
            assert!(check_library_path(&PathBuf::from(ok)).is_ok(), "{ok}");
        }
        for bad in [
            "iCUESDK.dll",
            r"\Vendor\sdk.dll",
            r"\\server\share\sdk.dll",
            r"\\?\C:\Vendor\sdk.dll",
            r"\\.\pipe\x.dll",
            "C:sdk.dll",
            r"C:\Vendor\..\Windows\sdk.dll",
            r"C:\Vendor\.\sdk.dll",
            r"C:\Vendor\\sdk.dll",
            r"C:\Vendor\sdk.dll:stream",
            r"C:\Vendor\sdk.exe",
            r"C:\Vendor\.dll",
            r"C:\Vendor\sdk?.dll",
            "",
            // Multi-byte names must be refused or accepted, never panic.
            "C:\\Vendor\\日本",
            "C:\\Vendor\\é",
            "C:\\Vendor\\sdk.dlé",
        ] {
            let e = check_library_path(&PathBuf::from(bad)).expect_err(bad);
            assert_eq!(e.reason(), Some("library_path"), "{bad}");
        }
    }

    #[test]
    fn signer_comparison() {
        let corsair = &["Corsair Memory, Inc."];
        assert!(signer_matches("Corsair Memory, Inc.", corsair));
        assert!(signer_matches("  corsair   memory,  INC. ", corsair));
        assert!(!signer_matches("Corsair Memory, Inc. (Evil)", corsair));
        assert!(!signer_matches("Evil Corsair Memory, Inc.", corsair));
        assert!(!signer_matches("Corsair", corsair));
        assert!(!signer_matches("", &[""]));
        assert!(signer_matches(
            "Razer USA Ltd.",
            &["Razer Inc.", "Razer USA Ltd."]
        ));
    }

    #[test]
    fn signer_policy() {
        let p = SignerPolicy::Signed(&["Logitech Inc"]);
        assert!(check_signer(p, Some("Logitech Inc")).is_ok());
        let e = check_signer(p, Some("Someone Else")).expect_err("foreign");
        assert_eq!(e.reason(), Some("signature"));
        assert_eq!(
            check_signer(p, None).expect_err("unsigned").reason(),
            Some("signature")
        );
        assert!(check_signer(SignerPolicy::UnsignedAllowed, None).is_ok());
    }
}
