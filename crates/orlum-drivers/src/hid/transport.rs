// SPDX-License-Identifier: GPL-3.0-or-later
//! `HidTransport`: the driver [`Transport`] over a hidapi device, plus open-failure
//! classification (design D5).
//!
//! HID I/O exists on Windows and macOS (`transport_macos.rs`). Elsewhere [`open_interface`]
//! fails with `unsupported` and a [`HidTransport`] can never exist, so drivers need no per-OS
//! open code.

#[cfg(windows)]
use std::ffi::CString;
#[cfg(not(target_os = "macos"))]
use std::time::Duration;

#[cfg(windows)]
use hidapi::{HidDevice, HidError};
#[cfg(not(target_os = "macos"))]
use orlum_core::{Error, Result};

#[cfg(not(target_os = "macos"))]
use crate::transport::Transport;

#[cfg(target_os = "macos")]
#[path = "transport_macos.rs"]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{HidTransport, open_interface};

#[cfg(windows)]
const ERROR_FILE_NOT_FOUND: i32 = 2;
#[cfg(windows)]
const ERROR_PATH_NOT_FOUND: i32 = 3;
#[cfg(windows)]
const ERROR_ACCESS_DENIED: i32 = 5;
#[cfg(windows)]
const ERROR_SHARING_VIOLATION: i32 = 32;
#[cfg(windows)]
const ERROR_DEVICE_NOT_CONNECTED: i32 = 1167;

#[cfg(windows)]
fn os_code(e: &HidError) -> Option<i32> {
    match e {
        HidError::IoError { error } => error.raw_os_error(),
        _ => None,
    }
}

/// Map an OS error code from opening a HID interface onto a classified [`Error`] (D5).
#[cfg(windows)]
pub(crate) fn classify_open(code: Option<i32>, what: &str, detail: &str) -> Error {
    match code {
        Some(ERROR_SHARING_VIOLATION) => Error::device_io(format!(
            "{what} is held exclusively by another process: {detail}"
        ))
        .with_reason(orlum_core::reason::BUSY)
        .with_hint("another application has this device open; close its vendor software"),
        Some(ERROR_ACCESS_DENIED) => {
            Error::permission_denied(format!("access to {what} was denied: {detail}"))
                .with_reason(orlum_core::reason::ACCESS_DENIED)
                .with_hint(
                    "Windows denied access to this HID interface; another application may own it, or run the Orlum service",
                )
        }
        Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND | ERROR_DEVICE_NOT_CONNECTED) => {
            Error::device_io(format!("{what} is no longer connected: {detail}"))
                .with_reason(orlum_core::reason::OFFLINE)
                .with_hint("the device was unplugged; it is picked up again when it reappears")
        }
        _ => Error::device_io(format!("failed to open {what}: {detail}"))
            .with_hint("retrying automatically; replug the device if this persists"),
    }
}

/// Open the HID interface at `path` read/write.
///
/// hidapi silently falls back to a no-access handle when a read/write open fails, which
/// would hide sharing violations. A plain read/write `CreateFileW` probe first gives the
/// real Win32 error for classification.
#[cfg(windows)]
pub fn open_interface(path: &str, what: &str) -> Result<HidTransport> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ_WRITE: u32 = 0x1 | 0x2;
    let probe = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(FILE_SHARE_READ_WRITE)
        .open(path);
    match probe {
        Ok(file) => drop(file),
        Err(e) => return Err(classify_open(e.raw_os_error(), what, &e.to_string())),
    }
    let cpath =
        CString::new(path).map_err(|_| Error::device_io(format!("invalid HID path for {what}")))?;
    // `HidApi::new_without_enumerate` panics once the bus scan has initialised hidapi with
    // discovery in this process, so pay for the enumeration on open instead.
    let api =
        hidapi::HidApi::new().map_err(|e| Error::device_io("hidapi init failed").with_source(e))?;
    let device = api
        .open_path(&cpath)
        .map_err(|e| classify_open(os_code(&e), what, &e.to_string()))?;
    Ok(HidTransport { device })
}

/// Open the HID interface at `path` read/write: HID devices are not supported on this OS.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn open_interface(path: &str, what: &str) -> Result<HidTransport> {
    let _ = path;
    Err(
        Error::unsupported(format!("HID devices are not supported on this OS ({what})"))
            .with_reason(orlum_core::reason::UNSUPPORTED),
    )
}

/// [`Transport`] over one opened HID interface. Errors keep the Win32 code in the message.
#[cfg(windows)]
pub struct HidTransport {
    device: HidDevice,
}

/// [`Transport`] over one opened HID interface; uninhabited on this OS.
#[cfg(not(any(windows, target_os = "macos")))]
pub struct HidTransport {
    never: std::convert::Infallible,
}

#[cfg(not(any(windows, target_os = "macos")))]
impl HidTransport {
    /// Raw report descriptor.
    pub fn report_descriptor(&self) -> Result<Vec<u8>> {
        match self.never {}
    }
}

// Drivers drop the transport explicitly to close the device early, as on Windows.
#[cfg(not(any(windows, target_os = "macos")))]
impl Drop for HidTransport {
    fn drop(&mut self) {
        match self.never {}
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
impl Transport for HidTransport {
    fn write(&mut self, _data: &[u8]) -> Result<usize> {
        match self.never {}
    }

    fn send_feature_report(&mut self, _data: &[u8]) -> Result<()> {
        match self.never {}
    }

    fn get_feature_report(&mut self, _buf: &mut [u8]) -> Result<usize> {
        match self.never {}
    }

    fn read_timeout(&mut self, _buf: &mut [u8], _timeout: Duration) -> Result<usize> {
        match self.never {}
    }
}

#[cfg(windows)]
impl HidTransport {
    /// Raw report descriptor (reconstructed from preparsed data on Windows).
    pub fn report_descriptor(&self) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; 4096];
        let n = self
            .device
            .get_report_descriptor(&mut buf)
            .map_err(|e| io_error("get report descriptor", &e))?;
        buf.truncate(n);
        Ok(buf)
    }
}

#[cfg(windows)]
fn io_error(op: &str, e: &HidError) -> Error {
    let err = Error::device_io(format!("HID {op} failed: {e}"));
    match os_code(e) {
        Some(ERROR_FILE_NOT_FOUND | ERROR_DEVICE_NOT_CONNECTED) => {
            err.with_hint("the device was disconnected")
        }
        _ => err,
    }
}

#[cfg(windows)]
impl Transport for HidTransport {
    fn write(&mut self, data: &[u8]) -> Result<usize> {
        self.device.write(data).map_err(|e| io_error("write", &e))
    }

    fn send_feature_report(&mut self, data: &[u8]) -> Result<()> {
        self.device
            .send_feature_report(data)
            .map_err(|e| io_error("set feature report", &e))
    }

    fn get_feature_report(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.device
            .get_feature_report(buf)
            .map_err(|e| io_error("get feature report", &e))
    }

    fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize> {
        let ms = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        self.device
            .read_timeout(buf, ms)
            .map_err(|e| io_error("read", &e))
    }
}
