// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! MSI Mystic Light SDK bridge (`sdk_mysticlight`, task 6.7). Deliberately minimal (design
//! D6): initialise, list device types with their LED area counts, set one colour per LED
//! area, release. Nothing else: no styles, brightness, speed or per-LED calls.
//!
//! # Source and licence
//!
//! MSI publishes no header. The few declarations below are the publicly documented function
//! names and signatures of the "Mystic Light Software Development Kit Reference
//! Documentation" (1.0.0.08) and its samples, as recorded in
//! `docs/protocols/sdk-bridges.md` §6; nothing else from the SDK is used and no MSI file or
//! code is copied into this repository. Every page of that PDF is marked "Micro-Star INT'L
//! CO., LTD. Confidential" although MSI publishes it for download, and no licence or EULA
//! was found in the SDK package. Orlum ships no MSI file: the user downloads the SDK
//! and names `MysticLight_SDK_x64.dll` in `[bridges.mysticlight] library`. It is loaded with
//! [`crate::sdk::loader`] after its Authenticode signer was checked (Micro-Star).
//!
//! # Behaviour
//!
//! - The SDK is reported to need administrator rights, so `connect` refuses (state `error`,
//!   with a hint) unless the host runs elevated, which it does only with `--allow-elevated`.
//! - `MLAPI_Initialize`: `MLAPI_NO_IMPLEMENTED` (-3) is `app_missing`, `MLAPI_TIMEOUT` (-2)
//!   is `app_not_running`. How long the SDK itself waits before its timeout is not
//!   documented; the host's 10 s call watchdog bounds it.
//! - `MLAPI_GetDeviceInfo`: one Orlum device per device type string, with one linear
//!   zone holding one "LED" per LED area.
//! - Colours: `MLAPI_SetLedColor(type, area, R, G, B)` for each area whose colour changed.
//!   It is the one colour call that the PDF, the C++ sample and the C# sample agree on.
//!   An area that answers `MLAPI_NOT_SUPPORTED` is skipped from then on.
//! - The SDK has no per-device release; `release` stops writing and the areas keep their
//!   last colour until MSI Center changes them. `disconnect` calls `MLAPI_Release` (SDK
//!   1.0.0.08 and later).
//! - Calls run on the bridge's own thread, initialised as a single-threaded apartment (the
//!   DLL is built on ATL's single-threaded model).
//!
//! Device key: the device type string (for example `MSI_MB`); the SDK exposes no serial.

// The SDK declarations are used by the Windows FFI only.
#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use orlum_core::{Error, Result, Rgb};
use orlum_proto::bridge::{BridgeDevice, BridgeZone};

use super::common::{ColorCache, dedupe_keys, display_name, key_from};
use crate::sdk::backend::{BackendOptions, SdkBackend};
use crate::sdk::device::{MAX_DEVICES_PER_BRIDGE, MAX_LEDS_PER_DEVICE};

/// Signers accepted on `MysticLight_SDK_x64.dll`. The note records the company name of the
/// version resource; the certificate's subject is not documented, so both spellings of the
/// company are accepted.
pub(super) const SIGNERS: &[&str] = &[
    "Micro-Star Int'l Co., Ltd.",
    "Micro-Star International Co., Ltd.",
];

// MLAPI status values.
pub(super) const MLAPI_OK: i32 = 0;
pub(super) const MLAPI_ERROR: i32 = -1;
pub(super) const MLAPI_TIMEOUT: i32 = -2;
pub(super) const MLAPI_NO_IMPLEMENTED: i32 = -3;
pub(super) const MLAPI_NOT_INITIALIZED: i32 = -4;
pub(super) const MLAPI_INVALID_ARGUMENT: i32 = -101;
pub(super) const MLAPI_DEVICE_NOT_FOUND: i32 = -102;
pub(super) const MLAPI_NOT_SUPPORTED: i32 = -103;

/// The Mystic Light calls this backend makes. The real implementation is `ffi::Sdk`; tests
/// use a fake. Codes are MLAPI status values.
pub(super) trait MysticApi {
    /// `MLAPI_Initialize`.
    fn initialize(&mut self) -> i32;
    /// `MLAPI_GetDeviceInfo`: `(device type, LED area count as text)` pairs.
    fn device_info(&mut self) -> std::result::Result<Vec<(String, String)>, i32>;
    /// `MLAPI_SetLedColor(type, area, R, G, B)`.
    fn set_led_color(&mut self, device_type: &str, area: u32, color: Rgb) -> i32;
    /// `MLAPI_Release` when the library has it. Never fails.
    fn release(&mut self);
}

/// Opens the SDK library at a path.
pub(super) type OpenMystic = Box<dyn FnMut(&Path) -> Result<Box<dyn MysticApi>>>;

// ----- pure mapping ----------------------------------------------------------------------

/// The Orlum kind of a device type string. Only `MSI_MB` is attested in the SDK
/// material; everything else is `other` until observed.
pub(super) fn kind_for(device_type: &str) -> &'static str {
    match device_type {
        "MSI_MB" => "motherboard",
        _ => "other",
    }
}

fn name_for(device_type: &str) -> String {
    match device_type {
        "MSI_MB" => "MSI Motherboard".to_owned(),
        other => display_name(&format!("MSI {other}"), "MSI device"),
    }
}

/// One device type as this backend offers it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Mapped {
    pub device: BridgeDevice,
    pub device_type: String,
    pub areas: u32,
}

/// Map `MLAPI_GetDeviceInfo` to offered devices. Types listed twice, without a valid count,
/// with no area or more than 4096 are left out; at most 64 devices.
pub(super) fn map_devices(info: &[(String, String)]) -> Vec<Mapped> {
    let mut seen = BTreeSet::new();
    let mut out: Vec<Mapped> = info
        .iter()
        .filter_map(|(ty, count)| {
            let ty = ty.trim();
            let areas: u32 = count.trim().parse().ok()?;
            if ty.is_empty() || areas == 0 || u64::from(areas) > MAX_LEDS_PER_DEVICE {
                return None;
            }
            if !seen.insert(ty.to_owned()) {
                return None;
            }
            let kind = kind_for(ty);
            Some(Mapped {
                device: BridgeDevice {
                    key: key_from(ty),
                    name: name_for(ty),
                    vendor: "MSI".to_owned(),
                    kind: kind.to_owned(),
                    model: None,
                    usb: None,
                    serial: None,
                    min_frame_interval_ms: None,
                    zones: vec![BridgeZone::Linear {
                        name: "LED areas".to_owned(),
                        leds: areas,
                    }],
                },
                device_type: ty.to_owned(),
                areas,
            })
        })
        .take(MAX_DEVICES_PER_BRIDGE)
        .collect();
    let mut keys: Vec<String> = out.iter().map(|m| m.device.key.clone()).collect();
    dedupe_keys(&mut keys);
    for (m, k) in out.iter_mut().zip(keys) {
        m.device.key = k;
    }
    out
}

const NOT_RUNNING_HINT: &str = "Start MSI Center (with its Mystic Light module) and keep it running; the bridge retries on its own.";

/// The error of a failed MLAPI call.
pub(super) fn status_error(code: i32, what: &str) -> Error {
    match code {
        MLAPI_NO_IMPLEMENTED => Error::not_found(format!(
            "{what}: no supported MSI Mystic Light application was found"
        ))
        .with_reason(orlum_core::reason::APP_MISSING)
        .with_hint("Install or update MSI Center with the Mystic Light module."),
        MLAPI_TIMEOUT => Error::device_io(format!("{what}: the MSI application did not answer"))
            .with_reason(orlum_core::reason::APP_NOT_RUNNING)
            .with_hint(NOT_RUNNING_HINT),
        MLAPI_NOT_INITIALIZED => {
            Error::device_io(format!("{what}: the Mystic Light SDK lost its session"))
                .with_reason(orlum_core::reason::APP_NOT_RUNNING)
                .with_hint(NOT_RUNNING_HINT)
        }
        MLAPI_INVALID_ARGUMENT => Error::device_io(format!("{what}: invalid argument")),
        MLAPI_DEVICE_NOT_FOUND => Error::device_io(format!("{what}: the device is gone")),
        MLAPI_NOT_SUPPORTED => Error::unsupported(format!("{what}: not supported by this LED")),
        MLAPI_ERROR => Error::device_io(format!("{what} failed")),
        other => Error::device_io(format!("{what} failed (MLAPI status {other})")),
    }
}

// ----- the backend -----------------------------------------------------------------------

struct Entry {
    mapped: Mapped,
    cache: ColorCache,
    /// Areas that answered `MLAPI_NOT_SUPPORTED`.
    skip: BTreeSet<u32>,
}

pub(super) struct Mystic {
    opts: BackendOptions,
    open: OpenMystic,
    api: Option<Box<dyn MysticApi>>,
    devices: BTreeMap<String, Entry>,
}

pub(super) fn make(opts: &BackendOptions) -> Box<dyn SdkBackend> {
    Box::new(Mystic::new(opts.clone(), Box::new(open_library)))
}

#[cfg(windows)]
fn open_library(path: &Path) -> Result<Box<dyn MysticApi>> {
    Ok(Box::new(ffi::Sdk::load(path)?))
}

#[cfg(not(windows))]
fn open_library(_path: &Path) -> Result<Box<dyn MysticApi>> {
    Err(Error::unsupported(
        "the Mystic Light bridge works only on Windows",
    ))
}

impl Mystic {
    pub(super) fn new(opts: BackendOptions, open: OpenMystic) -> Self {
        Self {
            opts,
            open,
            api: None,
            devices: BTreeMap::new(),
        }
    }

    fn api(&mut self) -> Result<&mut Box<dyn MysticApi>> {
        self.api
            .as_mut()
            .ok_or_else(|| Error::device_io("the Mystic Light bridge is not connected"))
    }

    fn connect_inner(&mut self) -> Result<()> {
        let api = self.api()?;
        match api.initialize() {
            MLAPI_OK => {}
            code => return Err(status_error(code, "MLAPI_Initialize")),
        }
        let info = api
            .device_info()
            .map_err(|c| status_error(c, "MLAPI_GetDeviceInfo"))?;
        self.devices = map_devices(&info)
            .into_iter()
            .map(|m| {
                (
                    m.device.key.clone(),
                    Entry {
                        mapped: m,
                        cache: ColorCache::default(),
                        skip: BTreeSet::new(),
                    },
                )
            })
            .collect();
        Ok(())
    }
}

impl SdkBackend for Mystic {
    fn name(&self) -> &'static str {
        "mysticlight"
    }

    fn connect(&mut self) -> Result<()> {
        self.disconnect();
        if !self.opts.elevated {
            return Err(Error::permission_denied(
                "the MSI Mystic Light SDK needs administrator rights",
            )
            .with_reason(orlum_core::reason::ELEVATION_REQUIRED)
            .with_hint("Start `orlum bridge run --allow-elevated` from an administrator terminal to use sdk_mysticlight; autostart never elevates."));
        }
        let Some(path) = self.opts.library.clone() else {
            return Err(Error::not_found("the Mystic Light SDK library is not set")
                .with_reason(orlum_core::reason::APP_MISSING)
                .with_hint("Download the Mystic Light SDK from MSI and set `[bridges.mysticlight] library = 'C:\\...\\MysticLight_SDK_x64.dll'` in config.toml; Orlum does not ship MSI's library."));
        };
        self.api = Some((self.open)(&path)?);
        match self.connect_inner() {
            Ok(()) => Ok(()),
            Err(e) => {
                self.disconnect();
                Err(e)
            }
        }
    }

    fn devices(&mut self) -> Result<Vec<BridgeDevice>> {
        // Mystic Light devices are built in; the list read at connect stands.
        Ok(self
            .devices
            .values()
            .map(|e| e.mapped.device.clone())
            .collect())
    }

    fn write(&mut self, key: &str, colors: &[Rgb]) -> Result<()> {
        let Some(entry) = self.devices.get_mut(key) else {
            return Err(Error::not_found(format!("no Mystic Light device '{key}'")));
        };
        if colors.len() != entry.mapped.areas as usize {
            return Err(Error::invalid_params(format!(
                "Mystic Light device '{key}' takes {} colours, got {}",
                entry.mapped.areas,
                colors.len()
            )));
        }
        let changed = entry.cache.changed(colors);
        let device_type = entry.mapped.device_type.clone();
        let Some(api) = self.api.as_mut() else {
            return Err(Error::device_io("the Mystic Light bridge is not connected"));
        };
        for i in changed {
            let area = i as u32;
            if entry.skip.contains(&area) {
                continue;
            }
            match api.set_led_color(&device_type, area, colors[i]) {
                MLAPI_OK => {}
                MLAPI_NOT_SUPPORTED => {
                    tracing::info!(
                        bridge = "mysticlight",
                        key,
                        area,
                        "LED area does not take colours; skipped"
                    );
                    entry.skip.insert(area);
                }
                code => {
                    entry.cache.forget();
                    return Err(status_error(code, "MLAPI_SetLedColor"));
                }
            }
        }
        Ok(())
    }

    fn release(&mut self, key: &str) -> Result<()> {
        if let Some(e) = self.devices.get_mut(key) {
            e.cache.forget();
        }
        Ok(())
    }

    fn disconnect(&mut self) {
        if let Some(mut api) = self.api.take() {
            api.release();
        }
        self.devices.clear();
    }
}

impl Drop for Mystic {
    fn drop(&mut self) {
        self.disconnect();
    }
}

// ----- Windows: the real library ---------------------------------------------------------

#[cfg(windows)]
mod ffi {
    use std::path::Path;

    use orlum_core::{Error, Result, Rgb};
    use windows::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize, SAFEARRAY,
    };
    use windows::Win32::System::Ole::{
        SafeArrayDestroy, SafeArrayGetDim, SafeArrayGetElement, SafeArrayGetLBound,
        SafeArrayGetUBound, SafeArrayGetVartype,
    };
    use windows::Win32::System::Variant::VT_BSTR;
    use windows::core::BSTR;

    use super::{MysticApi, SIGNERS};
    use crate::sdk::loader::{SignerPolicy, VendorLibrary};

    // Signatures from the SDK's documentation and samples (`__cdecl`; one convention on x64).
    type InitializeFn = unsafe extern "C" fn() -> i32;
    type ReleaseFn = unsafe extern "C" fn() -> i32;
    type GetDeviceInfoFn = unsafe extern "C" fn(*mut *mut SAFEARRAY, *mut *mut SAFEARRAY) -> i32;
    /// `int MLAPI_SetLedColor(BSTR type, DWORD index, DWORD R, DWORD G, DWORD B)`.
    type SetLedColorFn = unsafe extern "C" fn(*const u16, u32, u32, u32, u32) -> i32;

    pub(super) struct Sdk {
        initialize: InitializeFn,
        release: Option<ReleaseFn>,
        get_device_info: GetDeviceInfoFn,
        set_led_color: SetLedColorFn,
        com: bool,
    }

    impl Sdk {
        /// Load and resolve the library and initialise this thread as a single-threaded
        /// apartment. The library is never unloaded (MFC/ATL code may keep threads).
        pub(super) fn load(path: &Path) -> Result<Self> {
            let lib = VendorLibrary::load(path, SignerPolicy::Signed(SIGNERS))?;
            // SAFETY: each type is the documented signature of the named export; the library
            // is leaked below, so the pointers never outlive it.
            let (initialize, release, get_device_info, set_led_color) = unsafe {
                (
                    lib.symbol::<InitializeFn>(c"MLAPI_Initialize")?,
                    lib.symbol::<ReleaseFn>(c"MLAPI_Release").ok(),
                    lib.symbol::<GetDeviceInfoFn>(c"MLAPI_GetDeviceInfo")?,
                    lib.symbol::<SetLedColorFn>(c"MLAPI_SetLedColor")?,
                )
            };
            std::mem::forget(lib);
            // SAFETY: plain COM initialisation of the bridge's own thread.
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            if hr.is_err() {
                return Err(Error::internal(format!(
                    "cannot initialise COM for the Mystic Light SDK: {}",
                    windows::core::Error::from_hresult(hr)
                )));
            }
            Ok(Self {
                initialize,
                release,
                get_device_info,
                set_led_color,
                com: true,
            })
        }
    }

    /// Copy the strings of a one-dimensional `SAFEARRAY` of `BSTR` and destroy the array.
    ///
    /// Who frees the arrays is not documented; the C# sample marshals them as `out
    /// string[]`, for which .NET destroys the native array after copying it, so the caller
    /// owns them.
    ///
    /// # Safety
    /// `sa` must be null or a SAFEARRAY the caller owns.
    unsafe fn take_strings(sa: *mut SAFEARRAY) -> Vec<String> {
        if sa.is_null() {
            return Vec::new();
        }
        // SAFETY: `sa` is a valid SAFEARRAY (caller contract); elements are copied into
        // owned BSTRs before the array is destroyed exactly once.
        unsafe {
            let read = || -> Option<Vec<String>> {
                if SafeArrayGetDim(sa) != 1 || SafeArrayGetVartype(sa).ok()? != VT_BSTR {
                    return None;
                }
                let lo = SafeArrayGetLBound(sa, 1).ok()?;
                let hi = SafeArrayGetUBound(sa, 1).ok()?;
                let mut out = Vec::new();
                for i in lo..=hi.min(lo.saturating_add(255)) {
                    let mut b = BSTR::new();
                    SafeArrayGetElement(sa, &raw const i, (&raw mut b).cast()).ok()?;
                    out.push(String::from_utf16_lossy(&b));
                }
                Some(out)
            };
            let out = read().unwrap_or_default();
            let _ = SafeArrayDestroy(sa);
            out
        }
    }

    impl MysticApi for Sdk {
        fn initialize(&mut self) -> i32 {
            // SAFETY: no arguments.
            unsafe { (self.initialize)() }
        }

        fn device_info(&mut self) -> std::result::Result<Vec<(String, String)>, i32> {
            let mut types: *mut SAFEARRAY = std::ptr::null_mut();
            let mut counts: *mut SAFEARRAY = std::ptr::null_mut();
            // SAFETY: two valid out pointers for SAFEARRAY*.
            let code = unsafe { (self.get_device_info)(&raw mut types, &raw mut counts) };
            // SAFETY: on return both are null or arrays this caller owns.
            let (types, counts) = unsafe { (take_strings(types), take_strings(counts)) };
            if code != 0 {
                return Err(code);
            }
            Ok(types.into_iter().zip(counts).collect())
        }

        fn set_led_color(&mut self, device_type: &str, area: u32, c: Rgb) -> i32 {
            let raw = BSTR::from(device_type).into_raw();
            // SAFETY: `raw` is a valid BSTR owned by this function for the call.
            let code = unsafe {
                (self.set_led_color)(raw, area, u32::from(c.r), u32::from(c.g), u32::from(c.b))
            };
            // SAFETY: `raw` came from `into_raw` above and is freed exactly once.
            drop(unsafe { BSTR::from_raw(raw) });
            code
        }

        fn release(&mut self) {
            if let Some(release) = self.release.take() {
                // SAFETY: no arguments; called once per loaded session.
                let _ = unsafe { release() };
            }
            if std::mem::take(&mut self.com) {
                // SAFETY: balances the successful CoInitializeEx of `load` on this thread.
                unsafe { CoUninitialize() };
            }
        }
    }

    impl Drop for Sdk {
        fn drop(&mut self) {
            self.release();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    use orlum_proto::bridge::BridgeState;

    use super::*;

    fn pair(t: &str, n: &str) -> (String, String) {
        (t.to_owned(), n.to_owned())
    }

    #[test]
    fn mapping() {
        let mapped = map_devices(&[
            pair("MSI_MB", "4"),
            pair("MSI_MB", "4"),
            pair("MSI_VGA", " 2 "),
            pair("MSI KB", "x"),
            pair("MSI_NONE", "0"),
        ]);
        assert_eq!(mapped.len(), 2);
        let mb = &mapped[0];
        assert_eq!(mb.device.key, "MSI_MB");
        assert_eq!(mb.device.kind, "motherboard");
        assert_eq!(mb.device.name, "MSI Motherboard");
        assert_eq!(
            mb.device.zones,
            [BridgeZone::Linear {
                name: "LED areas".into(),
                leds: 4
            }]
        );
        assert_eq!(mapped[1].device.kind, "other");
        assert_eq!(mapped[1].device.name, "MSI MSI_VGA");
        assert_eq!(mapped[1].areas, 2);
    }

    #[derive(Default)]
    struct Log {
        init: i32,
        unsupported_area: Option<u32>,
        calls: Vec<String>,
    }

    struct Fake(Rc<RefCell<Log>>);

    impl MysticApi for Fake {
        fn initialize(&mut self) -> i32 {
            let mut l = self.0.borrow_mut();
            l.calls.push("init".into());
            l.init
        }
        fn device_info(&mut self) -> std::result::Result<Vec<(String, String)>, i32> {
            Ok(vec![pair("MSI_MB", "3")])
        }
        fn set_led_color(&mut self, ty: &str, area: u32, c: Rgb) -> i32 {
            let mut l = self.0.borrow_mut();
            if l.unsupported_area == Some(area) {
                return MLAPI_NOT_SUPPORTED;
            }
            l.calls
                .push(format!("set {ty} {area} {} {} {}", c.r, c.g, c.b));
            MLAPI_OK
        }
        fn release(&mut self) {
            self.0.borrow_mut().calls.push("release".into());
        }
    }

    fn backend(log: &Rc<RefCell<Log>>, elevated: bool, library: bool) -> Mystic {
        let log = Rc::clone(log);
        Mystic::new(
            BackendOptions {
                library: library.then(|| PathBuf::from(r"C:\SDK\MysticLight_SDK_x64.dll")),
                elevated,
                loopback_file: None,
            },
            Box::new(move |_| Ok(Box::new(Fake(Rc::clone(&log))) as Box<dyn MysticApi>)),
        )
    }

    #[test]
    fn refuses_without_elevation_before_loading_anything() {
        let log = Rc::new(RefCell::new(Log::default()));
        let e = backend(&log, false, true)
            .connect()
            .expect_err("not elevated");
        assert_eq!(BridgeState::from_reason(e.reason()), BridgeState::Error);
        assert!(e.hint().is_some_and(|h| h.contains("--allow-elevated")));
        assert!(log.borrow().calls.is_empty());
    }

    #[test]
    fn missing_library_says_what_to_set() {
        let log = Rc::new(RefCell::new(Log::default()));
        let e = backend(&log, true, false)
            .connect()
            .expect_err("no library");
        assert_eq!(
            BridgeState::from_reason(e.reason()),
            BridgeState::AppMissing
        );
        assert!(
            e.hint()
                .is_some_and(|h| h.contains("[bridges.mysticlight] library"))
        );
        assert!(log.borrow().calls.is_empty());
    }

    #[test]
    fn initialize_status_becomes_bridge_state() {
        for (code, want) in [
            (MLAPI_NO_IMPLEMENTED, BridgeState::AppMissing),
            (MLAPI_TIMEOUT, BridgeState::AppNotRunning),
            (MLAPI_ERROR, BridgeState::Error),
        ] {
            let log = Rc::new(RefCell::new(Log {
                init: code,
                ..Log::default()
            }));
            let e = backend(&log, true, true).connect().expect_err("fails");
            assert_eq!(BridgeState::from_reason(e.reason()), want, "{code}");
            assert_eq!(log.borrow().calls, ["init", "release"]);
        }
    }

    #[test]
    fn one_colour_per_changed_area() {
        let log = Rc::new(RefCell::new(Log {
            unsupported_area: Some(2),
            ..Log::default()
        }));
        let mut b = backend(&log, true, true);
        b.connect().expect("connect");
        assert_eq!(b.devices().expect("devices").len(), 1);
        let red = Rgb::new(255, 0, 0);
        let green = Rgb::new(0, 255, 0);
        b.write("MSI_MB", &[red, red, red]).expect("write");
        b.write("MSI_MB", &[red, green, green]).expect("write");
        assert!(b.write("MSI_MB", &[red]).is_err());
        b.release("MSI_MB").expect("release");
        b.write("MSI_MB", &[red, green, green])
            .expect("write after release");
        b.disconnect();
        assert_eq!(
            log.borrow().calls,
            [
                "init",
                "set MSI_MB 0 255 0 0",
                "set MSI_MB 1 255 0 0",
                "set MSI_MB 1 0 255 0",
                "set MSI_MB 0 255 0 0",
                "set MSI_MB 1 0 255 0",
                "release"
            ]
        );
    }
}
