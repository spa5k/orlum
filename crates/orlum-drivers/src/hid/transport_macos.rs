// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! macOS `HidTransport` over hidapi's IOKit backend, plus open-failure classification
//! (add-macos-app D9, D10).
//!
//! The hidapi dependency is built with `macos-shared-device`, so every open is
//! non-exclusive: a keyboard whose lighting collection Orlum opens keeps typing. Opens run on
//! the hidapi thread (`hidapi_macos`). hidapi only
//! reports a failed `IOHIDDeviceOpen` as text (`"... (0xE00002E2) ..."`), so the `IOReturn` code
//! is read back from that message.

use std::ffi::CString;
use std::time::Duration;

use hidapi::{HidDevice, HidError};
use orlum_core::{Error, Result};

use crate::transport::Transport;

/// `kIOReturnNoDevice`: no such device.
const IO_RETURN_NO_DEVICE: u32 = 0xE000_02C0;
/// `kIOReturnNotPrivileged`: privilege violation.
const IO_RETURN_NOT_PRIVILEGED: u32 = 0xE000_02C1;
/// `kIOReturnExclusiveAccess`: another client holds the device exclusively.
const IO_RETURN_EXCLUSIVE_ACCESS: u32 = 0xE000_02C5;
/// `kIOReturnNotAttached`: device not attached.
const IO_RETURN_NOT_ATTACHED: u32 = 0xE000_02D9;
/// `kIOReturnNotPermitted`: not permitted (TCC: Input Monitoring not granted).
const IO_RETURN_NOT_PERMITTED: u32 = 0xE000_02E2;

/// Hint for a device macOS will not let Orlum open.
const INPUT_MONITORING_HINT: &str =
    "allow Orlum in System Settings › Privacy & Security › Input Monitoring, then restart Orlum";

/// The first `IOReturn` code written as `0x` and eight hex digits in a hidapi error message.
pub(crate) fn io_return_code(message: &str) -> Option<u32> {
    let mut rest = message;
    while let Some(at) = rest.find("0x") {
        let after = rest.get(at + 2..).unwrap_or_default();
        let hex: String = after
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .take(9)
            .collect();
        if hex.len() == 8 {
            return u32::from_str_radix(&hex, 16).ok();
        }
        rest = after;
    }
    None
}

/// Classify a failed hidapi open from its message (D10). `what` names the interface.
pub(crate) fn classify_open(message: &str, what: &str) -> Error {
    let not_found = message.contains("not found");
    match io_return_code(message) {
        Some(IO_RETURN_NOT_PERMITTED | IO_RETURN_NOT_PRIVILEGED) => {
            Error::permission_denied(format!("access to {what} was denied: {message}"))
                .with_reason(orlum_core::reason::ACCESS_DENIED)
                .with_hint(INPUT_MONITORING_HINT)
        }
        Some(IO_RETURN_EXCLUSIVE_ACCESS) => Error::device_io(format!(
            "{what} is held exclusively by another process: {message}"
        ))
        .with_reason(orlum_core::reason::BUSY)
        .with_hint("another application has this device open; close its vendor software"),
        Some(IO_RETURN_NO_DEVICE | IO_RETURN_NOT_ATTACHED) => offline(what, message),
        None if not_found => offline(what, message),
        _ => Error::device_io(format!("failed to open {what}: {message}"))
            .with_hint("retrying automatically; replug the device if this persists"),
    }
}

fn offline(what: &str, message: &str) -> Error {
    Error::device_io(format!("{what} is no longer connected: {message}"))
        .with_reason(orlum_core::reason::OFFLINE)
        .with_hint("the device was unplugged; it is picked up again when it reappears")
}

/// Open the HID interface at `path` (`DevSrvsID:<registry entry id>`) read/write, never
/// exclusively.
pub fn open_interface(path: &str, what: &str) -> Result<HidTransport> {
    let cpath =
        CString::new(path).map_err(|_| Error::device_io(format!("invalid HID path for {what}")))?;
    let label = what.to_owned();
    let device = crate::hid::hidapi_macos::with_api(move |api| {
        api.open_path(&cpath)
            .map_err(|e| classify_open(&e.to_string(), &label))
    })?;
    Ok(HidTransport { device })
}

/// [`Transport`] over one opened HID interface. Errors keep the `IOReturn` code in the message.
pub struct HidTransport {
    device: HidDevice,
}

impl HidTransport {
    /// Raw report descriptor (the IORegistry `ReportDescriptor` property).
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

fn io_error(op: &str, e: &HidError) -> Error {
    let message = e.to_string();
    let err = Error::device_io(format!("HID {op} failed: {message}"));
    let gone = matches!(
        io_return_code(&message),
        Some(IO_RETURN_NO_DEVICE | IO_RETURN_NOT_ATTACHED)
    ) || message.contains("disconnected");
    if gone {
        err.with_hint("the device was disconnected")
    } else {
        err
    }
}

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

#[cfg(test)]
mod tests {
    use orlum_core::{ErrorCode, reason};

    use super::{classify_open, io_return_code};

    /// The message hidapi's IOKit backend writes when `IOHIDDeviceOpen` fails.
    fn open_failed(code: u32) -> String {
        format!(
            "hid_open_path: failed to open IOHIDDevice from mach entry: (0x{code:08X}) (iokit/common) not permitted"
        )
    }

    #[test]
    fn reads_the_io_return_code_from_a_hidapi_message() {
        assert_eq!(io_return_code(&open_failed(0xE000_02E2)), Some(0xE000_02E2));
        assert_eq!(
            io_return_code("IOHIDDeviceSetReport failed: (0xe00002d9) not attached"),
            Some(0xE000_02D9)
        );
        assert_eq!(io_return_code("Device is disconnected"), None);
        // Too short, too long and not hex: no code.
        assert_eq!(io_return_code("0x1234 and 0x123456789 and 0xZZ"), None);
    }

    #[test]
    fn input_monitoring_denials_are_access_denied() {
        for code in [0xE000_02E2, 0xE000_02C1] {
            let e = classify_open(&open_failed(code), "lighting interface of hid:1234:5678:x");
            assert_eq!(e.code(), ErrorCode::PermissionDenied);
            assert_eq!(e.reason(), Some(reason::ACCESS_DENIED));
            assert!(e.hint().is_some_and(|h| h.contains("Input Monitoring")));
        }
    }

    #[test]
    fn exclusive_access_is_busy() {
        let e = classify_open(&open_failed(0xE000_02C5), "x");
        assert_eq!(e.code(), ErrorCode::DeviceIo);
        assert_eq!(e.reason(), Some(reason::BUSY));
    }

    #[test]
    fn a_missing_device_is_offline() {
        for message in [
            open_failed(0xE000_02C0),
            open_failed(0xE000_02D9),
            "hid_open_path: device mach entry not found with the given path".to_owned(),
        ] {
            let e = classify_open(&message, "x");
            assert_eq!(e.code(), ErrorCode::DeviceIo, "{message}");
            assert_eq!(e.reason(), Some(reason::OFFLINE), "{message}");
        }
    }

    #[test]
    fn anything_else_is_a_plain_device_io_error() {
        for message in [
            open_failed(0xE000_02BC),
            "hid_open_path: failed to create IOHIDDevice from the mach entry".to_owned(),
        ] {
            let e = classify_open(&message, "x");
            assert_eq!(e.code(), ErrorCode::DeviceIo);
            assert_eq!(e.reason(), None);
        }
    }
}
