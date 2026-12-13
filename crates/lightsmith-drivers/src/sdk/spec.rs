// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! The fixed bridge table and the kind groups of the ownership rules (design D4, D5).

use lightsmith_core::DeviceKind;
use lightsmith_proto::bridge::BridgeState;

/// USB vendor id of a brand, optionally narrowed to some product ids (Wooting's older
/// keyboards use Atmel's vendor id `03eb`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VendorMatch {
    pub vid: u16,
    pub pids: Option<&'static [u16]>,
}

impl VendorMatch {
    const fn vid(vid: u16) -> Self {
        Self { vid, pids: None }
    }

    /// Whether a native device with these ids belongs to the brand.
    pub fn matches(&self, vid: u16, pid: u16) -> bool {
        self.vid == vid && self.pids.is_none_or(|p| p.contains(&pid))
    }
}

/// One bridge: its fixed name, driver name, brand and what to tell the user.
#[derive(Debug, PartialEq, Eq)]
pub struct BridgeSpec {
    /// Bridge name (`icue`, ...): the `[bridges.<name>]` key and part of device ids.
    pub name: &'static str,
    /// Driver name gated by `[drivers]` (`sdk_<name>`).
    pub driver: &'static str,
    /// Vendor shown for devices that give none.
    pub vendor: &'static str,
    /// USB vendor ids of the brand (ownership rule R2/R3).
    pub vendor_ids: &'static [VendorMatch],
    /// The vendor application the SDK talks to.
    pub app: &'static str,
    /// Where the SDK is switched on in the vendor application.
    pub sdk_setting: &'static str,
}

impl BridgeSpec {
    /// Whether a native device with these USB ids belongs to this bridge's brand.
    pub fn owns_usb(&self, vid: u16, pid: u16) -> bool {
        self.vendor_ids.iter().any(|m| m.matches(vid, pid))
    }

    /// The next step for the user in `state`, or `None` when there is nothing to do.
    pub fn hint(&self, state: BridgeState) -> Option<String> {
        let name = self.name;
        let driver = self.driver;
        match state {
            BridgeState::Ok => None,
            BridgeState::Disabled => Some(format!(
                "Add \"{driver}\" to `[drivers] enable` in config.toml and restart Lightsmith to use the {name} bridge."
            )),
            BridgeState::NoHost => Some(NO_HOST_HINT.to_owned()),
            BridgeState::AppMissing => Some(format!(
                "Install {}; the {name} bridge loads its SDK from that installation.",
                self.app
            )),
            BridgeState::AppNotRunning => Some(format!(
                "Start {} and keep it running; the bridge retries on its own.",
                self.app
            )),
            BridgeState::SdkDisabled => Some(format!("Turn on {}.", self.sdk_setting)),
            BridgeState::Error => None,
        }
    }
}

/// Hint for a bridge driver that is enabled while no bridge host is attached.
pub const NO_HOST_HINT: &str = "Run `lightsmith bridge run` in your Windows session, or run `lightsmith bridge autostart enable` once to start it at every sign-in.";

/// Bridges whose SDK library comes with the vendor's SDK download rather than with the
/// vendor application, so its path is set in `[bridges.<name>] library`.
pub const LIBRARY_BRIDGES: &[&str] = &["icue", "mysticlight", "wooting"];

/// Whether `[bridges.<name>] library` applies to bridge `name`.
pub fn takes_library(name: &str) -> bool {
    LIBRARY_BRIDGES.contains(&name)
}

/// The seven vendor bridges, in table order.
pub static BRIDGES: &[BridgeSpec] = &[
    BridgeSpec {
        name: "icue",
        driver: "sdk_icue",
        vendor: "Corsair",
        vendor_ids: &[VendorMatch::vid(0x1b1c)],
        app: "Corsair iCUE",
        sdk_setting: "\"Enable SDK\" in the iCUE settings",
    },
    BridgeSpec {
        name: "chroma",
        driver: "sdk_chroma",
        vendor: "Razer",
        vendor_ids: &[VendorMatch::vid(0x1532)],
        app: "Razer Synapse with Chroma",
        sdk_setting: "Chroma Connect (\"Apps\") in Razer Synapse",
    },
    BridgeSpec {
        name: "logitech",
        driver: "sdk_logitech",
        vendor: "Logitech",
        vendor_ids: &[VendorMatch::vid(0x046d)],
        app: "Logitech G HUB",
        sdk_setting: "\"Allow programs to control lighting\" (LIGHTSYNC SDK) in the G HUB settings",
    },
    BridgeSpec {
        name: "gamesense",
        driver: "sdk_gamesense",
        vendor: "SteelSeries",
        vendor_ids: &[VendorMatch::vid(0x1038)],
        app: "SteelSeries GG (Engine)",
        sdk_setting: "GameSense apps in SteelSeries GG Engine",
    },
    BridgeSpec {
        name: "aura",
        driver: "sdk_aura",
        vendor: "ASUS",
        vendor_ids: &[VendorMatch::vid(0x0b05)],
        app: "ASUS Armoury Crate (Aura)",
        sdk_setting: "the Aura lighting service of Armoury Crate (LightingService)",
    },
    BridgeSpec {
        name: "mysticlight",
        driver: "sdk_mysticlight",
        vendor: "MSI",
        vendor_ids: &[VendorMatch::vid(0x1462), VendorMatch::vid(0x0db0)],
        app: "MSI Center with the Mystic Light module",
        sdk_setting: "Mystic Light in MSI Center",
    },
    BridgeSpec {
        name: "wooting",
        driver: "sdk_wooting",
        vendor: "Wooting",
        vendor_ids: &[
            VendorMatch::vid(0x31e3),
            VendorMatch {
                vid: 0x03eb,
                pids: Some(&[0xff01, 0xff02]),
            },
        ],
        app: "the Wooting RGB SDK (wooting-rgb-sdk64.dll, or set `[bridges.wooting] library`)",
        sdk_setting: "the Wooting RGB SDK",
    },
];

/// The loopback bridge: tests and end-to-end checks without a vendor app. It exists only
/// under `LIGHTSMITH_INSTANCE` (design D6).
pub static LOOPBACK: BridgeSpec = BridgeSpec {
    name: "loopback",
    driver: "sdk_loopback",
    vendor: "Lightsmith",
    vendor_ids: &[],
    app: "the loopback bridge (LIGHTSMITH_INSTANCE only)",
    sdk_setting: "the loopback bridge",
};

/// Every bridge this process knows: the seven vendor bridges, plus the loopback bridge when
/// `loopback` is true (a named test instance).
pub fn specs(loopback: bool) -> impl Iterator<Item = &'static BridgeSpec> {
    BRIDGES.iter().chain(loopback.then_some(&LOOPBACK))
}

/// Look up a bridge by name.
pub fn spec(name: &str, loopback: bool) -> Option<&'static BridgeSpec> {
    specs(loopback).find(|s| s.name == name)
}

/// Device kinds compared by the ownership rules (design D4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum KindGroup {
    Keyboard,
    Mouse,
    Mousepad,
    Audio,
    System,
}

/// The kind group of `kind`: {keyboard}, {mouse}, {mousepad}, {headset, speaker,
/// microphone}, and everything else.
pub fn kind_group(kind: DeviceKind) -> KindGroup {
    match kind {
        DeviceKind::Keyboard => KindGroup::Keyboard,
        DeviceKind::Mouse => KindGroup::Mouse,
        DeviceKind::Mousepad => KindGroup::Mousepad,
        DeviceKind::Headset | DeviceKind::Speaker | DeviceKind::Microphone => KindGroup::Audio,
        _ => KindGroup::System,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_consistent() {
        assert_eq!(BRIDGES.len(), 7);
        for s in specs(true) {
            assert_eq!(s.driver, format!("sdk_{}", s.name));
            assert!(s.name.len() <= 12 && s.name.bytes().all(|b| b.is_ascii_lowercase()));
        }
        assert!(spec("loopback", false).is_none());
        assert!(spec("loopback", true).is_some());
        assert!(spec("chroma", false).is_some());
    }

    #[test]
    fn brand_matching() {
        let wooting = spec("wooting", false).expect("wooting");
        assert!(wooting.owns_usb(0x31e3, 0x1100));
        assert!(wooting.owns_usb(0x03eb, 0xff01));
        assert!(!wooting.owns_usb(0x03eb, 0x2ff4));
        let msi = spec("mysticlight", false).expect("msi");
        assert!(msi.owns_usb(0x0db0, 1) && msi.owns_usb(0x1462, 2));
        assert!(!msi.owns_usb(0x1b1c, 2));
    }

    #[test]
    fn groups() {
        assert_eq!(kind_group(DeviceKind::Speaker), KindGroup::Audio);
        assert_eq!(kind_group(DeviceKind::Dram), kind_group(DeviceKind::Cooler));
        assert_ne!(
            kind_group(DeviceKind::Mouse),
            kind_group(DeviceKind::Mousepad)
        );
    }

    #[test]
    fn hints_name_the_next_step() {
        let icue = spec("icue", false).expect("icue");
        assert!(
            icue.hint(BridgeState::Disabled)
                .is_some_and(|h| h.contains("\"sdk_icue\""))
        );
        assert!(
            icue.hint(BridgeState::AppMissing)
                .is_some_and(|h| h.contains("iCUE"))
        );
        assert!(
            icue.hint(BridgeState::NoHost)
                .is_some_and(|h| h.contains("lightsmith bridge run"))
        );
        assert_eq!(icue.hint(BridgeState::Ok), None);
    }
}
