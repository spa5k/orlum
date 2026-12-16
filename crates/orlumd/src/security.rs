// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Security descriptors (pipe and data directory), elevation probe and token helpers.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use orlum_core::{Error, Result};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    GetNamedSecurityInfoW, ProgressInvokeNever, SDDL_REVISION_1, SE_FILE_OBJECT,
    TreeResetNamedSecurityInfoW,
};
use windows::Win32::Security::{
    ACL, CheckTokenMembership, CreateWellKnownSid, DACL_SECURITY_INFORMATION,
    GetSecurityDescriptorDacl, GetSecurityDescriptorOwner, GetTokenInformation, IsWellKnownSid,
    OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_ATTRIBUTES, TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_USER, TokenElevation, TokenUser,
    WinBuiltinAdministratorsSid, WinLocalSystemSid,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{BOOL, PCWSTR, PWSTR};

/// Service-mode pipe: SYSTEM and Administrators full access; Interactive Users
/// `FILE_GENERIC_READ | FILE_WRITE_DATA | FILE_WRITE_EA | FILE_WRITE_ATTRIBUTES` (no
/// `FILE_CREATE_PIPE_INSTANCE`).
pub const PIPE_SERVICE_SDDL: &str = "O:SYG:SYD:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x0012019b;;;IU)";

/// Service data directory: owner Administrators, protected DACL, SYSTEM/Administrators full
/// control, Users read & execute, inherited by children.
pub const DATA_DIR_SDDL: &str =
    "O:BAG:BAD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)";

/// Folders of the service data directory that hold secrets (`hue`: bridge keys): owner
/// Administrators, protected DACL, SYSTEM/Administrators full control and nobody else.
pub const SECRET_DIR_SDDL: &str = "O:BAG:BAD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";

/// Sub-folders of the data directory that get [`SECRET_DIR_SDDL`].
pub const SECRET_DIRS: &[&str] = &["hue"];

/// Run-mode pipe SDDL: owner-only access for the current token's user.
pub fn pipe_run_mode_sddl() -> Result<String> {
    Ok(format!("D:P(A;;GA;;;{})", current_user_sid_string()?))
}

/// An owned `SECURITY_ATTRIBUTES` with a security descriptor parsed from SDDL. The descriptor is
/// freed with `LocalFree` on drop.
#[derive(Debug)]
pub struct SecurityAttrs {
    attrs: Box<SECURITY_ATTRIBUTES>,
    sd: PSECURITY_DESCRIPTOR,
}

// SAFETY: the descriptor is an immutable heap allocation exclusively owned by this value; the
// raw pointers are never shared mutably, so moving or sharing it across threads is sound.
unsafe impl Send for SecurityAttrs {}
// SAFETY: see above; nothing mutates the descriptor after construction.
unsafe impl Sync for SecurityAttrs {}

impl SecurityAttrs {
    /// Parse `sddl` into a self-relative security descriptor.
    pub fn from_sddl(sddl: &str) -> Result<Self> {
        let sd = sddl_to_sd(sddl)?;
        let attrs = Box::new(SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: false.into(),
        });
        Ok(Self { attrs, sd })
    }

    /// Attributes for the service-mode pipe.
    pub fn service_pipe() -> Result<Self> {
        Self::from_sddl(PIPE_SERVICE_SDDL)
    }

    /// Attributes for the run-mode (owner-only) pipe.
    pub fn run_mode_pipe() -> Result<Self> {
        Self::from_sddl(&pipe_run_mode_sddl()?)
    }

    /// Pointer to the `SECURITY_ATTRIBUTES`, e.g. for
    /// `ServerOptions::create_with_security_attributes_raw`. Valid while `self` lives.
    pub fn as_ptr(&self) -> *mut c_void {
        (&raw const *self.attrs).cast_mut().cast()
    }

    /// Pointer to the security descriptor itself. Valid while `self` lives.
    pub fn descriptor_ptr(&self) -> *mut c_void {
        self.sd.0
    }
}

impl Drop for SecurityAttrs {
    fn drop(&mut self) {
        free_local(self.sd.0);
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn free_local(ptr: *mut c_void) {
    if !ptr.is_null() {
        // SAFETY: `ptr` was LocalAlloc'd by a Win32 API and is freed exactly once.
        unsafe {
            LocalFree(Some(HLOCAL(ptr)));
        }
    }
}

fn sddl_to_sd(sddl: &str) -> Result<PSECURITY_DESCRIPTOR> {
    let w = wide(sddl);
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `w` is NUL-terminated and outlives the call; `sd` receives a LocalAlloc'd
    // descriptor that the caller frees.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(w.as_ptr()),
            SDDL_REVISION_1,
            &raw mut sd,
            None,
        )
    }
    .map_err(|e| Error::internal(format!("invalid security descriptor {sddl:?}")).with_source(e))?;
    Ok(sd)
}

/// Closes a token handle on drop.
struct Token(HANDLE);

impl Token {
    fn current() -> Result<Self> {
        let mut h = HANDLE::default();
        // SAFETY: GetCurrentProcess returns a pseudo handle; `h` is a valid out pointer.
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut h) }
            .map_err(|e| Error::internal("cannot open the process token").with_source(e))?;
        Ok(Self(h))
    }

    /// Raw `GetTokenInformation` output in a pointer-aligned buffer.
    fn info(&self, class: windows::Win32::Security::TOKEN_INFORMATION_CLASS) -> Result<Vec<u64>> {
        let mut len = 0u32;
        // SAFETY: size query without a buffer; `len` is a valid out pointer. The expected
        // ERROR_INSUFFICIENT_BUFFER failure is ignored.
        let _ = unsafe { GetTokenInformation(self.0, class, None, 0, &raw mut len) };
        let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
        // Pass exactly the queried size: fixed-size classes such as TokenElevation fail with
        // ERROR_BAD_LENGTH when the length is larger than the structure.
        let size = len;
        // SAFETY: `buf` provides at least `size` writable, aligned bytes.
        unsafe {
            GetTokenInformation(
                self.0,
                class,
                Some(buf.as_mut_ptr().cast()),
                size,
                &raw mut len,
            )
        }
        .map_err(|e| Error::internal("cannot query the process token").with_source(e))?;
        Ok(buf)
    }
}

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: the handle came from OpenProcessToken and is closed exactly once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// String SID (`S-1-5-21-...`) of the current process token's user.
pub fn current_user_sid_string() -> Result<String> {
    let buf = Token::current()?.info(TokenUser)?;
    // SAFETY: `buf` holds a TOKEN_USER written by GetTokenInformation; its SID lives in `buf`.
    let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    sid_to_string(sid)
}

fn sid_to_string(sid: PSID) -> Result<String> {
    let mut out = PWSTR::null();
    // SAFETY: `sid` is a valid SID; `out` receives a LocalAlloc'd string freed below.
    unsafe { ConvertSidToStringSidW(sid, &raw mut out) }
        .map_err(|e| Error::internal("cannot format SID").with_source(e))?;
    // SAFETY: `out` is a valid NUL-terminated string returned above.
    let s = unsafe { out.to_string() };
    free_local(out.0.cast());
    s.map_err(|e| Error::internal("invalid SID string").with_source(e))
}

/// Whether the process token is elevated and a member of the Administrators group.
pub fn is_elevated() -> bool {
    let Ok(token) = Token::current() else {
        return false;
    };
    let Ok(buf) = token.info(TokenElevation) else {
        return false;
    };
    // SAFETY: `buf` holds a TOKEN_ELEVATION written by GetTokenInformation.
    let elevated = unsafe { (*buf.as_ptr().cast::<TOKEN_ELEVATION>()).TokenIsElevated } != 0;
    elevated && is_admin_member()
}

/// Whether the client of the named pipe `pipe` (a connected server-end handle on which a
/// message has been read) holds an elevated Administrators token (zone-resize design D3).
///
/// Impersonates the client just long enough to open its token, then reverts. The token is
/// checked as-is: under UAC a filtered (non-elevated) admin token carries Administrators as
/// deny-only, so the membership check fails for it. Any failure counts as "not elevated".
pub fn pipe_client_is_elevated_admin(pipe: HANDLE) -> bool {
    use windows::Win32::Security::RevertToSelf;
    use windows::Win32::System::Pipes::ImpersonateNamedPipeClient;
    use windows::Win32::System::Threading::{GetCurrentThread, OpenThreadToken};

    // SAFETY: `pipe` is a valid, connected named-pipe server handle for this call.
    if let Err(e) = unsafe { ImpersonateNamedPipeClient(pipe) } {
        tracing::debug!(error = %e, "cannot impersonate the pipe client");
        return false;
    }
    let mut token = HANDLE::default();
    // SAFETY: GetCurrentThread returns a pseudo handle; `token` is a valid out pointer.
    // `OpenAsSelf` checks access against the service's own token, not the client's.
    let opened = unsafe { OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, true, &raw mut token) };
    // SAFETY: ends the impersonation started above on this thread.
    if let Err(e) = unsafe { RevertToSelf() } {
        // Continuing would run this thread as the client; stop instead.
        tracing::error!(error = %e, "RevertToSelf failed after impersonating a pipe client");
        std::process::abort();
    }
    if let Err(e) = opened {
        tracing::debug!(error = %e, "cannot open the pipe client's token");
        return false;
    }
    let token = Token(token);
    admin_member(Some(token.0))
}

fn is_admin_member() -> bool {
    admin_member(None)
}

/// Whether `token` (an impersonation token, or the calling thread's effective token for
/// `None`) is an enabled member of Administrators.
fn admin_member(token: Option<HANDLE>) -> bool {
    // SECURITY_MAX_SID_SIZE is 68 bytes.
    let mut sid_buf = [0u64; 9];
    let mut size = (sid_buf.len() * 8) as u32;
    let sid = PSID(sid_buf.as_mut_ptr().cast());
    // SAFETY: `sid` points to `size` writable bytes, large enough for any SID.
    if unsafe { CreateWellKnownSid(WinBuiltinAdministratorsSid, None, Some(sid), &raw mut size) }
        .is_err()
    {
        return false;
    }
    let mut member = BOOL(0);
    // SAFETY: `sid` is a valid SID; `token` is a valid impersonation token handle, or `None`
    // to check the calling thread's effective token.
    unsafe { CheckTokenMembership(token, sid, &raw mut member) }.is_ok() && member.as_bool()
}

/// Set owner Administrators and the protected data-directory DACL on `path`, and reset every
/// child's ACL to inherit it (removing explicit ACEs), even if the directory already existed.
pub fn apply_data_dir_acl(path: &Path) -> Result<()> {
    apply_tree_acl(path, DATA_DIR_SDDL)
}

/// Set the secrets-folder DACL ([`SECRET_DIR_SDDL`]) on `path` and everything below it. Run
/// after [`apply_data_dir_acl`], which resets every child of the data directory to inherit
/// the Users-readable ACL.
pub fn apply_secret_dir_acl(path: &Path) -> Result<()> {
    apply_tree_acl(path, SECRET_DIR_SDDL)
}

/// Whether `path` is owned by Administrators or SYSTEM, as the folders an elevated install
/// creates are. A folder an ordinary user created is owned by that user.
pub fn is_admin_owned(path: &Path) -> Result<bool> {
    let path_w: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut owner = PSID::default();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `path_w` is NUL-terminated; the out pointers are valid. `owner` points into `sd`,
    // which is LocalAlloc'd and freed below.
    let status = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(path_w.as_ptr()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&raw mut owner),
            None,
            None,
            None,
            &raw mut sd,
        )
    };
    status.ok().map_err(|e| {
        Error::internal(format!("cannot read the owner of {}", path.display())).with_source(e)
    })?;
    // SAFETY: `owner` is a valid SID inside `sd`, which is still alive.
    let trusted = unsafe {
        IsWellKnownSid(owner, WinBuiltinAdministratorsSid).as_bool()
            || IsWellKnownSid(owner, WinLocalSystemSid).as_bool()
    };
    free_local(sd.0);
    Ok(trusted)
}

fn apply_tree_acl(path: &Path, sddl: &str) -> Result<()> {
    let attrs = SecurityAttrs::from_sddl(sddl)?;
    let sd = PSECURITY_DESCRIPTOR(attrs.descriptor_ptr());

    let mut owner = PSID::default();
    let mut owner_defaulted = BOOL(0);
    let mut dacl_present = BOOL(0);
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut dacl_defaulted = BOOL(0);
    // SAFETY: `sd` is a valid descriptor kept alive by `attrs`; the out pointers are valid and
    // the returned pointers point inside `sd`.
    unsafe {
        GetSecurityDescriptorOwner(sd, &raw mut owner, &raw mut owner_defaulted).and_then(|()| {
            GetSecurityDescriptorDacl(
                sd,
                &raw mut dacl_present,
                &raw mut dacl,
                &raw mut dacl_defaulted,
            )
        })
    }
    .map_err(|e| Error::internal("cannot read the data-directory descriptor").with_source(e))?;

    let path_w: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `path_w` is NUL-terminated; `owner` and `dacl` point inside `sd`, which outlives
    // the call; no progress callback is used.
    let status = unsafe {
        TreeResetNamedSecurityInfoW(
            PCWSTR(path_w.as_ptr()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION
                | DACL_SECURITY_INFORMATION
                | PROTECTED_DACL_SECURITY_INFORMATION,
            Some(owner),
            None,
            Some(dacl),
            None,
            false,
            None,
            ProgressInvokeNever,
            None,
        )
    };
    status.ok().map_err(|e| {
        Error::internal(format!(
            "cannot set the access control list on {}",
            path.display()
        ))
        .with_source(e)
    })
}
