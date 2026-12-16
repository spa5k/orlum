// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! "This PC" (`os:0000:0000:host`): processor load from `GetSystemTimes` deltas and memory
//! load from `GlobalMemoryStatusEx`. Both work unprivileged and as LocalSystem.

use std::time::Duration;

use orlum_core::property::ids;
use orlum_core::{
    Caps, DeviceId, DeviceInfo, DeviceKind, Error, ModeSettings, ParamValue, PropertyGroup,
    PropertySpec, PropertyUnit, Result,
};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

use crate::{Device, Frame};

/// Processor times in 100 ns units: (idle, kernel including idle, user).
#[derive(Debug, Clone, Copy)]
struct Times {
    idle: u64,
    kernel: u64,
    user: u64,
}

fn ft(f: FILETIME) -> u64 {
    (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)
}

fn system_times() -> Result<Times> {
    let (mut idle, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: the three pointers refer to live, writable FILETIME locals for the duration of
    // the call; GetSystemTimes only writes to them.
    unsafe {
        GetSystemTimes(
            Some(&raw mut idle),
            Some(&raw mut kernel),
            Some(&raw mut user),
        )
    }
    .map_err(|e| Error::device_io(format!("GetSystemTimes failed: {e}")))?;
    Ok(Times {
        idle: ft(idle),
        kernel: ft(kernel),
        user: ft(user),
    })
}

fn memory_load() -> Result<f64> {
    let mut status = MEMORYSTATUSEX {
        dwLength: u32::try_from(size_of::<MEMORYSTATUSEX>()).unwrap_or(0),
        ..Default::default()
    };
    // SAFETY: `status` is a live MEMORYSTATUSEX with `dwLength` set to its size, as the API
    // requires; the call only writes into it.
    unsafe { GlobalMemoryStatusEx(&raw mut status) }
        .map_err(|e| Error::device_io(format!("GlobalMemoryStatusEx failed: {e}")))?;
    Ok(f64::from(status.dwMemoryLoad.min(100)))
}

/// A string value under `HKLM\HARDWARE\DESCRIPTION\System\BIOS` (DMI data; no WMI).
fn bios_value(name: &str) -> Option<String> {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::{HSTRING, w};

    let value = HSTRING::from(name);
    let mut buf = [0u16; 256];
    let mut size = u32::try_from(size_of_val(&buf)).unwrap_or(0);
    // SAFETY: `buf` is a valid writable buffer of `size` bytes and both strings are
    // NUL-terminated; RegGetValueW writes at most `size` bytes and updates `size`.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("HARDWARE\\DESCRIPTION\\System\\BIOS"),
            &value,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&raw mut size),
        )
    };
    if status.is_err() {
        return None;
    }
    let chars = (size as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..chars]);
    let s = s.trim_end_matches('\0').trim().to_owned();
    (!s.is_empty()).then_some(s)
}

/// OEM placeholder strings that say nothing about the machine.
fn is_placeholder(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    [
        "to be filled",
        "system product name",
        "default string",
        "system manufacturer",
        "not applicable",
        "o.e.m.",
    ]
    .iter()
    .any(|p| l.contains(p))
}

fn first_real(names: &[&str]) -> Option<String> {
    names
        .iter()
        .filter_map(|n| bios_value(n))
        .find(|v| !is_placeholder(v))
}

pub(super) struct HostDevice {
    info: DeviceInfo,
    interval: Duration,
    last: Times,
    last_cpu: Option<f64>,
}

impl HostDevice {
    pub(super) fn open(id: DeviceId, interval: Duration) -> Result<Self> {
        let product = first_real(&["SystemProductName", "BaseBoardProduct"]);
        let vendor =
            first_real(&["SystemManufacturer", "BaseBoardManufacturer"]).unwrap_or_default();
        let name = match product {
            Some(p) => format!("This PC ({p})"),
            None => "This PC".to_owned(),
        };
        let info = DeviceInfo {
            location: id.to_string(),
            id,
            kind: DeviceKind::System,
            vendor,
            name,
            serial: None,
            zones: Vec::new(),
            modes: Vec::new(),
            caps: Caps::default(),
            min_frame_interval: Duration::from_secs(1),
            keepalive_interval: None,
            model: None,
            firmware_version: bios_value("BIOSVersion"),
            properties: vec![
                PropertySpec::number(
                    &ids::load("cpu"),
                    PropertyGroup::Sensors,
                    "Processor load",
                    0.0,
                    100.0,
                )
                .with_unit(PropertyUnit::Percent)
                .volatile(),
                PropertySpec::number(
                    &ids::load("memory"),
                    PropertyGroup::Sensors,
                    "Memory load",
                    0.0,
                    100.0,
                )
                .with_unit(PropertyUnit::Percent)
                .volatile(),
            ],
        };
        info.validate()?;
        Ok(Self {
            info,
            interval,
            last: system_times()?,
            last_cpu: None,
        })
    }

    fn cpu_load(&mut self) -> Result<f64> {
        let now = system_times()?;
        let idle = now.idle.saturating_sub(self.last.idle);
        let total = now
            .kernel
            .saturating_sub(self.last.kernel)
            .saturating_add(now.user.saturating_sub(self.last.user));
        if total == 0 {
            // Too soon after the previous read: repeat the last value if there is one.
            return self
                .last_cpu
                .ok_or_else(|| Error::device_io("no processor time has passed yet"));
        }
        self.last = now;
        let load = (1.0 - idle as f64 / total as f64).clamp(0.0, 1.0) * 100.0;
        let load = (load * 10.0).round() / 10.0;
        self.last_cpu = Some(load);
        Ok(load)
    }
}

impl Device for HostDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, _index: usize, _settings: &ModeSettings) -> Result<()> {
        Err(super::read_only(&self.info.id))
    }

    fn write_frame(&mut self, _frame: Frame<'_>) -> Result<()> {
        Err(super::read_only(&self.info.id))
    }

    fn read_properties(&mut self, ids: &[&str]) -> Result<Vec<(String, ParamValue)>> {
        let mut out = Vec::with_capacity(ids.len());
        let mut failure = None;
        for &id in ids {
            let r = match id {
                "load.cpu" => self.cpu_load(),
                "load.memory" => memory_load(),
                _ => continue,
            };
            match r {
                Ok(v) => out.push((id.to_owned(), ParamValue::Number(v))),
                Err(e) => {
                    tracing::debug!(
                        device_id = %self.info.id,
                        bus = "os",
                        driver = "host",
                        property = id,
                        error = %e,
                        "sensor read failed"
                    );
                    failure = Some(e);
                }
            }
        }
        match failure {
            Some(e) if out.is_empty() => Err(e),
            _ => Ok(out),
        }
    }

    fn property_poll_interval(&self) -> Option<Duration> {
        Some(self.interval)
    }

    fn close(&mut self) -> Result<()> {
        Ok(())
    }
}
