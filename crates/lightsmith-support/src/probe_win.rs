// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Windows Level 1 read-only HID report probe (`HidD_GetFeature` / `HidD_GetInputReport`).
//!
//! Safety invariant: NO write/SET functions (`HidD_SetFeature`, `HidD_SetOutputReport`,
//! `WriteFile`) are imported or callable from this module.

use lightsmith_core::{Error, Result};
use windows::Win32::Devices::HumanInterfaceDevice::{HidD_GetFeature, HidD_GetInputReport};
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::core::PCWSTR;

use crate::probe::HidProbeBackend;

/// Windows read-only HID probe backend.
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsProbeBackend;

struct ReadOnlyHandle(HANDLE);

impl ReadOnlyHandle {
    fn open(path: &str) -> Result<Self> {
        let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        // Try read-only shared access first; fall back to zero-access query handle (which
        // still supports `HidD_GetFeature` on system keyboards/mice). Never requests GENERIC_WRITE.
        // SAFETY: `wide` is NUL-terminated and alive for both calls.
        let handle = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
            .or_else(|_| {
                CreateFileW(
                    PCWSTR(wide.as_ptr()),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    None,
                )
            })
        }
        .map_err(|e| Error::device_io(format!("cannot open HID collection read-only: {e}")))?;
        if handle == INVALID_HANDLE_VALUE || handle.is_invalid() {
            return Err(Error::device_io("invalid HID handle"));
        }
        Ok(Self(handle))
    }
}

impl Drop for ReadOnlyHandle {
    fn drop(&mut self) {
        // SAFETY: `self.0` was opened by `CreateFileW` and is closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl HidProbeBackend for WindowsProbeBackend {
    fn get_feature_report(&mut self, path: &str, report_id: u8, len: usize) -> Result<Vec<u8>> {
        let handle = ReadOnlyHandle::open(path)?;
        let size = len.max(2);
        let mut buf = vec![0u8; size];
        buf[0] = report_id;
        // SAFETY: `handle.0` is valid and `buf` holds `size` writable bytes with `buf[0] == report_id`.
        let ok = unsafe { HidD_GetFeature(handle.0, buf.as_mut_ptr().cast(), size as u32) };
        if ok == 0 {
            let err = windows::core::Error::from_thread();
            return Err(Error::device_io(format!(
                "HidD_GetFeature(0x{report_id:02x}) failed: {err}"
            )));
        }
        Ok(buf)
    }

    fn get_input_report(&mut self, path: &str, report_id: u8, len: usize) -> Result<Vec<u8>> {
        let handle = ReadOnlyHandle::open(path)?;
        let size = len.max(2);
        let mut buf = vec![0u8; size];
        buf[0] = report_id;
        // SAFETY: `handle.0` is valid and `buf` holds `size` writable bytes with `buf[0] == report_id`.
        let ok = unsafe { HidD_GetInputReport(handle.0, buf.as_mut_ptr().cast(), size as u32) };
        if ok == 0 {
            let err = windows::core::Error::from_thread();
            return Err(Error::device_io(format!(
                "HidD_GetInputReport(0x{report_id:02x}) failed: {err}"
            )));
        }
        Ok(buf)
    }
}
