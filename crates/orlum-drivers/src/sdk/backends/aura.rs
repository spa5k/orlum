// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! ASUS Aura SDK bridge (`sdk_aura`, task 6.6).
//!
//! # Source and licence
//!
//! Everything here comes from the public "ASUS Aura SDK v3.1 Developer's Guide" (member
//! names, GUIDs, device type ids and the call order), as recorded in
//! `docs/protocols/sdk-bridges.md` §5. The guide publishes no IDL, so vtable order and
//! DISPIDs are unknown: this backend binds late, through `IDispatch` (`GetIDsOfNames` with
//! the documented member names, then `Invoke`), exactly as the guide's Python tutorial does.
//! No ASUS header, type library or code is copied into this repository. No licence text
//! accompanies the guide; Orlum ships no ASUS file and only activates the COM class
//! that ASUS software registered on the machine.
//!
//! # Behaviour
//!
//! - All COM work happens on the bridge's own thread (the host gives each bridge one):
//!   `connect` calls `CoInitializeEx(COINIT_MULTITHREADED)` as the guide requires, and
//!   `disconnect` releases every interface and calls `CoUninitialize`.
//! - `connect`: the class `AuraSdk` (CLSID `{05921124-5057-483E-A037-E9497B523590}`) is an
//!   in-process server. Its DLL (from `HKCR\CLSID\{...}\InprocServer32`) is first loaded with
//!   [`crate::sdk::loader`], so the path rules and the Authenticode signer check
//!   ("ASUSTeK Computer Inc.") apply before COM runs any ASUS code. An unregistered class
//!   is `app_missing`. Then `SwitchMode`, `Enumerate(0)` and, when the SDK has
//!   `IAuraSdk2::ReleaseControl`, control is given straight back until the first frame.
//! - `SwitchMode`, `Enumerate` and `Apply` are documented to always return `S_OK`, so a
//!   service that is installed but not running cannot be told apart from "no device": the
//!   guide's only symptom is an empty collection, which this backend reports as
//!   `app_not_running`.
//! - One Orlum device per Aura device. Zones: a `Height` x `Width` matrix when the lights
//!   form one (row-major, as the guide states), otherwise one linear zone.
//! - Colours are written with the `Red`, `Green` and `Blue` properties of each light (the
//!   guide contradicts itself on the byte order of `Color`), only for lights whose colour
//!   changed, and `flush` calls `Apply` on every device written since the last flush.
//! - The SDK has no per-device release: `release` forgets the device, and when no device is
//!   held any more `ReleaseControl(0)` gives every Aura device back to Armoury Crate.
//!
//! Device key: `<type id, 8 hex digits>-<name>-<ordinal among devices with the same type and
//! name>`; the SDK exposes no serial.

// The SDK declarations are used by the Windows FFI only.
#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::{BTreeMap, BTreeSet};

use orlum_core::{Error, Result, Rgb};
use orlum_proto::bridge::{BridgeDevice, BridgeZone};

use super::common::{ColorCache, dedupe_keys, display_name};
use crate::sdk::backend::{BackendOptions, SdkBackend};
use crate::sdk::device::{MAX_DEVICES_PER_BRIDGE, MAX_LEDS_PER_DEVICE, MAX_MATRIX_SIDE};

/// CLSID of the `AuraSdk` class (ProgID `aura.sdk.1`).
pub(super) const CLSID_AURA_SDK: &str = "{05921124-5057-483E-A037-E9497B523590}";

/// Signer expected on the in-process server DLL (the vendor's company name; the DLL's
/// actual signer is not documented).
pub(super) const SIGNERS: &[&str] = &["ASUSTeK Computer Inc."];

/// One Aura device as the SDK describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawAura {
    pub type_id: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub lights: u32,
}

/// The Aura SDK calls this backend makes. The real implementation is `ffi::Com`; tests use
/// a fake. Device and light indices refer to the last [`AuraApi::enumerate`].
pub(super) trait AuraApi {
    /// `IAuraSdk::SwitchMode`: take control of every Aura device.
    fn switch_mode(&mut self) -> Result<()>;
    /// `IAuraSdk::Enumerate(0)`: every device, with its light count.
    fn enumerate(&mut self) -> Result<Vec<RawAura>>;
    /// `IAuraSdk2::ReleaseControl(0)`; `Ok(false)` when the SDK has no such method.
    fn release_control(&mut self) -> Result<bool>;
    /// Set one light's `Red`, `Green` and `Blue`.
    fn set_light(&mut self, device: usize, light: usize, color: Rgb) -> Result<()>;
    /// `IAuraSyncDevice::Apply`.
    fn apply(&mut self, device: usize) -> Result<()>;
    /// Release every interface and uninitialise COM. Never fails.
    fn close(&mut self);
}

/// Creates the SDK object (on the calling thread).
pub(super) type OpenAura = Box<dyn FnMut() -> Result<Box<dyn AuraApi>>>;

// ----- pure mapping ----------------------------------------------------------------------

/// The Orlum kind of an Aura device type id (docs/protocols/sdk-bridges.md §5g).
pub(super) fn kind_for(type_id: u32) -> &'static str {
    match type_id {
        0x0001_0000 => "motherboard",
        0x0001_1000 => "led_strip",
        0x0002_0000 => "gpu",
        0x0004_0000 => "headset",
        0x0005_0000 => "microphone",
        0x0007_0000 => "dram",
        0x0008_0000 | 0x0008_0001 | 0x0008_1000 | 0x0008_1001 => "keyboard",
        0x0009_0000 => "mouse",
        0x0009_1000 => "mousepad",
        0x000D_1000 => "cooler",
        // All-in-one PCs, displays, drives, chassis, projectors, unknown ids.
        _ => "other",
    }
}

/// Up to 40 key characters of a device name (others become `_`); `device` when empty.
fn name_part(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    if s.trim_matches('_').is_empty() {
        "device".to_owned()
    } else {
        s
    }
}

/// The key of an Aura device.
pub(super) fn aura_key(type_id: u32, name: &str, ordinal: usize) -> String {
    format!("{type_id:08x}-{}-{ordinal}", name_part(name))
}

/// Zones of an Aura device: a matrix when `width * height` equals the light count (both
/// sides 2..=64), otherwise one linear zone.
pub(super) fn zones_for(raw: &RawAura, kind: &str) -> Vec<BridgeZone> {
    let name = if kind == "keyboard" {
        "Keyboard"
    } else {
        "LEDs"
    };
    let side = 2..=MAX_MATRIX_SIDE;
    if side.contains(&raw.width)
        && side.contains(&raw.height)
        && u64::from(raw.width) * u64::from(raw.height) == u64::from(raw.lights)
    {
        vec![BridgeZone::Matrix {
            name: name.to_owned(),
            rows: raw.height,
            cols: raw.width,
        }]
    } else {
        vec![BridgeZone::Linear {
            name: name.to_owned(),
            leds: raw.lights,
        }]
    }
}

/// One Aura device as this backend offers it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Mapped {
    pub device: BridgeDevice,
    /// Index in the SDK's enumeration.
    pub index: usize,
    pub leds: usize,
}

/// Map an enumeration to offered devices. Devices without lights or with more than 4096
/// are left out; at most 64 devices.
pub(super) fn map_devices(raw: &[RawAura]) -> Vec<Mapped> {
    let mut seen: BTreeMap<(u32, &str), usize> = BTreeMap::new();
    let mut out: Vec<Mapped> = Vec::new();
    for (index, r) in raw.iter().enumerate() {
        let ordinal = seen.entry((r.type_id, r.name.as_str())).or_insert(0);
        let key = aura_key(r.type_id, &r.name, *ordinal);
        *ordinal += 1;
        if r.lights == 0 || u64::from(r.lights) > MAX_LEDS_PER_DEVICE {
            continue;
        }
        if out.len() == MAX_DEVICES_PER_BRIDGE {
            break;
        }
        let kind = kind_for(r.type_id);
        out.push(Mapped {
            device: BridgeDevice {
                key,
                name: display_name(&r.name, &format!("ASUS Aura {kind}")),
                vendor: "ASUS".to_owned(),
                kind: kind.to_owned(),
                model: None,
                usb: None,
                serial: None,
                min_frame_interval_ms: Some(AURA_FRAME_INTERVAL_MS),
                zones: zones_for(r, kind),
            },
            index,
            leds: r.lights as usize,
        });
    }
    let mut keys: Vec<String> = out.iter().map(|m| m.device.key.clone()).collect();
    dedupe_keys(&mut keys);
    for (m, k) in out.iter_mut().zip(keys) {
        m.device.key = k;
    }
    out
}

/// "It is suggested to do Aura related controls around every 60ms."
pub(super) const AURA_FRAME_INTERVAL_MS: u64 = 60;

// ----- the backend -----------------------------------------------------------------------

pub(super) struct Aura {
    open: OpenAura,
    api: Option<Box<dyn AuraApi>>,
    devices: BTreeMap<String, Mapped>,
    caches: BTreeMap<String, ColorCache>,
    held: BTreeSet<String>,
    dirty: BTreeSet<usize>,
    /// Whether this process holds Aura control (after `SwitchMode`).
    controlled: bool,
}

pub(super) fn make(_opts: &BackendOptions) -> Box<dyn SdkBackend> {
    Box::new(Aura::new(Box::new(open_sdk)))
}

#[cfg(windows)]
fn open_sdk() -> Result<Box<dyn AuraApi>> {
    Ok(Box::new(ffi::Com::open()?))
}

#[cfg(not(windows))]
fn open_sdk() -> Result<Box<dyn AuraApi>> {
    Err(Error::unsupported("the Aura bridge works only on Windows"))
}

impl Aura {
    pub(super) fn new(open: OpenAura) -> Self {
        Self {
            open,
            api: None,
            devices: BTreeMap::new(),
            caches: BTreeMap::new(),
            held: BTreeSet::new(),
            dirty: BTreeSet::new(),
            controlled: false,
        }
    }

    fn api(&mut self) -> Result<&mut Box<dyn AuraApi>> {
        self.api
            .as_mut()
            .ok_or_else(|| Error::device_io("the Aura bridge is not connected"))
    }

    fn list(&mut self) -> Result<Vec<BridgeDevice>> {
        let raw = self.api()?.enumerate()?;
        let mapped = map_devices(&raw);
        let offered = mapped.iter().map(|m| m.device.clone()).collect();
        self.devices = mapped
            .into_iter()
            .map(|m| (m.device.key.clone(), m))
            .collect();
        self.held.retain(|k| self.devices.contains_key(k));
        self.caches.retain(|k, _| self.devices.contains_key(k));
        self.dirty.clear();
        Ok(offered)
    }

    fn take_control(&mut self) -> Result<()> {
        if !self.controlled {
            self.api()?.switch_mode()?;
            self.controlled = true;
            self.caches.values_mut().for_each(ColorCache::forget);
        }
        Ok(())
    }

    fn give_back(&mut self) -> Result<()> {
        if self.controlled && self.api()?.release_control()? {
            self.controlled = false;
            self.caches.values_mut().for_each(ColorCache::forget);
        }
        Ok(())
    }

    fn connect_inner(&mut self) -> Result<Vec<BridgeDevice>> {
        // The guide: SwitchMode "should be called once before all further AURA SDK
        // operations".
        self.api()?.switch_mode()?;
        self.controlled = true;
        let offered = self.list()?;
        if offered.is_empty() {
            return Err(Error::not_found("the Aura SDK reports no device")
                .with_reason(orlum_core::reason::APP_NOT_RUNNING)
                .with_hint("Start ASUS Armoury Crate (its Aura lighting service, LightingService) and check that an Aura Sync device is connected; the bridge retries on its own."));
        }
        // Give control back to Armoury Crate until the first frame.
        self.give_back()?;
        Ok(offered)
    }
}

impl SdkBackend for Aura {
    fn name(&self) -> &'static str {
        "aura"
    }

    fn connect(&mut self) -> Result<()> {
        self.disconnect();
        self.api = Some((self.open)()?);
        match self.connect_inner() {
            Ok(_) => Ok(()),
            Err(e) => {
                self.disconnect();
                Err(e)
            }
        }
    }

    fn devices(&mut self) -> Result<Vec<BridgeDevice>> {
        // Enumerating needs control (SwitchMode first); while Armoury Crate has it, the list
        // from `connect` stands.
        if self.controlled {
            return self.list();
        }
        Ok(self.devices.values().map(|m| m.device.clone()).collect())
    }

    fn write(&mut self, key: &str, colors: &[Rgb]) -> Result<()> {
        let Some(m) = self.devices.get(key) else {
            return Err(Error::not_found(format!("no Aura device '{key}'")));
        };
        if colors.len() != m.leds {
            return Err(Error::invalid_params(format!(
                "Aura device '{key}' takes {} colours, got {}",
                m.leds,
                colors.len()
            )));
        }
        let index = m.index;
        self.take_control()?;
        let changed = self
            .caches
            .entry(key.to_owned())
            .or_default()
            .changed(colors);
        self.held.insert(key.to_owned());
        for i in changed {
            if let Err(e) = self.api()?.set_light(index, i, colors[i]) {
                if let Some(c) = self.caches.get_mut(key) {
                    c.forget();
                }
                return Err(e);
            }
        }
        self.dirty.insert(index);
        Ok(())
    }

    fn flush(&mut self) -> Result<()> {
        for index in std::mem::take(&mut self.dirty) {
            self.api()?.apply(index)?;
        }
        Ok(())
    }

    fn release(&mut self, key: &str) -> Result<()> {
        self.held.remove(key);
        if let Some(c) = self.caches.get_mut(key) {
            c.forget();
        }
        if self.held.is_empty() {
            self.dirty.clear();
            self.give_back()?;
        }
        Ok(())
    }

    fn disconnect(&mut self) {
        if self.api.is_some()
            && let Err(e) = self.give_back()
        {
            tracing::debug!(bridge = "aura", error = %e, "ReleaseControl failed");
        }
        if let Some(mut api) = self.api.take() {
            api.close();
        }
        self.controlled = false;
        self.devices.clear();
        self.caches.clear();
        self.held.clear();
        self.dirty.clear();
    }
}

impl Drop for Aura {
    fn drop(&mut self) {
        self.disconnect();
    }
}

// ----- Windows: COM through IDispatch ----------------------------------------------------

#[cfg(windows)]
mod ffi {
    use std::path::PathBuf;

    use orlum_core::{Error, Result, Rgb};
    use windows::Win32::Foundation::{ERROR_SUCCESS, REGDB_E_CLASSNOTREG, RPC_E_CHANGED_MODE};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET,
        DISPATCH_PROPERTYPUT, DISPPARAMS, IDispatch,
    };
    use windows::Win32::System::Ole::DISPID_PROPERTYPUT;
    use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_SZ, RegGetValueW};
    use windows::Win32::System::Variant::{
        VARENUM, VARIANT, VT_BSTR, VT_DISPATCH, VT_I4, VT_UI1, VT_UI4, VT_UNKNOWN, VariantClear,
        VariantToInt32, VariantToUInt32,
    };
    use windows::core::{GUID, IUnknown, Interface, PCWSTR};

    use super::{AuraApi, CLSID_AURA_SDK, RawAura, SIGNERS};
    use crate::sdk::device::{MAX_DEVICES_PER_BRIDGE, MAX_LEDS_PER_DEVICE};
    use crate::sdk::loader::{SignerPolicy, VendorLibrary};

    const CLSID: GUID = GUID::from_u128(0x05921124_5057_483e_a037_e9497b523590);
    const LOCALE_USER_DEFAULT: u32 = 0x0400;

    fn com_error(what: &str, e: &windows::core::Error) -> Error {
        Error::device_io(format!("Aura SDK: {what} failed: {e}"))
    }

    /// An owned VARIANT, cleared on drop.
    #[repr(transparent)]
    struct Var(VARIANT);

    impl Var {
        fn empty() -> Self {
            Self(VARIANT::default())
        }

        fn ui1(v: u8) -> Self {
            let mut x = VARIANT::default();
            // SAFETY: writes the type tag and the matching member of a zeroed VARIANT.
            unsafe {
                let inner = &mut *x.Anonymous.Anonymous;
                inner.vt = VT_UI1;
                inner.Anonymous.bVal = v;
            }
            Self(x)
        }

        fn ui4(v: u32) -> Self {
            let mut x = VARIANT::default();
            // SAFETY: writes the type tag and the matching member of a zeroed VARIANT.
            unsafe {
                let inner = &mut *x.Anonymous.Anonymous;
                inner.vt = VT_UI4;
                inner.Anonymous.ulVal = v;
            }
            Self(x)
        }

        fn i4(v: i32) -> Self {
            let mut x = VARIANT::default();
            // SAFETY: writes the type tag and the matching member of a zeroed VARIANT.
            unsafe {
                let inner = &mut *x.Anonymous.Anonymous;
                inner.vt = VT_I4;
                inner.Anonymous.lVal = v;
            }
            Self(x)
        }

        fn vt(&self) -> VARENUM {
            // SAFETY: every VARIANT starts with its type tag.
            unsafe { self.0.Anonymous.Anonymous.vt }
        }

        fn u32(&self, what: &str) -> Result<u32> {
            // SAFETY: `self.0` is a valid, initialised VARIANT.
            unsafe { VariantToUInt32(&raw const self.0) }.map_err(|e| com_error(what, &e))
        }

        fn i32(&self, what: &str) -> Result<i32> {
            // SAFETY: `self.0` is a valid, initialised VARIANT.
            unsafe { VariantToInt32(&raw const self.0) }.map_err(|e| com_error(what, &e))
        }

        fn text(&self) -> String {
            if self.vt() != VT_BSTR {
                return String::new();
            }
            // SAFETY: the tag says the member is a BSTR, owned by this VARIANT.
            let wide: &[u16] = unsafe { &self.0.Anonymous.Anonymous.Anonymous.bstrVal };
            String::from_utf16_lossy(wide)
        }

        fn dispatch(&self, what: &str) -> Result<Disp> {
            let vt = self.vt();
            // SAFETY: the member read matches the type tag checked first; the interface is
            // cloned (AddRef) before this VARIANT releases its own reference.
            let obj = unsafe {
                if vt == VT_DISPATCH {
                    (*self.0.Anonymous.Anonymous.Anonymous.pdispVal).clone()
                } else if vt == VT_UNKNOWN {
                    (*self.0.Anonymous.Anonymous.Anonymous.punkVal)
                        .as_ref()
                        .and_then(|u| u.cast::<IDispatch>().ok())
                } else {
                    None
                }
            };
            obj.map(Disp)
                .ok_or_else(|| Error::device_io(format!("Aura SDK: {what} returned no object")))
        }
    }

    impl Drop for Var {
        fn drop(&mut self) {
            // SAFETY: releases what this VARIANT owns, exactly once.
            let _ = unsafe { VariantClear(&raw mut self.0) };
        }
    }

    /// Late-bound calls on one Aura object.
    struct Disp(IDispatch);

    impl Disp {
        fn id(&self, name: &str) -> Result<i32> {
            let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            let names = [PCWSTR(wide.as_ptr())];
            let mut id = 0i32;
            // SAFETY: one NUL-terminated name and one output slot, as passed.
            unsafe {
                self.0.GetIDsOfNames(
                    &GUID::zeroed(),
                    names.as_ptr(),
                    1,
                    LOCALE_USER_DEFAULT,
                    &raw mut id,
                )
            }
            .map_err(|e| com_error(&format!("looking up {name}"), &e))?;
            Ok(id)
        }

        fn invoke(
            &self,
            what: &str,
            id: i32,
            flags: DISPATCH_FLAGS,
            args: &mut [Var],
        ) -> Result<Var> {
            let put = flags == DISPATCH_PROPERTYPUT;
            let mut named = DISPID_PROPERTYPUT;
            let params = DISPPARAMS {
                rgvarg: args.as_mut_ptr().cast::<VARIANT>(),
                rgdispidNamedArgs: if put {
                    &raw mut named
                } else {
                    std::ptr::null_mut()
                },
                cArgs: args.len() as u32,
                cNamedArgs: u32::from(put),
            };
            let mut result = Var::empty();
            // SAFETY: `params` points at `args` (`Var` is a transparent VARIANT) and at
            // `named`, both alive for the call; `result` receives an owned VARIANT.
            unsafe {
                self.0.Invoke(
                    id,
                    &GUID::zeroed(),
                    LOCALE_USER_DEFAULT,
                    flags,
                    &raw const params,
                    (!put).then_some(&raw mut result.0),
                    None,
                    None,
                )
            }
            .map_err(|e| com_error(what, &e))?;
            Ok(result)
        }

        fn call(&self, name: &str, args: &mut [Var]) -> Result<Var> {
            self.invoke(name, self.id(name)?, DISPATCH_METHOD, args)
        }

        fn get(&self, name: &str) -> Result<Var> {
            self.invoke(name, self.id(name)?, DISPATCH_PROPERTYGET, &mut [])
        }

        fn item(&self, index: i32) -> Result<Self> {
            let mut arg = [Var::i4(index)];
            self.invoke(
                "Item",
                self.id("Item")?,
                DISPATCH_METHOD | DISPATCH_PROPERTYGET,
                &mut arg,
            )?
            .dispatch("Item")
        }

        fn count(&self) -> Result<i32> {
            self.get("Count")?.i32("Count")
        }
    }

    struct Device {
        obj: Disp,
        lights: Vec<Disp>,
        /// DISPIDs of `Red`, `Green`, `Blue` (the same for every light of the device).
        rgb: Option<[i32; 3]>,
    }

    pub(super) struct Com {
        com: bool,
        sdk: Option<Disp>,
        devices: Vec<Device>,
    }

    /// The registered in-process server of `AuraSdk`, or `None` when the class is not
    /// registered.
    fn inproc_server() -> Option<PathBuf> {
        let key: Vec<u16> = format!(r"CLSID\{CLSID_AURA_SDK}\InprocServer32")
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let mut buf = vec![0u16; 1024];
        let mut bytes = (buf.len() * 2) as u32;
        // SAFETY: `key` is NUL-terminated; `buf` has room for `bytes` bytes. REG_EXPAND_SZ
        // values are expanded (no RRF_NOEXPAND).
        let rc = unsafe {
            RegGetValueW(
                HKEY_CLASSES_ROOT,
                PCWSTR(key.as_ptr()),
                PCWSTR::null(),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&raw mut bytes),
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let text = String::from_utf16_lossy(&buf[..len]);
        let text = text.trim().trim_matches('"').trim();
        (!text.is_empty()).then(|| PathBuf::from(text))
    }

    fn not_installed(detail: &str) -> Error {
        Error::not_found(format!("the ASUS Aura SDK is not installed ({detail})"))
            .with_reason(orlum_core::reason::APP_MISSING)
            .with_hint("Install ASUS Armoury Crate, or the Aura SDK \"Lighting Service\" with the HAL packages of your devices.")
    }

    impl Com {
        pub(super) fn open() -> Result<Self> {
            // SAFETY: plain COM initialisation of the bridge's own thread.
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if hr == RPC_E_CHANGED_MODE || hr.is_err() {
                return Err(Error::internal(format!(
                    "cannot initialise COM for the Aura SDK: {}",
                    windows::core::Error::from_hresult(hr)
                )));
            }
            let mut com = Self {
                com: true,
                sdk: None,
                devices: Vec::new(),
            };
            let Some(path) = inproc_server() else {
                return Err(not_installed("its COM class is not registered"));
            };
            // Check path and signer before COM loads the server; the library stays loaded
            // for the life of the process (COM uses the same module).
            let lib = VendorLibrary::load(&path, SignerPolicy::Signed(SIGNERS)).map_err(|e| {
                if e.reason() == Some(orlum_core::reason::APP_MISSING) {
                    not_installed("its registered DLL is missing")
                } else {
                    e
                }
            })?;
            std::mem::forget(lib);
            // SAFETY: creates the registered in-process class; no outer object.
            let obj: IDispatch =
                unsafe { CoCreateInstance(&CLSID, None::<&IUnknown>, CLSCTX_INPROC_SERVER) }
                    .map_err(|e| {
                        if e.code() == REGDB_E_CLASSNOTREG {
                            not_installed("its COM class is not registered")
                        } else {
                            com_error("creating aura.sdk", &e)
                        }
                    })?;
            com.sdk = Some(Disp(obj));
            Ok(com)
        }

        fn sdk(&self) -> Result<&Disp> {
            self.sdk
                .as_ref()
                .ok_or_else(|| Error::device_io("the Aura SDK is closed"))
        }

        fn device(&mut self, index: usize) -> Result<&mut Device> {
            self.devices
                .get_mut(index)
                .ok_or_else(|| Error::not_found("Aura device index out of range"))
        }
    }

    impl AuraApi for Com {
        fn switch_mode(&mut self) -> Result<()> {
            self.sdk()?.call("SwitchMode", &mut []).map(drop)
        }

        fn enumerate(&mut self) -> Result<Vec<RawAura>> {
            self.devices.clear();
            let collection = self
                .sdk()?
                .call("Enumerate", &mut [Var::ui4(0)])?
                .dispatch("Enumerate")?;
            let count = collection
                .count()?
                .clamp(0, MAX_DEVICES_PER_BRIDGE as i32 * 2);
            let mut out = Vec::new();
            for i in 0..count {
                let obj = collection.item(i)?;
                let type_id = obj.get("Type")?.u32("Type")?;
                let name = obj.get("Name")?.text();
                let width = obj.get("Width")?.u32("Width").unwrap_or(0);
                let height = obj.get("Height")?.u32("Height").unwrap_or(0);
                let lights_collection = obj.get("Lights")?.dispatch("Lights")?;
                let n = lights_collection.count()?.max(0);
                let mut lights = Vec::new();
                if i64::from(n) <= MAX_LEDS_PER_DEVICE as i64 {
                    for j in 0..n {
                        lights.push(lights_collection.item(j)?);
                    }
                }
                out.push(RawAura {
                    type_id,
                    name,
                    width,
                    height,
                    lights: n as u32,
                });
                self.devices.push(Device {
                    obj,
                    lights,
                    rgb: None,
                });
            }
            Ok(out)
        }

        fn release_control(&mut self) -> Result<bool> {
            let sdk = self.sdk()?;
            // Only IAuraSdk2 (SDK 1.02.01 and later) has it.
            let Ok(id) = sdk.id("ReleaseControl") else {
                return Ok(false);
            };
            sdk.invoke("ReleaseControl", id, DISPATCH_METHOD, &mut [Var::ui4(0)])?;
            Ok(true)
        }

        fn set_light(&mut self, device: usize, light: usize, color: Rgb) -> Result<()> {
            let dev = self.device(device)?;
            let Some(obj) = dev.lights.get(light) else {
                return Err(Error::not_found("Aura light index out of range"));
            };
            let ids = match dev.rgb {
                Some(ids) => ids,
                None => {
                    let ids = [obj.id("Red")?, obj.id("Green")?, obj.id("Blue")?];
                    dev.rgb = Some(ids);
                    ids
                }
            };
            for (id, v) in ids.into_iter().zip(color.to_array()) {
                obj.invoke(
                    "setting a colour",
                    id,
                    DISPATCH_PROPERTYPUT,
                    &mut [Var::ui1(v)],
                )?;
            }
            Ok(())
        }

        fn apply(&mut self, device: usize) -> Result<()> {
            self.device(device)?.obj.call("Apply", &mut []).map(drop)
        }

        fn close(&mut self) {
            self.devices.clear();
            self.sdk = None;
            if std::mem::take(&mut self.com) {
                // SAFETY: balances the successful CoInitializeEx of `open` on this thread,
                // after every interface of this object was released above.
                unsafe { CoUninitialize() };
            }
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            self.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use orlum_proto::bridge::BridgeState;

    use super::*;
    use crate::sdk::device::valid_key;

    fn raw(type_id: u32, name: &str, width: u32, height: u32, lights: u32) -> RawAura {
        RawAura {
            type_id,
            name: name.to_owned(),
            width,
            height,
            lights,
        }
    }

    #[test]
    fn mapping_kinds_keys_and_zones() {
        let mapped = map_devices(&[
            raw(0x0001_0000, "AsusMB", 8, 1, 8),
            raw(0x0008_0000, "ROG Strix Scope", 22, 6, 132),
            raw(0x0007_0000, "DRAM", 0, 0, 10),
            raw(0x0007_0000, "DRAM", 0, 0, 10),
            raw(0x0003_0000, "", 1, 1, 0),
            raw(0x000D_1000, "ROG Ryujin", 3, 3, 4),
        ]);
        assert_eq!(mapped.len(), 5);
        let keys: Vec<&str> = mapped.iter().map(|m| m.device.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "00010000-AsusMB-0",
                "00080000-ROG_Strix_Scope-0",
                "00070000-DRAM-0",
                "00070000-DRAM-1",
                "000d1000-ROG_Ryujin-0"
            ]
        );
        assert!(keys.iter().all(|k| valid_key(k)));
        let kinds: Vec<&str> = mapped.iter().map(|m| m.device.kind.as_str()).collect();
        assert_eq!(kinds, ["motherboard", "keyboard", "dram", "dram", "cooler"]);
        assert_eq!(
            mapped[0].device.zones,
            [BridgeZone::Linear {
                name: "LEDs".into(),
                leds: 8
            }]
        );
        assert_eq!(
            mapped[1].device.zones,
            [BridgeZone::Matrix {
                name: "Keyboard".into(),
                rows: 6,
                cols: 22
            }]
        );
        // 3 x 3 does not hold 4 lights: linear.
        assert_eq!(mapped[4].device.zones[0].led_count(), 4);
        assert_eq!(mapped[4].index, 5);
        assert_eq!(kind_for(0x0008_1001), "keyboard");
        assert_eq!(kind_for(0x000B_0000), "other");
        assert_eq!(aura_key(0x0009_0000, " \u{7} ", 2), "00090000-device-2");
    }

    #[derive(Default)]
    struct Log {
        devices: Vec<RawAura>,
        no_release: bool,
        calls: Vec<String>,
    }

    struct Fake(Rc<RefCell<Log>>);

    impl AuraApi for Fake {
        fn switch_mode(&mut self) -> Result<()> {
            self.0.borrow_mut().calls.push("SwitchMode".into());
            Ok(())
        }
        fn enumerate(&mut self) -> Result<Vec<RawAura>> {
            let mut l = self.0.borrow_mut();
            l.calls.push("Enumerate".into());
            Ok(l.devices.clone())
        }
        fn release_control(&mut self) -> Result<bool> {
            let mut l = self.0.borrow_mut();
            if l.no_release {
                return Ok(false);
            }
            l.calls.push("ReleaseControl".into());
            Ok(true)
        }
        fn set_light(&mut self, device: usize, light: usize, c: Rgb) -> Result<()> {
            self.0.borrow_mut().calls.push(format!(
                "set {device}/{light} {:02x}{:02x}{:02x}",
                c.r, c.g, c.b
            ));
            Ok(())
        }
        fn apply(&mut self, device: usize) -> Result<()> {
            self.0.borrow_mut().calls.push(format!("Apply {device}"));
            Ok(())
        }
        fn close(&mut self) {
            self.0.borrow_mut().calls.push("close".into());
        }
    }

    fn backend(log: &Rc<RefCell<Log>>) -> Aura {
        let log = Rc::clone(log);
        Aura::new(Box::new(move || {
            Ok(Box::new(Fake(Rc::clone(&log))) as Box<dyn AuraApi>)
        }))
    }

    #[test]
    fn empty_enumeration_is_app_not_running() {
        let log = Rc::new(RefCell::new(Log::default()));
        let e = backend(&log).connect().expect_err("no devices");
        assert_eq!(
            BridgeState::from_reason(e.reason()),
            BridgeState::AppNotRunning
        );
        assert!(e.hint().is_some());
        assert_eq!(
            log.borrow().calls,
            ["SwitchMode", "Enumerate", "ReleaseControl", "close"]
        );
    }

    #[test]
    fn missing_sdk_is_reported_by_open() {
        let mut b = Aura::new(Box::new(|| {
            Err(Error::not_found("not installed").with_reason(orlum_core::reason::APP_MISSING))
        }));
        let e = b.connect().expect_err("missing");
        assert_eq!(
            BridgeState::from_reason(e.reason()),
            BridgeState::AppMissing
        );
    }

    #[test]
    fn frames_write_changed_lights_then_apply() {
        let log = Rc::new(RefCell::new(Log {
            devices: vec![
                raw(0x0001_0000, "AsusMB", 3, 1, 3),
                raw(0x0009_0000, "Mouse", 0, 0, 2),
            ],
            ..Log::default()
        }));
        let mut b = backend(&log);
        b.connect().expect("connect");
        let list = b.devices().expect("devices");
        assert_eq!(list.len(), 2);
        log.borrow_mut().calls.clear();
        let red = Rgb::new(0xff, 0, 0);
        let blue = Rgb::new(0, 0, 0xff);
        b.write("00010000-AsusMB-0", &[red, red, blue])
            .expect("write");
        b.flush().expect("flush");
        b.write("00010000-AsusMB-0", &[red, blue, blue])
            .expect("write");
        b.flush().expect("flush");
        assert!(b.write("00010000-AsusMB-0", &[red]).is_err());
        b.release("00010000-AsusMB-0").expect("release");
        b.write("00010000-AsusMB-0", &[red, blue, blue])
            .expect("write again");
        b.disconnect();
        assert_eq!(
            log.borrow().calls,
            [
                "SwitchMode",
                "set 0/0 ff0000",
                "set 0/1 ff0000",
                "set 0/2 0000ff",
                "Apply 0",
                "set 0/1 0000ff",
                "Apply 0",
                "ReleaseControl",
                "SwitchMode",
                "set 0/0 ff0000",
                "set 0/1 0000ff",
                "set 0/2 0000ff",
                "ReleaseControl",
                "close"
            ]
        );
    }

    #[test]
    fn without_release_control_the_sdk_keeps_control() {
        let log = Rc::new(RefCell::new(Log {
            devices: vec![raw(0x0001_0000, "AsusMB", 0, 0, 1)],
            no_release: true,
            ..Log::default()
        }));
        let mut b = backend(&log);
        b.connect().expect("connect");
        b.devices().expect("devices");
        b.write("00010000-AsusMB-0", &[Rgb::new(1, 2, 3)])
            .expect("write");
        assert_eq!(
            log.borrow().calls,
            ["SwitchMode", "Enumerate", "Enumerate", "set 0/0 010203"]
        );
    }
}
