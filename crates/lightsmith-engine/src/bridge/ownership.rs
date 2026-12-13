// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! One writer per device: ownership rules R1-R4 (design D4). Pure functions; the hub
//! applies them on every attach, rescan and native add/remove, and runs the 10 s / 30 s
//! hand-over timers of rule R3.

use lightsmith_core::{DeviceId, DeviceKind};
use lightsmith_drivers::sdk::{BUS, SdkDevice, kind_group};

use super::config::{BridgePrefs, Prefer};

/// A device on another bus, as the ownership rules see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeDev {
    pub id: DeviceId,
    /// `None` while the kind is not known (the device has not opened and its detector does
    /// not know the kind): it then counts for every kind group.
    pub kind: Option<DeviceKind>,
}

/// Decision for one bridge device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ownership {
    Published,
    /// A native device drives this hardware (or may: same brand and kind group).
    Suppressed(DeviceId),
    /// Name matches `skip`.
    Skipped,
}

/// Apply R1-R4 to one bridge device. `handover`: rule R3 has handed the brand to the bridge
/// (prefer = bridge, bridge `ok` for 10 s).
pub fn evaluate(
    dev: &SdkDevice,
    prefs: &BridgePrefs,
    handover: bool,
    natives: &[NativeDev],
) -> Ownership {
    let name = &dev.info.name;
    // R4: skip wins over include.
    if prefs.skip.iter().any(|g| g.matches(name)) {
        return Ownership::Skipped;
    }
    if prefs.include.iter().any(|g| g.matches(name)) {
        return Ownership::Published;
    }
    let natives = || natives.iter().filter(|n| n.id.bus() != BUS);
    // R1: the same USB ids are one device.
    let exact = dev.usb.and_then(|u| {
        natives()
            .find(|n| n.id.vid() == u.vid && n.id.pid() == u.pid)
            .map(|n| n.id.clone())
    });
    // R2: the brand has a native device in the same kind group, in any status in which an
    // enabled native driver claims it (the caller leaves out switched-off devices).
    let group = dev.group();
    let same_group = || {
        natives()
            .find(|n| {
                dev.bridge.owns_usb(n.id.vid(), n.id.pid())
                    && n.kind.is_none_or(|k| kind_group(k) == group)
            })
            .map(|n| n.id.clone())
    };
    match prefs.prefer {
        Prefer::Native => match exact.or_else(same_group) {
            Some(native) => Ownership::Suppressed(native),
            None => Ownership::Published,
        },
        // R3: the brand goes to the bridge once the hand-over is active; until then a
        // device with a native twin waits, so there is never a second writer.
        Prefer::Bridge if handover => Ownership::Published,
        Prefer::Bridge => match exact.or_else(same_group) {
            Some(native) => Ownership::Suppressed(native),
            None => Ownership::Published,
        },
    }
}

#[cfg(test)]
mod tests {
    use lightsmith_core::NameGlob;
    use lightsmith_drivers::sdk::validate_attach;
    use lightsmith_proto::bridge::{
        BridgeAttachParams, BridgeDevice, BridgeHostInfo, BridgeOffer, BridgeState, BridgeZone,
        UsbIds,
    };

    use super::*;

    fn bridge_dev(bridge: &str, name: &str, kind: &str, usb: Option<(u16, u16)>) -> SdkDevice {
        let params = BridgeAttachParams {
            protocol: 1,
            host: BridgeHostInfo::default(),
            bridges: vec![BridgeOffer {
                name: bridge.into(),
                state: BridgeState::Ok,
                message: None,
                hint: None,
                devices: vec![BridgeDevice {
                    key: "k".into(),
                    name: name.into(),
                    vendor: String::new(),
                    kind: kind.into(),
                    model: None,
                    usb: usb.map(|(vid, pid)| UsbIds { vid, pid }),
                    serial: None,
                    min_frame_interval_ms: None,
                    zones: vec![BridgeZone::Linear {
                        name: "Z".into(),
                        leds: 4,
                    }],
                }],
            }],
            caller: None,
        };
        validate_attach(&params, &|_| true, false)
            .expect("valid")
            .remove(0)
            .devices
            .remove(0)
    }

    fn native(id: &str, kind: Option<DeviceKind>) -> NativeDev {
        NativeDev {
            id: id.parse().expect("id"),
            kind,
        }
    }

    fn prefs(prefer: Prefer) -> BridgePrefs {
        BridgePrefs {
            prefer,
            ..BridgePrefs::default()
        }
    }

    #[test]
    fn r1_same_ids_native_preferred() {
        let d = bridge_dev("icue", "K100", "keyboard", Some((0x1b1c, 0x1b2d)));
        let n = [native("hid:1b1c:1b2d:x", Some(DeviceKind::Keyboard))];
        assert_eq!(
            evaluate(&d, &prefs(Prefer::Native), false, &n),
            Ownership::Suppressed(n[0].id.clone())
        );
        assert_eq!(
            evaluate(&d, &prefs(Prefer::Bridge), true, &n),
            Ownership::Published
        );
    }

    #[test]
    fn r2_brand_and_group_in_any_status() {
        let kb = bridge_dev("icue", "K70", "keyboard", None);
        let cooler = bridge_dev("icue", "H150i", "cooler", None);
        let n = [native("hid:1b1c:1b11:x", Some(DeviceKind::Keyboard))];
        let p = prefs(Prefer::Native);
        assert_eq!(
            evaluate(&kb, &p, false, &n),
            Ownership::Suppressed(n[0].id.clone())
        );
        assert_eq!(evaluate(&cooler, &p, false, &n), Ownership::Published);
        // Another brand does not count; a device still opening counts for every group.
        let other = [native("hid:1532:0001:x", Some(DeviceKind::Keyboard))];
        assert_eq!(evaluate(&kb, &p, false, &other), Ownership::Published);
        let opening = [native("hid:1b1c:0c20:x", None)];
        assert!(matches!(
            evaluate(&cooler, &p, false, &opening),
            Ownership::Suppressed(_)
        ));
        // Bridge devices never suppress each other.
        let sdk = [native(
            "sdk:0000:0000:icue-0123456789ab",
            Some(DeviceKind::Keyboard),
        )];
        assert_eq!(evaluate(&kb, &p, false, &sdk), Ownership::Published);
    }

    #[test]
    fn r3_waits_for_the_handover() {
        let mouse = bridge_dev("chroma", "Mouse", "mouse", None);
        let n = [native("hid:1532:0099:x", Some(DeviceKind::Mouse))];
        let p = prefs(Prefer::Bridge);
        assert!(matches!(
            evaluate(&mouse, &p, false, &n),
            Ownership::Suppressed(_)
        ));
        assert_eq!(evaluate(&mouse, &p, true, &n), Ownership::Published);
        assert_eq!(evaluate(&mouse, &p, false, &[]), Ownership::Published);
    }

    #[test]
    fn r4_skip_and_include() {
        let ram = bridge_dev("icue", "Vengeance RGB PRO", "dram", None);
        let kb = bridge_dev("icue", "K100 RGB", "keyboard", None);
        let p = BridgePrefs {
            skip: vec![NameGlob::new("*Vengeance*").expect("glob")],
            include: vec![
                NameGlob::new("*K100*").expect("glob"),
                NameGlob::new("*Vengeance*").expect("glob"),
            ],
            ..BridgePrefs::default()
        };
        let n = [native("hid:1b1c:1b7c:x", Some(DeviceKind::Keyboard))];
        assert_eq!(evaluate(&ram, &p, false, &n), Ownership::Skipped);
        assert_eq!(evaluate(&kb, &p, false, &n), Ownership::Published);
    }
}
