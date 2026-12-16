// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The Logitech bridge (`sdk_logitech`): the Logitech Gaming LED SDK engine installed with
//! Logitech G HUB (or Logitech Gaming Software 8.55+), loaded in process
//! (`docs/protocols/sdk-bridges.md`, section 4).
//!
//! Finding it: the SDK's own shim looks the engine DLL up under
//! `SOFTWARE\Classes\CLSID\{A6519E67-7632-4375-AFDF-CAA889744403}\ServerBinary`; the bridge
//! reads the same entry (HKLM first, then HKCU; as the key's default value or as a value
//! named `ServerBinary`) and loads that file through [`crate::sdk::loader`]: absolute path,
//! restricted search, Authenticode signer "Logitech Inc". Orlum ships no Logitech
//! file. The library is never unloaded once loaded (vendor threads may outlive
//! `LogiLedShutdown`).
//!
//! The SDK cannot list devices: it addresses capability classes and device types, and
//! every call applies to every connected device of that type. The bridge offers fixed
//! devices; the **device key is the class**:
//!
//! - `perkey-keyboard`: per-key keyboards, the 6 x 21 bitmap of
//!   `LogiLedSetLightingFromBitmap` (B, G, R, A per key as Logitech's `G910_SAMPLE`
//!   fills it; alpha 255 on every key);
//! - `zone-keyboard` (6 zones), `zone-mouse` (2), `zone-mousemat` (1), `zone-headset` (2),
//!   `zone-speaker` (4): `LogiLedSetLightingForTargetZone` per zone id, LEDs in zone id
//!   order, colours in percent. Zone counts come from the SDK documentation's per-model
//!   table (G213, G560, G633/G933, G303/G403/G703/G900/G903, POWERPLAY); the SDK cannot be
//!   asked.
//!
//! Control: `LogiLedInitWithName` takes control ("the latest one will take over control")
//! and saves the current lighting; `LogiLedShutdown` restores it and gives control back.
//! `connect` therefore only probes (init, version, shutdown); the first frame initialises
//! the SDK again and holds it. `release` of one class shuts the SDK down (restoring every
//! device) and, while other classes are still held, initialises it again and sends their
//! last frames. `disconnect` shuts it down.
//!
//! FFI: the declarations below are written from the function list of `LogitechLEDLib.h`
//! (Logitech Gaming LED SDK 9.00, "Copyright (C) 2011-2014 Logitech. All rights
//! reserved.", proprietary Logitech EULA) as recorded in the protocol note; no Logitech
//! header or binary is part of Orlum. `__cdecl`, undecorated exports, C++ `bool`
//! returns (read as a byte).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use orlum_core::{Error, Result, Rgb};
use orlum_proto::bridge::{BridgeDevice, BridgeState, BridgeZone};

use crate::sdk::backend::{BackendOptions, SdkBackend};
use crate::sdk::spec;

/// `LOGI_LED_BITMAP_WIDTH`.
pub(super) const BITMAP_WIDTH: usize = 21;
/// `LOGI_LED_BITMAP_HEIGHT`.
pub(super) const BITMAP_HEIGHT: usize = 6;
/// `LOGI_LED_BITMAP_BYTES_PER_KEY`.
pub(super) const BITMAP_BYTES_PER_KEY: usize = 4;
/// `LOGI_LED_BITMAP_SIZE` (504).
pub(super) const BITMAP_SIZE: usize = BITMAP_WIDTH * BITMAP_HEIGHT * BITMAP_BYTES_PER_KEY;
/// `LOGI_DEVICETYPE_ALL` (monochrome | RGB | per-key RGB).
pub(super) const DEVICETYPE_ALL: i32 = 7;
/// Name the SDK shows for this client.
#[cfg_attr(not(windows), allow(dead_code))]
const CLIENT_NAME: &std::ffi::CStr = c"Orlum";
/// "Do not call this function immediately after LogiLedInit()": pause before the first
/// call that sets lighting after an init.
const INIT_SETTLE: Duration = Duration::from_millis(500);
/// Signers accepted for the engine library (the SDK wrapper is signed "Logitech Inc").
#[cfg_attr(not(windows), allow(dead_code))]
const SIGNERS: &[&str] = &["Logitech Inc", "Logitech Inc.", "Logitech Europe S.A."];
/// `CLSID` under which Logitech registers the LED engine.
#[cfg_attr(not(windows), allow(dead_code))]
const ENGINE_CLSID: &str = "{A6519E67-7632-4375-AFDF-CAA889744403}";

/// `LogiLed::DeviceType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
enum DeviceType {
    Keyboard = 0x0,
    Mouse = 0x3,
    Mousemat = 0x4,
    Headset = 0x8,
    Speaker = 0xe,
}

/// One device the bridge offers.
#[derive(Debug)]
struct Class {
    key: &'static str,
    name: &'static str,
    kind: &'static str,
    /// `None`: the per-key bitmap; otherwise the zoned device type and its zone count.
    zones: Option<(DeviceType, u32)>,
}

static CLASSES: [Class; 6] = [
    Class {
        key: "perkey-keyboard",
        name: "Logitech per-key keyboards",
        kind: "keyboard",
        zones: None,
    },
    Class {
        key: "zone-keyboard",
        name: "Logitech zoned keyboards",
        kind: "keyboard",
        zones: Some((DeviceType::Keyboard, 6)),
    },
    Class {
        key: "zone-mouse",
        name: "Logitech mice",
        kind: "mouse",
        zones: Some((DeviceType::Mouse, 2)),
    },
    Class {
        key: "zone-mousemat",
        name: "Logitech mouse mats",
        kind: "mousepad",
        zones: Some((DeviceType::Mousemat, 1)),
    },
    Class {
        key: "zone-headset",
        name: "Logitech headsets",
        kind: "headset",
        zones: Some((DeviceType::Headset, 2)),
    },
    Class {
        key: "zone-speaker",
        name: "Logitech speakers",
        kind: "speaker",
        zones: Some((DeviceType::Speaker, 4)),
    },
];

impl Class {
    fn leds(&self) -> usize {
        match self.zones {
            None => BITMAP_WIDTH * BITMAP_HEIGHT,
            Some((_, n)) => n as usize,
        }
    }
}

fn class(key: &str) -> Option<&'static Class> {
    CLASSES.iter().find(|c| c.key == key)
}

fn device(class: &Class) -> BridgeDevice {
    let zone = match class.zones {
        None => BridgeZone::Matrix {
            name: "Keys".into(),
            rows: BITMAP_HEIGHT as u32,
            cols: BITMAP_WIDTH as u32,
        },
        Some((_, leds)) => BridgeZone::Linear {
            name: "Zones".into(),
            leds,
        },
    };
    BridgeDevice {
        key: class.key.to_owned(),
        name: class.name.to_owned(),
        vendor: "Logitech".to_owned(),
        kind: class.kind.to_owned(),
        model: None,
        usb: None,
        serial: None,
        min_frame_interval_ms: None,
        zones: vec![zone],
    }
}

/// The 504-byte bitmap for 126 colours (6 rows of 21, row-major from the top left):
/// B, G, R, A per key, alpha 255 so that every key is set.
fn bitmap(colors: &[Rgb]) -> [u8; BITMAP_SIZE] {
    let mut out = [0u8; BITMAP_SIZE];
    let (keys, _) = out.as_chunks_mut::<BITMAP_BYTES_PER_KEY>();
    for (px, c) in keys.iter_mut().zip(colors) {
        *px = [c.b, c.g, c.r, 0xff];
    }
    out
}

/// A colour channel as the SDK's percentage (0..=100, rounded).
fn percent(v: u8) -> i32 {
    ((u32::from(v) * 100 + 127) / 255) as i32
}

/// Expand `%NAME%` references with `lookup` (unknown names are kept as written) and strip
/// surrounding quotes and white space from a registry path.
#[cfg_attr(not(windows), allow(dead_code))]
fn expand_registry_path(raw: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    let raw = raw.trim().trim_matches('"').trim();
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => {
                let name = &after[..end];
                match lookup(name) {
                    Some(v) => out.push_str(&v),
                    None => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn hint(state: BridgeState) -> String {
    spec::spec("logitech", false)
        .and_then(|s| s.hint(state))
        .unwrap_or_default()
}

fn not_running() -> Error {
    Error::device_io("Logitech G HUB does not accept LED SDK clients (LogiLedInit failed)")
        .with_reason(orlum_core::reason::APP_NOT_RUNNING)
        .with_hint(
            "Start Logitech G HUB and keep it running, and allow programs to control lighting (LIGHTSYNC SDK) in its settings; the bridge retries on its own.",
        )
}

/// The LED SDK calls the bridge makes. The Windows implementation calls the engine
/// library; tests use a recorder.
trait LedApi {
    /// `LogiLedInitWithName("Orlum")`.
    fn init(&mut self) -> bool;
    /// `LogiLedGetSdkVersion`.
    fn sdk_version(&mut self) -> Option<(i32, i32, i32)>;
    /// `LogiLedSetTargetDevice`.
    fn set_target_device(&mut self, mask: i32) -> bool;
    /// `LogiLedSetLightingFromBitmap`.
    fn set_bitmap(&mut self, bitmap: &mut [u8; BITMAP_SIZE]) -> bool;
    /// `LogiLedSetLightingForTargetZone` with percentages.
    fn set_zone(&mut self, device_type: i32, zone: i32, rgb: [i32; 3]) -> bool;
    /// `LogiLedShutdown`.
    fn shutdown(&mut self);
}

type LoadApi = fn() -> Result<Box<dyn LedApi>>;

pub(super) fn make(_opts: &BackendOptions) -> Box<dyn SdkBackend> {
    Box::new(Logitech::new(load_api, INIT_SETTLE))
}

struct Logitech {
    load: LoadApi,
    /// Loaded once and kept (see the module docs).
    api: Option<Box<dyn LedApi>>,
    settle: Duration,
    /// When the SDK was initialised, while this bridge holds it.
    init_at: Option<Instant>,
    /// Whether the target device mask was set since the last init.
    targeted: bool,
    /// Last frame of every class this bridge holds.
    held: BTreeMap<&'static str, Vec<Rgb>>,
}

impl Logitech {
    fn new(load: LoadApi, settle: Duration) -> Self {
        Self {
            load,
            api: None,
            settle,
            init_at: None,
            targeted: false,
            held: BTreeMap::new(),
        }
    }

    fn api(&mut self) -> Result<&mut Box<dyn LedApi>> {
        self.api
            .as_mut()
            .ok_or_else(|| Error::device_io("the Logitech LED SDK is not loaded"))
    }

    /// Initialise the SDK (take control) if this bridge does not hold it.
    fn ensure_init(&mut self) -> Result<()> {
        if self.init_at.is_some() {
            return Ok(());
        }
        if !self.api()?.init() {
            return Err(not_running());
        }
        self.init_at = Some(Instant::now());
        self.targeted = false;
        Ok(())
    }

    fn shutdown(&mut self) {
        if self.init_at.take().is_some()
            && let Some(api) = self.api.as_mut()
        {
            api.shutdown();
        }
        self.targeted = false;
    }

    /// Set the target mask once per init, after the documented pause.
    fn ensure_target(&mut self) -> Result<()> {
        if self.targeted {
            return Ok(());
        }
        if let Some(at) = self.init_at {
            let wait = self.settle.saturating_sub(at.elapsed());
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
        }
        if !self.api()?.set_target_device(DEVICETYPE_ALL) {
            return Err(lost("LogiLedSetTargetDevice"));
        }
        self.targeted = true;
        Ok(())
    }

    fn send(&mut self, class: &Class, colors: &[Rgb]) -> Result<()> {
        self.ensure_init()?;
        self.ensure_target()?;
        let api = self.api()?;
        match class.zones {
            None => {
                let mut bits = bitmap(colors);
                if !api.set_bitmap(&mut bits) {
                    return Err(lost("LogiLedSetLightingFromBitmap"));
                }
            }
            Some((device_type, _)) => {
                for (zone, c) in colors.iter().enumerate() {
                    let rgb = [percent(c.r), percent(c.g), percent(c.b)];
                    if !api.set_zone(device_type as i32, zone as i32, rgb) {
                        return Err(lost("LogiLedSetLightingForTargetZone"));
                    }
                }
            }
        }
        Ok(())
    }
}

fn lost(call: &str) -> Error {
    Error::device_io(format!(
        "{call} failed: the connection to Logitech G HUB was lost or another program took over the lighting"
    ))
}

impl SdkBackend for Logitech {
    fn name(&self) -> &'static str {
        "logitech"
    }

    fn connect(&mut self) -> Result<()> {
        self.shutdown();
        self.held.clear();
        if self.api.is_none() {
            self.api = Some((self.load)()?);
        }
        // Probe without keeping control: init, version, shutdown (which restores the
        // lighting saved by the init).
        let api = self.api()?;
        if !api.init() {
            return Err(not_running());
        }
        let version = api.sdk_version();
        api.shutdown();
        match version {
            Some((major, minor, build)) => {
                tracing::info!(
                    bridge = "logitech",
                    sdk_version = %format!("{major}.{minor}.{build}"),
                    "Logitech LED SDK connected"
                );
                Ok(())
            }
            None => Err(Error::device_io(
                "the Logitech LED SDK did not report its version (LogiLedGetSdkVersion failed)",
            )
            .with_hint("Update Logitech G HUB; the bridge retries on its own.")),
        }
    }

    fn devices(&mut self) -> Result<Vec<BridgeDevice>> {
        Ok(CLASSES.iter().map(device).collect())
    }

    fn write(&mut self, key: &str, colors: &[Rgb]) -> Result<()> {
        let class =
            class(key).ok_or_else(|| Error::not_found(format!("no Logitech class '{key}'")))?;
        if colors.len() != class.leds() {
            return Err(Error::invalid_params(format!(
                "the Logitech {key} device takes {} colours, got {}",
                class.leds(),
                colors.len()
            )));
        }
        self.send(class, colors)?;
        self.held.insert(class.key, colors.to_vec());
        Ok(())
    }

    fn release(&mut self, key: &str) -> Result<()> {
        if self.held.remove(key).is_none() {
            return Ok(());
        }
        // Shutdown restores every device; the classes still held are set again.
        self.shutdown();
        let held: Vec<(&'static str, Vec<Rgb>)> =
            self.held.iter().map(|(k, v)| (*k, v.clone())).collect();
        for (key, colors) in held {
            if let Some(class) = class(key) {
                self.send(class, &colors)?;
            }
        }
        Ok(())
    }

    fn disconnect(&mut self) {
        self.held.clear();
        self.shutdown();
    }
}

#[cfg(not(windows))]
fn load_api() -> Result<Box<dyn LedApi>> {
    Err(
        Error::unsupported("the Logitech LED SDK exists only on Windows")
            .with_reason(orlum_core::reason::APP_MISSING)
            .with_hint(hint(BridgeState::AppMissing)),
    )
}

#[cfg(windows)]
fn load_api() -> Result<Box<dyn LedApi>> {
    let path = ffi::engine_path().ok_or_else(|| {
        Error::not_found("the Logitech LED SDK engine is not registered")
            .with_reason(orlum_core::reason::APP_MISSING)
            .with_hint(hint(BridgeState::AppMissing))
    })?;
    let api = ffi::DllApi::load(&path).map_err(|e| {
        if e.reason() == Some(orlum_core::reason::APP_MISSING) {
            e.with_hint(hint(BridgeState::AppMissing))
        } else {
            e
        }
    })?;
    Ok(Box::new(api))
}

#[cfg(windows)]
mod ffi {
    use std::ffi::{c_char, c_int};
    use std::mem::ManuallyDrop;
    use std::path::{Path, PathBuf};

    use orlum_core::Result;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ,
        RRF_RT_REG_SZ, RegGetValueW,
    };
    use windows::core::PCWSTR;

    use super::{BITMAP_SIZE, ENGINE_CLSID, LedApi, SIGNERS, expand_registry_path};
    use crate::sdk::loader::{SignerPolicy, VendorLibrary};

    // Signatures from the LogitechLEDLib.h function list (see the module docs).
    type InitWithName = unsafe extern "C" fn(name: *const c_char) -> u8;
    type GetSdkVersion =
        unsafe extern "C" fn(major: *mut c_int, minor: *mut c_int, build: *mut c_int) -> u8;
    type SetTargetDevice = unsafe extern "C" fn(target_device: c_int) -> u8;
    type SetLightingFromBitmap = unsafe extern "C" fn(bitmap: *mut u8) -> u8;
    type SetLightingForTargetZone = unsafe extern "C" fn(
        device_type: c_int,
        zone: c_int,
        red_percentage: c_int,
        green_percentage: c_int,
        blue_percentage: c_int,
    ) -> u8;
    type Shutdown = unsafe extern "C" fn();

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// A string value, expanded; `None` when missing or not a string.
    fn reg_string(hive: HKEY, subkey: &str, value: Option<&str>) -> Option<String> {
        let key = wide(subkey);
        let name = value.map(wide);
        let name_ptr = name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
        let mut buf = vec![0u16; 1024];
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: `key` and `name` are NUL-terminated and outlive the call; `buf` is a
        // writable buffer of `size` bytes and RegGetValueW writes at most that much.
        let rc = unsafe {
            RegGetValueW(
                hive,
                PCWSTR(key.as_ptr()),
                name_ptr,
                RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&raw mut size),
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let chars = (size as usize / 2).min(buf.len());
        let s = String::from_utf16_lossy(&buf[..chars]);
        let s = expand_registry_path(s.trim_end_matches('\0'), |n| std::env::var(n).ok());
        (!s.is_empty()).then_some(s)
    }

    /// The engine DLL named by `CLSID\{A6519E67-...}\ServerBinary`.
    pub(super) fn engine_path() -> Option<PathBuf> {
        let clsid = format!(r"SOFTWARE\Classes\CLSID\{ENGINE_CLSID}");
        let server_binary = format!(r"{clsid}\ServerBinary");
        for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            if let Some(p) = reg_string(hive, &server_binary, None)
                .or_else(|| reg_string(hive, &clsid, Some("ServerBinary")))
            {
                return Some(PathBuf::from(p));
            }
        }
        None
    }

    /// The engine library and its exports. The library is never unloaded.
    pub(super) struct DllApi {
        _lib: ManuallyDrop<VendorLibrary>,
        init_with_name: InitWithName,
        get_sdk_version: GetSdkVersion,
        set_target_device: SetTargetDevice,
        set_lighting_from_bitmap: SetLightingFromBitmap,
        set_lighting_for_target_zone: SetLightingForTargetZone,
        shutdown: Shutdown,
    }

    impl DllApi {
        pub(super) fn load(path: &Path) -> Result<Self> {
            let lib = VendorLibrary::load(path, SignerPolicy::Signed(SIGNERS))?;
            // SAFETY: each type matches the export's declaration in LogitechLEDLib.h
            // (cdecl, C++ bool read as a byte); the library is never unloaded, so the
            // pointers stay valid.
            unsafe {
                Ok(Self {
                    init_with_name: lib.symbol(c"LogiLedInitWithName")?,
                    get_sdk_version: lib.symbol(c"LogiLedGetSdkVersion")?,
                    set_target_device: lib.symbol(c"LogiLedSetTargetDevice")?,
                    set_lighting_from_bitmap: lib.symbol(c"LogiLedSetLightingFromBitmap")?,
                    set_lighting_for_target_zone: lib.symbol(c"LogiLedSetLightingForTargetZone")?,
                    shutdown: lib.symbol(c"LogiLedShutdown")?,
                    _lib: ManuallyDrop::new(lib),
                })
            }
        }
    }

    impl LedApi for DllApi {
        fn init(&mut self) -> bool {
            // SAFETY: a NUL-terminated name that outlives the call.
            unsafe { (self.init_with_name)(super::CLIENT_NAME.as_ptr()) != 0 }
        }

        fn sdk_version(&mut self) -> Option<(i32, i32, i32)> {
            let (mut major, mut minor, mut build) = (0, 0, 0);
            // SAFETY: three valid, writable ints that outlive the call.
            let ok = unsafe {
                (self.get_sdk_version)(&raw mut major, &raw mut minor, &raw mut build) != 0
            };
            ok.then_some((major, minor, build))
        }

        fn set_target_device(&mut self, mask: i32) -> bool {
            // SAFETY: plain integer argument.
            unsafe { (self.set_target_device)(mask) != 0 }
        }

        fn set_bitmap(&mut self, bitmap: &mut [u8; BITMAP_SIZE]) -> bool {
            // SAFETY: `bitmap` is LOGI_LED_BITMAP_SIZE (504) writable bytes, the size the
            // function reads.
            unsafe { (self.set_lighting_from_bitmap)(bitmap.as_mut_ptr()) != 0 }
        }

        fn set_zone(&mut self, device_type: i32, zone: i32, rgb: [i32; 3]) -> bool {
            // SAFETY: plain integer arguments; `device_type` is a LogiLed::DeviceType value.
            unsafe {
                (self.set_lighting_for_target_zone)(device_type, zone, rgb[0], rgb[1], rgb[2]) != 0
            }
        }

        fn shutdown(&mut self) {
            // SAFETY: no arguments; only called after a successful init.
            unsafe { (self.shutdown)() }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::sdk::device::{MAX_LEDS_PER_DEVICE, MAX_NAME_LEN, valid_key};

    #[test]
    fn bitmap_layout_is_bgra_row_major() {
        assert_eq!(BITMAP_SIZE, 504);
        let colors: Vec<Rgb> = (0..126u8).map(|i| Rgb::new(i, 200, 100)).collect();
        let bits = bitmap(&colors);
        // Key at row r, column c starts at byte (r * 21 + c) * 4: B, G, R, A.
        assert_eq!(bits[0..4], [100, 200, 0, 255]);
        assert_eq!(bits[4..8], [100, 200, 1, 255]);
        // Documentation's US table: TILDE (row 1, column 0) at 84, ENTER at 304.
        assert_eq!(bits[84..88], [100, 200, 21, 255]);
        assert_eq!(bits[304..308], [100, 200, 76, 255]);
        assert_eq!(bits[500..504], [100, 200, 125, 255]);
        let golden: Vec<u8> = (0..126u8).flat_map(|i| [100, 200, i, 255]).collect();
        assert_eq!(bits.to_vec(), golden);
    }

    #[test]
    fn percentages() {
        assert_eq!(percent(0), 0);
        assert_eq!(percent(255), 100);
        assert_eq!(percent(128), 50);
        assert_eq!(percent(1), 0);
        assert_eq!(percent(3), 1);
    }

    #[test]
    fn devices_fit_the_attach_limits() {
        let devices: Vec<BridgeDevice> = CLASSES.iter().map(device).collect();
        let leds: Vec<u64> = devices.iter().map(BridgeDevice::led_count).collect();
        assert_eq!(leds, [126, 6, 2, 1, 2, 4]);
        for d in &devices {
            assert!(valid_key(&d.key));
            assert!(d.name.chars().count() <= MAX_NAME_LEN);
            assert!(d.led_count() <= MAX_LEDS_PER_DEVICE);
            assert!(d.kind.parse::<orlum_core::DeviceKind>().is_ok());
        }
        assert_eq!(DeviceType::Speaker as i32, 0xe);
        assert_eq!(DeviceType::Mousemat as i32, 4);
    }

    #[test]
    fn registry_paths_are_expanded() {
        let env = |n: &str| (n == "ProgramFiles").then(|| r"C:\Program Files".to_owned());
        assert_eq!(
            expand_registry_path(r#" "%ProgramFiles%\LGHUB\engine.dll" "#, env),
            r"C:\Program Files\LGHUB\engine.dll"
        );
        assert_eq!(
            expand_registry_path(r"%Unknown%\x.dll", env),
            r"%Unknown%\x.dll"
        );
        assert_eq!(expand_registry_path("50% off", env), "50% off");
    }

    thread_local! {
        static CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static FAIL_INIT: RefCell<bool> = const { RefCell::new(false) };
    }

    fn log(s: String) {
        CALLS.with(|c| c.borrow_mut().push(s));
    }

    fn calls() -> Vec<String> {
        CALLS.with(|c| std::mem::take(&mut *c.borrow_mut()))
    }

    struct Recorder;

    impl LedApi for Recorder {
        fn init(&mut self) -> bool {
            log("init".into());
            !FAIL_INIT.with(|f| *f.borrow())
        }
        fn sdk_version(&mut self) -> Option<(i32, i32, i32)> {
            log("version".into());
            Some((9, 0, 0))
        }
        fn set_target_device(&mut self, mask: i32) -> bool {
            log(format!("target {mask}"));
            true
        }
        fn set_bitmap(&mut self, bitmap: &mut [u8; BITMAP_SIZE]) -> bool {
            log(format!("bitmap {:?}", &bitmap[..4]));
            true
        }
        fn set_zone(&mut self, device_type: i32, zone: i32, rgb: [i32; 3]) -> bool {
            log(format!("zone {device_type} {zone} {rgb:?}"));
            true
        }
        fn shutdown(&mut self) {
            log("shutdown".into());
        }
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "has the signature of the library loader"
    )]
    fn recorder() -> Result<Box<dyn LedApi>> {
        log("load".into());
        Ok(Box::new(Recorder))
    }

    #[test]
    fn control_is_taken_on_the_first_frame_and_given_back() {
        calls();
        let mut b = Logitech::new(recorder, Duration::ZERO);
        b.connect().expect("connect");
        assert_eq!(calls(), ["load", "init", "version", "shutdown"]);
        assert_eq!(b.devices().expect("devices").len(), 6);

        let red = Rgb::new(255, 0, 0);
        b.write("zone-mouse", &[red, Rgb::new(0, 128, 255)])
            .expect("mouse");
        b.write("perkey-keyboard", &[Rgb::new(1, 2, 3); 126])
            .expect("kb");
        assert!(b.write("zone-mouse", &[red]).is_err());
        assert!(b.write("nope", &[red]).is_err());
        assert_eq!(
            calls(),
            [
                "init",
                "target 7",
                "zone 3 0 [100, 0, 0]",
                "zone 3 1 [0, 50, 100]",
                "bitmap [3, 2, 1, 255]",
            ]
        );
        // Releasing one class restores everything, then the other class is set again.
        b.release("zone-mouse").expect("release");
        assert_eq!(
            calls(),
            ["shutdown", "init", "target 7", "bitmap [3, 2, 1, 255]"]
        );
        b.release("zone-mouse").expect("again");
        assert!(calls().is_empty());
        b.release("perkey-keyboard").expect("last");
        assert_eq!(calls(), ["shutdown"]);
        b.disconnect();
        assert!(calls().is_empty());

        // Reconnecting reuses the loaded library.
        b.connect().expect("reconnect");
        b.write("zone-speaker", &[red; 4]).expect("speaker");
        b.disconnect();
        let c = calls();
        assert_eq!(c.first().map(String::as_str), Some("init"));
        assert_eq!(c.last().map(String::as_str), Some("shutdown"));
        assert!(!c.contains(&"load".to_owned()));
    }

    #[test]
    fn init_failure_is_app_not_running() {
        calls();
        FAIL_INIT.with(|f| *f.borrow_mut() = true);
        let mut b = Logitech::new(recorder, Duration::ZERO);
        let e = b.connect().expect_err("not running");
        assert_eq!(e.reason(), Some("app_not_running"));
        assert!(e.hint().is_some_and(|h| h.contains("G HUB")));
        b.disconnect();
        FAIL_INIT.with(|f| *f.borrow_mut() = false);
        // A failed init is never followed by a shutdown.
        assert_eq!(calls(), ["load", "init"]);
    }

    #[test]
    fn missing_library_is_app_missing() {
        fn missing() -> Result<Box<dyn LedApi>> {
            Err(Error::not_found("no engine")
                .with_reason(orlum_core::reason::APP_MISSING)
                .with_hint(hint(BridgeState::AppMissing)))
        }
        let mut b = Logitech::new(missing, Duration::ZERO);
        let e = b.connect().expect_err("missing");
        assert_eq!(
            BridgeState::from_reason(e.reason()),
            BridgeState::AppMissing
        );
        assert!(e.hint().is_some_and(|h| h.contains("Logitech G HUB")));
        b.disconnect();
    }
}
