// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Corsair iCUE SDK v4 bridge (`sdk_icue`, task 6.2).
//!
//! # Source and licence
//!
//! The declarations below were written by hand from the documented names, types and values
//! of the public iCUE SDK v4 headers (`iCUESDK.h`, `iCUESDKGlobal.h`, v4.0.84) and the
//! "iCUE SDK - Overview and Reference" (protocol 18), as recorded in
//! `docs/protocols/sdk-bridges.md` §1. No Corsair header or code is copied into this
//! repository. The SDK is covered by Corsair's online EULA, which grants use but no right to
//! redistribute the library, so Orlum ships no Corsair file: the user downloads the SDK
//! and names `iCUESDK.x64_2019.dll` in `[bridges.icue] library` (no installed copy, registry
//! key or documented install location of the DLL is known). It is loaded with
//! [`crate::sdk::loader`] after its Authenticode signer was checked ("Corsair Memory, Inc.").
//!
//! # Behaviour
//!
//! - `connect`: load the library, `CorsairConnect` and wait at most [`CONNECT_WAIT`] for the
//!   session state. `CSS_Timeout` means "iCUE not found", which covers both "not installed"
//!   and "not running", so both become `app_not_running`; `CSS_ConnectionRefused` is
//!   `sdk_disabled`. The SDK client version must be 4 and iCUE at least 4.31.
//! - `devices`: `CorsairGetDevices` (all types) and `CorsairGetLedPositions` per device. One
//!   Orlum device per SDK device, LEDs in the SDK's order. Zones are the runs of LEDs in
//!   the same DIY channel group ("Channel 1".."Channel 3"); everything else is one zone.
//! - `write`: takes exclusive lighting control of the device on its first frame
//!   (`CorsairRequestControl`, `CAL_ExclusiveLightingControl`); when iCUE does not allow
//!   exclusive control it falls back to the default shared layer. Colours go through
//!   `CorsairSetLedColorsBuffer`, and `flush` sends every buffered device with one
//!   `CorsairSetLedColorsFlushBufferAsync`.
//! - `release`: `CorsairReleaseControl` for that device (exclusive), or a fully transparent
//!   frame (alpha 0) for a shared layer, so iCUE's own lighting shows again.
//! - Session loss (Windows locked, Remote Desktop, iCUE closed, or an elevation mismatch
//!   between iCUE and the bridge) turns every call into `CE_NotConnected`; the backend then
//!   fails with reason `app_not_running` and the host reconnects with backoff.
//!
//! Device key: the SDK device id (`CorsairDeviceInfo.id`), used verbatim when it is a valid
//! key, otherwise made valid with [`super::common::key_from`].

// The SDK declarations are used by the Windows FFI only.
#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CString;
use std::path::Path;
use std::time::Duration;

use orlum_core::{Error, Result, Rgb};
use orlum_proto::bridge::{BridgeDevice, BridgeZone};

use super::common::{dedupe_keys, display_name, key_from};
use crate::sdk::backend::{BackendOptions, SdkBackend};
use crate::sdk::device::{MAX_DEVICES_PER_BRIDGE, MAX_LEDS_PER_DEVICE, MAX_ZONES};

/// How long `connect` waits for iCUE to answer. Well under the host's 10 s call watchdog.
pub(super) const CONNECT_WAIT: Duration = Duration::from_secs(5);

/// Signer of `iCUESDK.x64_2019.dll` (docs/protocols/sdk-bridges.md §1b).
pub(super) const SIGNERS: &[&str] = &["Corsair Memory, Inc."];

// ----- SDK declarations (from the documented header values) -----------------------------

pub(super) const CORSAIR_STRING_SIZE_M: usize = 128;
pub(super) const CORSAIR_DEVICE_COUNT_MAX: usize = 64;
pub(super) const CORSAIR_DEVICE_LEDCOUNT_MAX: usize = 512;

// CorsairError
pub(super) const CE_SUCCESS: i32 = 0;
pub(super) const CE_NOT_CONNECTED: i32 = 1;
pub(super) const CE_NO_CONTROL: i32 = 2;
pub(super) const CE_INCOMPATIBLE_PROTOCOL: i32 = 3;
pub(super) const CE_INVALID_ARGUMENTS: i32 = 4;
pub(super) const CE_INVALID_OPERATION: i32 = 5;
pub(super) const CE_DEVICE_NOT_FOUND: i32 = 6;
pub(super) const CE_NOT_ALLOWED: i32 = 7;

// CorsairSessionState
pub(super) const CSS_CLOSED: i32 = 1;
pub(super) const CSS_CONNECTING: i32 = 2;
pub(super) const CSS_TIMEOUT: i32 = 3;
pub(super) const CSS_CONNECTION_REFUSED: i32 = 4;
pub(super) const CSS_CONNECTION_LOST: i32 = 5;
pub(super) const CSS_CONNECTED: i32 = 6;

// CorsairDeviceType
pub(super) const CDT_KEYBOARD: i32 = 0x0001;
pub(super) const CDT_MOUSE: i32 = 0x0002;
pub(super) const CDT_MOUSEMAT: i32 = 0x0004;
pub(super) const CDT_HEADSET: i32 = 0x0008;
pub(super) const CDT_FAN_LED_CONTROLLER: i32 = 0x0020;
pub(super) const CDT_LED_CONTROLLER: i32 = 0x0040;
pub(super) const CDT_MEMORY_MODULE: i32 = 0x0080;
pub(super) const CDT_COOLER: i32 = 0x0100;
pub(super) const CDT_MOTHERBOARD: i32 = 0x0200;
pub(super) const CDT_GRAPHICS_CARD: i32 = 0x0400;
/// `CDT_All` (`0xFFFFFFFF` in an `int` enum).
pub(super) const CDT_ALL: i32 = -1;

// CorsairAccessLevel
pub(super) const CAL_EXCLUSIVE_LIGHTING_CONTROL: i32 = 1;

// CorsairLedGroup values of the three DIY channels.
const CLG_DIY_CHANNEL1: u32 = 11;
const CLG_DIY_CHANNEL3: u32 = 13;

/// `CorsairVersion`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct CorsairVersion {
    pub major: i32,
    pub minor: i32,
    pub patch: i32,
}

/// `CorsairSessionDetails`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct CorsairSessionDetails {
    pub client_version: CorsairVersion,
    pub server_version: CorsairVersion,
    pub server_host_version: CorsairVersion,
}

/// `CorsairSessionStateChanged`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct CorsairSessionStateChanged {
    pub state: i32,
    pub details: CorsairSessionDetails,
}

/// `CorsairDeviceInfo`. The strings are NUL-terminated `char` arrays.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CorsairDeviceInfo {
    pub device_type: i32,
    pub id: [u8; CORSAIR_STRING_SIZE_M],
    pub serial: [u8; CORSAIR_STRING_SIZE_M],
    pub model: [u8; CORSAIR_STRING_SIZE_M],
    pub led_count: i32,
    pub channel_count: i32,
}

impl CorsairDeviceInfo {
    pub(super) const fn zeroed() -> Self {
        Self {
            device_type: 0,
            id: [0; CORSAIR_STRING_SIZE_M],
            serial: [0; CORSAIR_STRING_SIZE_M],
            model: [0; CORSAIR_STRING_SIZE_M],
            led_count: 0,
            channel_count: 0,
        }
    }
}

/// `CorsairLedPosition` (only `id` is used).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct CorsairLedPosition {
    pub id: u32,
    pub cx: f64,
    pub cy: f64,
}

/// `CorsairDeviceFilter`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct CorsairDeviceFilter {
    pub device_type_mask: i32,
}

/// `CorsairLedColor` (alpha 255 = opaque).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct CorsairLedColor {
    pub id: u32,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// The bytes of a NUL-terminated `char` array, without the terminator.
fn c_bytes(field: &[u8]) -> &[u8] {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    &field[..end]
}

fn c_text(field: &[u8]) -> String {
    String::from_utf8_lossy(c_bytes(field)).into_owned()
}

// ----- the vendor calls, behind a trait so the mapping is tested with a fake ------------

/// The iCUE SDK calls this backend makes. The real implementation is [`ffi::Sdk`]; tests
/// use a fake. Codes are `CorsairError` values.
pub(super) trait IcueApi {
    /// `CorsairConnect`, then wait up to `wait` for a final session state
    /// (`CSS_Connected`, `CSS_Timeout` or `CSS_ConnectionRefused`); returns the state at the
    /// end of the wait.
    fn connect(&mut self, wait: Duration) -> Result<i32>;
    /// The session state last reported by the SDK.
    fn state(&self) -> i32;
    fn session_details(&mut self) -> std::result::Result<CorsairSessionDetails, i32>;
    /// `CorsairGetDevices` with every device type.
    fn devices(&mut self) -> std::result::Result<Vec<CorsairDeviceInfo>, i32>;
    /// The LED ids of `CorsairGetLedPositions`, in the SDK's order.
    fn led_ids(&mut self, device: &CString) -> std::result::Result<Vec<u32>, i32>;
    fn request_control(&mut self, device: &CString, access_level: i32) -> i32;
    fn set_colors_buffer(&mut self, device: &CString, colors: &[CorsairLedColor]) -> i32;
    fn flush(&mut self) -> i32;
    fn release_control(&mut self, device: &CString) -> i32;
    /// `CorsairDisconnect`. Never fails.
    fn disconnect(&mut self);
}

/// Opens the SDK library at a path.
pub(super) type OpenIcue = Box<dyn FnMut(&Path) -> Result<Box<dyn IcueApi>>>;

// ----- pure mapping ----------------------------------------------------------------------

/// The Orlum kind of a `CorsairDeviceType` (docs/protocols/sdk-bridges.md §1g).
pub(super) fn kind_for(device_type: i32) -> &'static str {
    match device_type {
        CDT_KEYBOARD => "keyboard",
        CDT_MOUSE => "mouse",
        CDT_MOUSEMAT => "mousepad",
        CDT_HEADSET => "headset",
        CDT_FAN_LED_CONTROLLER => "fan_hub",
        CDT_LED_CONTROLLER => "led_strip",
        CDT_MEMORY_MODULE => "dram",
        CDT_COOLER => "cooler",
        CDT_MOTHERBOARD => "motherboard",
        CDT_GRAPHICS_CARD => "gpu",
        // CDT_HeadsetStand, CDT_Touchbar, CDT_GameController, CDT_Unknown
        _ => "other",
    }
}

fn main_zone_name(kind: &str) -> &'static str {
    match kind {
        "keyboard" => "Keyboard",
        "mouse" => "Mouse",
        "mousepad" => "Mousepad",
        "headset" => "Headset",
        _ => "LEDs",
    }
}

/// DIY channel (1-3) of an LED id, from its group (bits 31..16).
fn diy_channel(led: u32) -> Option<u32> {
    let group = led >> 16;
    (CLG_DIY_CHANNEL1..=CLG_DIY_CHANNEL3)
        .contains(&group)
        .then(|| group - CLG_DIY_CHANNEL1 + 1)
}

/// Linear zones over `leds` in order: one per run of LEDs on the same DIY channel, one for
/// each run of other LEDs. More than [`MAX_ZONES`] runs collapse into one zone.
pub(super) fn zones_for(kind: &str, leds: &[u32]) -> Vec<BridgeZone> {
    let mut runs: Vec<(Option<u32>, u32)> = Vec::new();
    for &led in leds {
        let ch = diy_channel(led);
        match runs.last_mut() {
            Some((c, n)) if *c == ch => *n += 1,
            _ => runs.push((ch, 1)),
        }
    }
    let main = main_zone_name(kind);
    if runs.len() > MAX_ZONES {
        return vec![BridgeZone::Linear {
            name: main.to_owned(),
            leds: leds.len() as u32,
        }];
    }
    runs.into_iter()
        .map(|(ch, leds)| BridgeZone::Linear {
            name: ch.map_or_else(|| main.to_owned(), |c| format!("Channel {c}")),
            leds,
        })
        .collect()
}

/// One SDK device as this backend offers it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Mapped {
    pub device: BridgeDevice,
    /// The SDK device id, for the calls.
    pub id: CString,
    /// LED ids in offered order.
    pub leds: Vec<u32>,
}

/// Map SDK devices and their LED ids to offered devices. Devices without an id or LEDs are
/// left out; at most 64 devices, at most 4096 LEDs each.
pub(super) fn map_devices(list: &[(CorsairDeviceInfo, Vec<u32>)]) -> Vec<Mapped> {
    let mut out: Vec<Mapped> = list
        .iter()
        .filter_map(|(info, leds)| {
            let id = CString::new(c_bytes(&info.id)).ok()?;
            if id.as_bytes().is_empty() || leds.is_empty() {
                return None;
            }
            let leds: Vec<u32> = leds
                .iter()
                .copied()
                .take(MAX_LEDS_PER_DEVICE as usize)
                .collect();
            let kind = kind_for(info.device_type);
            let model = display_name(&c_text(&info.model), "");
            let serial = display_name(&c_text(&info.serial), "");
            let name = if model.is_empty() {
                format!("Corsair {kind}")
            } else {
                model.clone()
            };
            Some(Mapped {
                device: BridgeDevice {
                    key: key_from(&c_text(&info.id)),
                    name,
                    vendor: "Corsair".to_owned(),
                    kind: kind.to_owned(),
                    model: (!model.is_empty()).then_some(model),
                    usb: None,
                    serial: (!serial.is_empty()).then_some(serial),
                    min_frame_interval_ms: None,
                    zones: zones_for(kind, &leds),
                },
                id,
                leds,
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

/// The `CorsairLedColor` buffer of one frame.
pub(super) fn led_buffer(leds: &[u32], colors: &[Rgb], alpha: u8) -> Vec<CorsairLedColor> {
    leds.iter()
        .zip(colors)
        .map(|(&id, c)| CorsairLedColor {
            id,
            r: c.r,
            g: c.g,
            b: c.b,
            a: alpha,
        })
        .collect()
}

fn error_name(code: i32) -> String {
    match code {
        CE_SUCCESS => "CE_Success".to_owned(),
        CE_NOT_CONNECTED => "CE_NotConnected".to_owned(),
        CE_NO_CONTROL => "CE_NoControl".to_owned(),
        CE_INCOMPATIBLE_PROTOCOL => "CE_IncompatibleProtocol".to_owned(),
        CE_INVALID_ARGUMENTS => "CE_InvalidArguments".to_owned(),
        CE_INVALID_OPERATION => "CE_InvalidOperation".to_owned(),
        CE_DEVICE_NOT_FOUND => "CE_DeviceNotFound".to_owned(),
        CE_NOT_ALLOWED => "CE_NotAllowed".to_owned(),
        other => format!("error {other}"),
    }
}

const NOT_RUNNING_HINT: &str = "Start Corsair iCUE (4.31 or later) and keep it running; install it first if it is missing. The bridge retries on its own.";
const ELEVATED_HINT: &str = " This bridge host runs as administrator: iCUE must then run as administrator too, or start the host from a normal terminal.";

fn session_lost(what: &str) -> Error {
    Error::device_io(format!("{what}: the iCUE session was lost"))
        .with_reason(orlum_core::reason::APP_NOT_RUNNING)
        .with_hint("iCUE disconnects SDK programs while Windows is locked, over Remote Desktop, when iCUE closes, and when only one of iCUE and the bridge runs as administrator. The bridge reconnects on its own.")
}

/// The error of a failed call (`code` is not `CE_Success`).
fn code_error(code: i32, what: &str) -> Error {
    check(code, what)
        .err()
        .unwrap_or_else(|| Error::device_io(format!("{what} failed")))
}

/// Turn a `CorsairError` into a result.
pub(super) fn check(code: i32, what: &str) -> Result<()> {
    match code {
        CE_SUCCESS => Ok(()),
        CE_NOT_CONNECTED => Err(session_lost(what)),
        CE_NO_CONTROL => Err(Error::device_io(format!(
            "{what}: another program has exclusive lighting control in iCUE"
        ))
        .with_reason(orlum_core::reason::ICUE_NO_CONTROL)
        .with_hint("Close the other program that controls Corsair lighting; the bridge retries on its own.")),
        CE_INCOMPATIBLE_PROTOCOL => Err(Error::unsupported(format!(
            "{what}: iCUE and the iCUE SDK library speak different protocol versions"
        ))
        .with_reason(orlum_core::reason::SDK_VERSION)
        .with_hint("Update iCUE, and use iCUESDK.x64_2019.dll from the latest iCUE SDK v4 package.")),
        other => Err(Error::device_io(format!("{what} failed: {}", error_name(other)))),
    }
}

fn state_name(state: i32) -> String {
    match state {
        CSS_CLOSED => "CSS_Closed".to_owned(),
        CSS_CONNECTING => "CSS_Connecting".to_owned(),
        CSS_TIMEOUT => "CSS_Timeout".to_owned(),
        CSS_CONNECTION_REFUSED => "CSS_ConnectionRefused".to_owned(),
        CSS_CONNECTION_LOST => "CSS_ConnectionLost".to_owned(),
        CSS_CONNECTED => "CSS_Connected".to_owned(),
        other => format!("state {other}"),
    }
}

fn version_text(v: CorsairVersion) -> String {
    format!("{}.{}.{}", v.major, v.minor, v.patch)
}

/// Accept the session's versions: SDK client v4, iCUE 4.31 or later (when iCUE reports one).
pub(super) fn check_versions(d: &CorsairSessionDetails) -> Result<()> {
    if d.client_version.major != 4 {
        return Err(Error::unsupported(format!(
            "iCUE SDK library version {} is not supported; this bridge speaks iCUE SDK v4",
            version_text(d.client_version)
        ))
        .with_reason(orlum_core::reason::SDK_VERSION)
        .with_hint(
            "Set `[bridges.icue] library` to iCUESDK.x64_2019.dll from an iCUE SDK v4 package.",
        ));
    }
    let host = d.server_host_version;
    if host.major != 0 && (host.major, host.minor) < (4, 31) {
        return Err(Error::unsupported(format!(
            "iCUE {} is older than 4.31, the first version with SDK v4 support",
            version_text(host)
        ))
        .with_reason(orlum_core::reason::SDK_VERSION)
        .with_hint("Update Corsair iCUE."));
    }
    Ok(())
}

// ----- the backend -----------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Control {
    Exclusive,
    Shared,
}

pub(super) struct Icue {
    opts: BackendOptions,
    open: OpenIcue,
    api: Option<Box<dyn IcueApi>>,
    devices: BTreeMap<String, Mapped>,
    held: BTreeMap<String, Control>,
    buffered: BTreeSet<String>,
}

pub(super) fn make(opts: &BackendOptions) -> Box<dyn SdkBackend> {
    Box::new(Icue::new(opts.clone(), Box::new(open_library)))
}

#[cfg(windows)]
fn open_library(path: &Path) -> Result<Box<dyn IcueApi>> {
    Ok(Box::new(ffi::Sdk::load(path)?))
}

#[cfg(not(windows))]
fn open_library(_path: &Path) -> Result<Box<dyn IcueApi>> {
    Err(Error::unsupported("the iCUE bridge works only on Windows"))
}

impl Icue {
    pub(super) fn new(opts: BackendOptions, open: OpenIcue) -> Self {
        Self {
            opts,
            open,
            api: None,
            devices: BTreeMap::new(),
            held: BTreeMap::new(),
            buffered: BTreeSet::new(),
        }
    }

    fn api(&mut self) -> Result<&mut Box<dyn IcueApi>> {
        self.api
            .as_mut()
            .ok_or_else(|| Error::device_io("the iCUE bridge is not connected"))
    }

    fn not_running(&self, message: String) -> Error {
        let mut hint = NOT_RUNNING_HINT.to_owned();
        if self.opts.elevated {
            hint.push_str(ELEVATED_HINT);
        }
        Error::device_io(message)
            .with_reason(orlum_core::reason::APP_NOT_RUNNING)
            .with_hint(hint)
    }

    fn connect_inner(&mut self, api: &mut dyn IcueApi) -> Result<()> {
        match api.connect(CONNECT_WAIT)? {
            CSS_CONNECTED => {}
            CSS_CONNECTION_REFUSED => {
                return Err(Error::permission_denied(
                    "iCUE refused the connection: third-party control is switched off",
                )
                .with_reason(orlum_core::reason::SDK_DISABLED)
                .with_hint("Turn on \"Enable SDK\" (third-party control) in the iCUE settings."));
            }
            CSS_TIMEOUT => {
                return Err(self.not_running(
                    "iCUE did not answer: it is not running or not installed".to_owned(),
                ));
            }
            other => {
                return Err(self.not_running(format!(
                    "iCUE did not answer within {} s ({})",
                    CONNECT_WAIT.as_secs(),
                    state_name(other)
                )));
            }
        }
        let details = api
            .session_details()
            .map_err(|c| code_error(c, "reading the iCUE session"))?;
        check_versions(&details)?;
        tracing::info!(
            bridge = "icue",
            client = %version_text(details.client_version),
            server = %version_text(details.server_version),
            icue = %version_text(details.server_host_version),
            "connected to iCUE"
        );
        Ok(())
    }

    fn take_control(&mut self, key: &str) -> Result<Control> {
        if let Some(c) = self.held.get(key) {
            return Ok(*c);
        }
        let id = self.devices[key].id.clone();
        let api = self.api()?;
        let control = match api.request_control(&id, CAL_EXCLUSIVE_LIGHTING_CONTROL) {
            CE_SUCCESS => Control::Exclusive,
            // Exclusive control is switched off in iCUE: use the default shared layer.
            CE_NOT_ALLOWED => {
                tracing::info!(
                    bridge = "icue",
                    key,
                    "exclusive control not allowed by iCUE; using the shared layer"
                );
                Control::Shared
            }
            code => {
                check(code, "taking control of the device")?;
                Control::Exclusive
            }
        };
        self.held.insert(key.to_owned(), control);
        Ok(control)
    }

    /// Give one held device back; errors are returned but the device counts as released.
    fn give_back(&mut self, key: &str) -> Result<()> {
        let Some(control) = self.held.remove(key) else {
            return Ok(());
        };
        let Some(m) = self.devices.get(key).cloned() else {
            return Ok(());
        };
        let api = self.api()?;
        match control {
            Control::Exclusive => check(api.release_control(&m.id), "releasing the device"),
            Control::Shared => {
                let clear = led_buffer(&m.leds, &vec![Rgb::new(0, 0, 0); m.leds.len()], 0);
                check(
                    api.set_colors_buffer(&m.id, &clear),
                    "clearing the shared layer",
                )?;
                check(api.flush(), "clearing the shared layer")
            }
        }
    }
}

impl SdkBackend for Icue {
    fn name(&self) -> &'static str {
        "icue"
    }

    fn connect(&mut self) -> Result<()> {
        self.disconnect();
        let Some(path) = self.opts.library.clone() else {
            return Err(Error::not_found("the iCUE SDK library is not set")
                .with_reason(orlum_core::reason::APP_MISSING)
                .with_hint("Download the iCUE SDK v4 from Corsair (github.com/CorsairOfficial/cue-sdk) and set `[bridges.icue] library = 'C:\\...\\iCUESDK.x64_2019.dll'` in config.toml; Orlum does not ship Corsair's library."));
        };
        let mut api = (self.open)(&path).map_err(|e| {
            if e.reason() == Some(orlum_core::reason::APP_MISSING) && e.hint().is_none() {
                e.with_hint("Check `[bridges.icue] library` in config.toml: it must name iCUESDK.x64_2019.dll from the iCUE SDK v4 package.")
            } else {
                e
            }
        })?;
        match self.connect_inner(api.as_mut()) {
            Ok(()) => {
                self.api = Some(api);
                Ok(())
            }
            Err(e) => {
                api.disconnect();
                Err(e)
            }
        }
    }

    fn devices(&mut self) -> Result<Vec<BridgeDevice>> {
        let api = self.api()?;
        let infos = api
            .devices()
            .map_err(|c| code_error(c, "listing iCUE devices"))?;
        let mut list = Vec::with_capacity(infos.len());
        for info in infos {
            let Ok(id) = CString::new(c_bytes(&info.id)) else {
                continue;
            };
            match api.led_ids(&id) {
                Ok(leds) => list.push((info, leds)),
                Err(CE_DEVICE_NOT_FOUND) => {}
                Err(c) => check(c, "reading iCUE LED positions")?,
            }
        }
        let mapped = map_devices(&list);
        let offered = mapped.iter().map(|m| m.device.clone()).collect();
        self.devices = mapped
            .into_iter()
            .map(|m| (m.device.key.clone(), m))
            .collect();
        self.held.retain(|k, _| self.devices.contains_key(k));
        Ok(offered)
    }

    fn write(&mut self, key: &str, colors: &[Rgb]) -> Result<()> {
        let Some(m) = self.devices.get(key) else {
            return Err(Error::not_found(format!("no iCUE device '{key}'")));
        };
        if colors.len() != m.leds.len() {
            return Err(Error::invalid_params(format!(
                "iCUE device '{key}' takes {} colours, got {}",
                m.leds.len(),
                colors.len()
            )));
        }
        if self.api()?.state() != CSS_CONNECTED {
            return Err(session_lost("setting colours"));
        }
        self.take_control(key)?;
        let m = &self.devices[key];
        let buffer = led_buffer(&m.leds, colors, 255);
        let id = m.id.clone();
        check(
            self.api()?.set_colors_buffer(&id, &buffer),
            "setting colours",
        )?;
        self.buffered.insert(key.to_owned());
        Ok(())
    }

    fn flush(&mut self) -> Result<()> {
        if self.buffered.is_empty() {
            return Ok(());
        }
        self.buffered.clear();
        check(self.api()?.flush(), "sending colours")
    }

    fn release(&mut self, key: &str) -> Result<()> {
        self.buffered.remove(key);
        self.give_back(key)
    }

    fn disconnect(&mut self) {
        let keys: Vec<String> = self.held.keys().cloned().collect();
        for key in keys {
            if let Err(e) = self.give_back(&key) {
                tracing::debug!(bridge = "icue", key, error = %e, "release failed");
            }
        }
        if let Some(mut api) = self.api.take() {
            api.disconnect();
        }
        self.held.clear();
        self.buffered.clear();
        self.devices.clear();
    }
}

impl Drop for Icue {
    fn drop(&mut self) {
        self.disconnect();
    }
}

// ----- Windows: the real library ---------------------------------------------------------

#[cfg(windows)]
mod ffi {
    use std::ffi::{CString, c_char, c_void};
    use std::path::Path;
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::sync::{Condvar, Mutex};
    use std::time::{Duration, Instant};

    use orlum_core::Result;

    use super::{
        CDT_ALL, CORSAIR_DEVICE_COUNT_MAX, CORSAIR_DEVICE_LEDCOUNT_MAX, CSS_CLOSED, CSS_CONNECTED,
        CSS_CONNECTION_REFUSED, CSS_TIMEOUT, CorsairDeviceFilter, CorsairDeviceInfo,
        CorsairLedColor, CorsairLedPosition, CorsairSessionDetails, CorsairSessionStateChanged,
        IcueApi, SIGNERS,
    };
    use crate::sdk::loader::{SignerPolicy, VendorLibrary};

    type StateHandler = unsafe extern "C" fn(*mut c_void, *const CorsairSessionStateChanged);
    type AsyncCallback = unsafe extern "C" fn(*mut c_void, i32);
    type ConnectFn = unsafe extern "C" fn(Option<StateHandler>, *mut c_void) -> i32;
    type GetSessionDetailsFn = unsafe extern "C" fn(*mut CorsairSessionDetails) -> i32;
    type DisconnectFn = unsafe extern "C" fn() -> i32;
    type GetDevicesFn = unsafe extern "C" fn(
        *const CorsairDeviceFilter,
        i32,
        *mut CorsairDeviceInfo,
        *mut i32,
    ) -> i32;
    type GetLedPositionsFn =
        unsafe extern "C" fn(*const c_char, i32, *mut CorsairLedPosition, *mut i32) -> i32;
    type SetLedColorsBufferFn =
        unsafe extern "C" fn(*const c_char, i32, *const CorsairLedColor) -> i32;
    type FlushFn = unsafe extern "C" fn(Option<AsyncCallback>, *mut c_void) -> i32;
    type RequestControlFn = unsafe extern "C" fn(*const c_char, i32) -> i32;
    type ReleaseControlFn = unsafe extern "C" fn(*const c_char) -> i32;

    /// Session state written by the SDK's callback thread. One iCUE bridge per process, so
    /// one static (the callback context is a pointer to it and never dangles).
    struct Shared {
        state: AtomicI32,
        lock: Mutex<()>,
        cv: Condvar,
    }

    static SHARED: Shared = Shared {
        state: AtomicI32::new(CSS_CLOSED),
        lock: Mutex::new(()),
        cv: Condvar::new(),
    };

    unsafe extern "C" fn on_state(_ctx: *mut c_void, event: *const CorsairSessionStateChanged) {
        if event.is_null() {
            return;
        }
        // SAFETY: the SDK passes a valid event for the duration of the callback.
        let state = unsafe { (*event).state };
        SHARED.state.store(state, Ordering::SeqCst);
        let _guard = SHARED
            .lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        SHARED.cv.notify_all();
    }

    pub(super) struct Sdk {
        connect: ConnectFn,
        get_session_details: GetSessionDetailsFn,
        disconnect: DisconnectFn,
        get_devices: GetDevicesFn,
        get_led_positions: GetLedPositionsFn,
        set_led_colors_buffer: SetLedColorsBufferFn,
        flush: FlushFn,
        request_control: RequestControlFn,
        release_control: ReleaseControlFn,
        connected: bool,
    }

    impl Sdk {
        /// Load and resolve the library. It is never unloaded: the SDK keeps its own
        /// threads (reconnects, callbacks) that must not outlive its code.
        pub(super) fn load(path: &Path) -> Result<Self> {
            let lib = VendorLibrary::load(path, SignerPolicy::Signed(SIGNERS))?;
            // SAFETY: each type is the documented signature of the named export (x64 has
            // one C calling convention); the library is leaked below, so the pointers never
            // outlive it.
            let sdk = unsafe {
                Self {
                    connect: lib.symbol(c"CorsairConnect")?,
                    get_session_details: lib.symbol(c"CorsairGetSessionDetails")?,
                    disconnect: lib.symbol(c"CorsairDisconnect")?,
                    get_devices: lib.symbol(c"CorsairGetDevices")?,
                    get_led_positions: lib.symbol(c"CorsairGetLedPositions")?,
                    set_led_colors_buffer: lib.symbol(c"CorsairSetLedColorsBuffer")?,
                    flush: lib.symbol(c"CorsairSetLedColorsFlushBufferAsync")?,
                    request_control: lib.symbol(c"CorsairRequestControl")?,
                    release_control: lib.symbol(c"CorsairReleaseControl")?,
                    connected: false,
                }
            };
            std::mem::forget(lib);
            Ok(sdk)
        }
    }

    impl IcueApi for Sdk {
        fn connect(&mut self, wait: Duration) -> Result<i32> {
            SHARED.state.store(CSS_CLOSED, Ordering::SeqCst);
            // SAFETY: `on_state` matches the documented handler type and only touches the
            // static `SHARED`; the context is unused.
            let code = unsafe { (self.connect)(Some(on_state), std::ptr::null_mut()) };
            super::check(code, "connecting to iCUE")?;
            self.connected = true;
            let deadline = Instant::now() + wait;
            let mut guard = SHARED
                .lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            loop {
                let s = SHARED.state.load(Ordering::SeqCst);
                let now = Instant::now();
                if matches!(s, CSS_CONNECTED | CSS_TIMEOUT | CSS_CONNECTION_REFUSED)
                    || now >= deadline
                {
                    return Ok(s);
                }
                guard = SHARED
                    .cv
                    .wait_timeout(guard, deadline - now)
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .0;
            }
        }

        fn state(&self) -> i32 {
            SHARED.state.load(Ordering::SeqCst)
        }

        fn session_details(&mut self) -> std::result::Result<CorsairSessionDetails, i32> {
            let mut d = CorsairSessionDetails::default();
            // SAFETY: `d` is a writable, correctly laid out CorsairSessionDetails.
            match unsafe { (self.get_session_details)(&raw mut d) } {
                0 => Ok(d),
                c => Err(c),
            }
        }

        fn devices(&mut self) -> std::result::Result<Vec<CorsairDeviceInfo>, i32> {
            let filter = CorsairDeviceFilter {
                device_type_mask: CDT_ALL,
            };
            let mut list = vec![CorsairDeviceInfo::zeroed(); CORSAIR_DEVICE_COUNT_MAX];
            let mut size = 0i32;
            // SAFETY: `list` has room for `CORSAIR_DEVICE_COUNT_MAX` entries, as passed.
            let code = unsafe {
                (self.get_devices)(
                    &raw const filter,
                    CORSAIR_DEVICE_COUNT_MAX as i32,
                    list.as_mut_ptr(),
                    &raw mut size,
                )
            };
            if code != 0 {
                return Err(code);
            }
            list.truncate(size.clamp(0, CORSAIR_DEVICE_COUNT_MAX as i32) as usize);
            Ok(list)
        }

        fn led_ids(&mut self, device: &CString) -> std::result::Result<Vec<u32>, i32> {
            let mut list = vec![CorsairLedPosition::default(); CORSAIR_DEVICE_LEDCOUNT_MAX];
            let mut size = 0i32;
            // SAFETY: `device` is NUL-terminated; `list` has room for the count passed.
            let code = unsafe {
                (self.get_led_positions)(
                    device.as_ptr(),
                    CORSAIR_DEVICE_LEDCOUNT_MAX as i32,
                    list.as_mut_ptr(),
                    &raw mut size,
                )
            };
            if code != 0 {
                return Err(code);
            }
            list.truncate(size.clamp(0, CORSAIR_DEVICE_LEDCOUNT_MAX as i32) as usize);
            Ok(list.into_iter().map(|p| p.id).collect())
        }

        fn request_control(&mut self, device: &CString, access_level: i32) -> i32 {
            // SAFETY: `device` is a NUL-terminated device id.
            unsafe { (self.request_control)(device.as_ptr(), access_level) }
        }

        fn set_colors_buffer(&mut self, device: &CString, colors: &[CorsairLedColor]) -> i32 {
            // SAFETY: `device` is NUL-terminated and `colors` holds exactly the count
            // passed; the SDK copies the buffer before returning.
            unsafe {
                (self.set_led_colors_buffer)(device.as_ptr(), colors.len() as i32, colors.as_ptr())
            }
        }

        fn flush(&mut self) -> i32 {
            // SAFETY: a NULL callback is documented as allowed.
            unsafe { (self.flush)(None, std::ptr::null_mut()) }
        }

        fn release_control(&mut self, device: &CString) -> i32 {
            // SAFETY: `device` is a NUL-terminated device id.
            unsafe { (self.release_control)(device.as_ptr()) }
        }

        fn disconnect(&mut self) {
            if std::mem::take(&mut self.connected) {
                // SAFETY: no arguments; the session was opened by `connect`.
                let _ = unsafe { (self.disconnect)() };
                SHARED.state.store(CSS_CLOSED, Ordering::SeqCst);
            }
        }
    }

    impl Drop for Sdk {
        fn drop(&mut self) {
            self.disconnect();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::mem::{align_of, offset_of, size_of};
    use std::path::PathBuf;
    use std::rc::Rc;

    use orlum_proto::bridge::BridgeState;

    use super::*;

    #[test]
    fn struct_layouts_match_the_documented_sizes() {
        assert_eq!(size_of::<CorsairVersion>(), 12);
        assert_eq!(size_of::<CorsairSessionDetails>(), 36);
        assert_eq!(size_of::<CorsairSessionStateChanged>(), 40);
        assert_eq!(offset_of!(CorsairSessionStateChanged, details), 4);
        assert_eq!(size_of::<CorsairDeviceInfo>(), 396);
        assert_eq!(align_of::<CorsairDeviceInfo>(), 4);
        assert_eq!(offset_of!(CorsairDeviceInfo, id), 4);
        assert_eq!(offset_of!(CorsairDeviceInfo, serial), 132);
        assert_eq!(offset_of!(CorsairDeviceInfo, model), 260);
        assert_eq!(offset_of!(CorsairDeviceInfo, led_count), 388);
        assert_eq!(offset_of!(CorsairDeviceInfo, channel_count), 392);
        assert_eq!(size_of::<CorsairLedPosition>(), 24);
        assert_eq!(offset_of!(CorsairLedPosition, cx), 8);
        assert_eq!(size_of::<CorsairDeviceFilter>(), 4);
        assert_eq!(size_of::<CorsairLedColor>(), 8);
        assert_eq!(offset_of!(CorsairLedColor, a), 7);
    }

    fn info(device_type: i32, id: &str, model: &str, serial: &str) -> CorsairDeviceInfo {
        let mut i = CorsairDeviceInfo::zeroed();
        i.device_type = device_type;
        i.id[..id.len()].copy_from_slice(id.as_bytes());
        i.model[..model.len()].copy_from_slice(model.as_bytes());
        i.serial[..serial.len()].copy_from_slice(serial.as_bytes());
        i
    }

    fn keyboard_leds(n: u32) -> Vec<u32> {
        (1..=n).collect()
    }

    #[test]
    fn keyboard_maps_to_one_zone_in_sdk_order() {
        let mapped = map_devices(&[(
            info(CDT_KEYBOARD, "{kbd-1}", "K70 RGB PRO", ""),
            keyboard_leds(110),
        )]);
        assert_eq!(mapped.len(), 1);
        let d = &mapped[0].device;
        assert_eq!(d.kind, "keyboard");
        assert_eq!(d.name, "K70 RGB PRO");
        assert_eq!(d.vendor, "Corsair");
        assert_eq!(d.serial, None);
        assert_eq!(
            d.zones,
            [BridgeZone::Linear {
                name: "Keyboard".into(),
                leds: 110
            }]
        );
        assert_eq!(d.key, key_from("{kbd-1}"));
        assert_eq!(mapped[0].leds, keyboard_leds(110));
    }

    #[test]
    fn diy_channels_become_zones_and_types_map_to_kinds() {
        let ch = |g: u32, n: u32| (1..=n).map(move |i| (g << 16) | i);
        let leds: Vec<u32> = ch(11, 3).chain(ch(12, 2)).collect();
        let mapped = map_devices(&[
            (
                info(CDT_LED_CONTROLLER, "node", "Lighting Node CORE", "SER1"),
                leds,
            ),
            (info(CDT_MEMORY_MODULE, "dimm", "", ""), vec![(8 << 16) | 1]),
            (info(0x0010, "stand", "ST100", ""), vec![(7 << 16) | 1]),
            (info(CDT_MOUSE, "", "no id", ""), vec![1]),
            (info(CDT_MOUSE, "noleds", "M65", ""), vec![]),
        ]);
        assert_eq!(mapped.len(), 3);
        let node = &mapped[0].device;
        assert_eq!(node.key, "node");
        assert_eq!(node.kind, "led_strip");
        assert_eq!(node.serial.as_deref(), Some("SER1"));
        assert_eq!(
            node.zones,
            [
                BridgeZone::Linear {
                    name: "Channel 1".into(),
                    leds: 3
                },
                BridgeZone::Linear {
                    name: "Channel 2".into(),
                    leds: 2
                }
            ]
        );
        assert_eq!(mapped[1].device.kind, "dram");
        assert_eq!(mapped[1].device.name, "Corsair dram");
        assert_eq!(mapped[2].device.kind, "other");
        assert_eq!(kind_for(CDT_GRAPHICS_CARD), "gpu");
        assert_eq!(kind_for(CDT_FAN_LED_CONTROLLER), "fan_hub");
        assert_eq!(kind_for(0x0800), "other");
    }

    #[test]
    fn duplicate_ids_get_unique_keys() {
        let mapped = map_devices(&[
            (info(CDT_MOUSE, "same", "A", ""), vec![1]),
            (info(CDT_MOUSE, "same", "B", ""), vec![1]),
        ]);
        assert_eq!(mapped[0].device.key, "same");
        assert_eq!(mapped[1].device.key, "same-2");
    }

    #[test]
    fn golden_led_buffer() {
        let buf = led_buffer(
            &[5, 0x0001_0001],
            &[Rgb::new(0x12, 0x34, 0x56), Rgb::new(0xff, 0, 0x80)],
            255,
        );
        assert_eq!(
            buf,
            [
                CorsairLedColor {
                    id: 5,
                    r: 0x12,
                    g: 0x34,
                    b: 0x56,
                    a: 255
                },
                CorsairLedColor {
                    id: 0x0001_0001,
                    r: 0xff,
                    g: 0,
                    b: 0x80,
                    a: 255
                }
            ]
        );
    }

    // ----- fake SDK ----------------------------------------------------------------------

    #[derive(Default)]
    struct Log {
        state_after_connect: i32,
        exclusive: i32,
        calls: Vec<String>,
        buffers: Vec<(String, Vec<CorsairLedColor>)>,
        state: i32,
    }

    struct Fake(Rc<RefCell<Log>>);

    impl IcueApi for Fake {
        fn connect(&mut self, _wait: Duration) -> Result<i32> {
            let mut l = self.0.borrow_mut();
            l.calls.push("connect".into());
            l.state = l.state_after_connect;
            Ok(l.state)
        }
        fn state(&self) -> i32 {
            self.0.borrow().state
        }
        fn session_details(&mut self) -> std::result::Result<CorsairSessionDetails, i32> {
            let v = |major, minor| CorsairVersion {
                major,
                minor,
                patch: 0,
            };
            Ok(CorsairSessionDetails {
                client_version: v(4, 0),
                server_version: v(4, 0),
                server_host_version: v(5, 10),
            })
        }
        fn devices(&mut self) -> std::result::Result<Vec<CorsairDeviceInfo>, i32> {
            Ok(vec![info(CDT_KEYBOARD, "kbd", "K70", "")])
        }
        fn led_ids(&mut self, _device: &CString) -> std::result::Result<Vec<u32>, i32> {
            Ok(vec![1, 2, 3])
        }
        fn request_control(&mut self, device: &CString, level: i32) -> i32 {
            let mut l = self.0.borrow_mut();
            l.calls
                .push(format!("request {} {level}", device.to_string_lossy()));
            l.exclusive
        }
        fn set_colors_buffer(&mut self, device: &CString, colors: &[CorsairLedColor]) -> i32 {
            let mut l = self.0.borrow_mut();
            if l.state != CSS_CONNECTED {
                return CE_NOT_CONNECTED;
            }
            l.buffers
                .push((device.to_string_lossy().into_owned(), colors.to_vec()));
            CE_SUCCESS
        }
        fn flush(&mut self) -> i32 {
            self.0.borrow_mut().calls.push("flush".into());
            CE_SUCCESS
        }
        fn release_control(&mut self, device: &CString) -> i32 {
            self.0
                .borrow_mut()
                .calls
                .push(format!("release {}", device.to_string_lossy()));
            CE_SUCCESS
        }
        fn disconnect(&mut self) {
            self.0.borrow_mut().calls.push("disconnect".into());
        }
    }

    fn backend(log: &Rc<RefCell<Log>>, library: Option<&str>) -> Icue {
        let log = Rc::clone(log);
        Icue::new(
            BackendOptions {
                library: library.map(PathBuf::from),
                ..BackendOptions::default()
            },
            Box::new(move |_| Ok(Box::new(Fake(Rc::clone(&log))) as Box<dyn IcueApi>)),
        )
    }

    const LIB: &str = r"C:\SDK\iCUESDK.x64_2019.dll";

    #[test]
    fn missing_library_says_what_to_set() {
        let log = Rc::new(RefCell::new(Log::default()));
        let e = backend(&log, None).connect().expect_err("no library");
        assert_eq!(
            BridgeState::from_reason(e.reason()),
            BridgeState::AppMissing
        );
        assert!(
            e.hint()
                .is_some_and(|h| h.contains("[bridges.icue] library"))
        );
        assert!(log.borrow().calls.is_empty());
    }

    #[test]
    fn session_states_become_bridge_states() {
        for (state, want) in [
            (CSS_TIMEOUT, BridgeState::AppNotRunning),
            (CSS_CONNECTING, BridgeState::AppNotRunning),
            (CSS_CONNECTION_REFUSED, BridgeState::SdkDisabled),
        ] {
            let log = Rc::new(RefCell::new(Log {
                state_after_connect: state,
                ..Log::default()
            }));
            let e = backend(&log, Some(LIB)).connect().expect_err("fails");
            assert_eq!(BridgeState::from_reason(e.reason()), want, "{state}");
            assert!(e.hint().is_some());
            assert_eq!(log.borrow().calls, ["connect", "disconnect"]);
        }
    }

    #[test]
    fn versions() {
        let v = |major, minor| CorsairVersion {
            major,
            minor,
            patch: 0,
        };
        let d = |c, h| CorsairSessionDetails {
            client_version: c,
            server_version: c,
            server_host_version: h,
        };
        assert!(check_versions(&d(v(4, 0), v(4, 31))).is_ok());
        assert!(check_versions(&d(v(4, 0), v(0, 0))).is_ok());
        assert!(check_versions(&d(v(3, 0), v(4, 31))).is_err());
        assert!(check_versions(&d(v(4, 0), v(4, 30))).is_err());
    }

    #[test]
    fn frames_take_control_buffer_flush_and_release() {
        let log = Rc::new(RefCell::new(Log {
            state_after_connect: CSS_CONNECTED,
            ..Log::default()
        }));
        let mut b = backend(&log, Some(LIB));
        b.connect().expect("connect");
        let devices = b.devices().expect("devices");
        assert_eq!(devices.len(), 1);
        let frame = [Rgb::new(1, 2, 3), Rgb::new(4, 5, 6), Rgb::new(7, 8, 9)];
        assert!(b.write("kbd", &frame[..2]).is_err());
        b.write("kbd", &frame).expect("write");
        b.write("kbd", &frame).expect("write again");
        b.flush().expect("flush");
        b.flush().expect("nothing to flush");
        b.release("kbd").expect("release");
        {
            let l = log.borrow();
            assert_eq!(
                l.calls,
                [
                    "connect",
                    &format!("request kbd {CAL_EXCLUSIVE_LIGHTING_CONTROL}"),
                    "flush",
                    "release kbd"
                ]
            );
            assert_eq!(l.buffers.len(), 2);
            assert_eq!(l.buffers[0].1, led_buffer(&[1, 2, 3], &frame, 255));
        }
        // Session lost (Windows locked): the write fails with a reconnect state.
        log.borrow_mut().state = CSS_CONNECTION_LOST;
        let e = b.write("kbd", &frame).expect_err("lost");
        assert_eq!(
            BridgeState::from_reason(e.reason()),
            BridgeState::AppNotRunning
        );
        b.disconnect();
        assert_eq!(
            log.borrow().calls.last().map(String::as_str),
            Some("disconnect")
        );
    }

    #[test]
    fn shared_layer_fallback_is_cleared_on_release() {
        let log = Rc::new(RefCell::new(Log {
            state_after_connect: CSS_CONNECTED,
            exclusive: CE_NOT_ALLOWED,
            ..Log::default()
        }));
        let mut b = backend(&log, Some(LIB));
        b.connect().expect("connect");
        b.devices().expect("devices");
        b.write("kbd", &[Rgb::new(9, 9, 9); 3]).expect("write");
        b.flush().expect("flush");
        b.disconnect();
        let l = log.borrow();
        assert!(!l.calls.iter().any(|c| c.starts_with("release")));
        let (_, clear) = l.buffers.last().expect("clear frame");
        assert!(clear.iter().all(|c| c.a == 0));
        assert_eq!(l.calls.last().map(String::as_str), Some("disconnect"));
    }

    #[test]
    fn no_control_is_a_write_error() {
        let log = Rc::new(RefCell::new(Log {
            state_after_connect: CSS_CONNECTED,
            exclusive: CE_NO_CONTROL,
            ..Log::default()
        }));
        let mut b = backend(&log, Some(LIB));
        b.connect().expect("connect");
        b.devices().expect("devices");
        let e = b.write("kbd", &[Rgb::new(0, 0, 0); 3]).expect_err("held");
        assert_eq!(e.reason(), Some("icue_no_control"));
        assert!(log.borrow().buffers.is_empty());
    }
}
