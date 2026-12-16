// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUController.h @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/RGBController_GigabyteRGBFusion2BlackwellGPU.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream: part of the OpenRGB project (no individual author line in these files).

use super::*;
use crate::i2c::{FakeI2c, I2cOp, ReadOnly};

fn fake(reply: [u8; 4]) -> FakeI2c {
    FakeI2c::new().with_device(
        ADDRESS,
        Box::new(move |op| match op {
            I2cOp::I2cRead { len, .. } => Some(reply[..*len].to_vec()),
            I2cOp::I2cWrite { .. } => Some(Vec::new()),
            _ => None,
        }),
    )
}

/// A bus shared with the test, so the controller can own a boxed handle.
#[derive(Clone)]
struct Shared(std::sync::Arc<std::sync::Mutex<FakeI2c>>);

impl I2cBus for Shared {
    fn label(&self) -> String {
        "shared fake".to_owned()
    }
    fn i2c_write(&mut self, addr: u8, data: &[u8]) -> Result<()> {
        self.0.lock().unwrap().i2c_write(addr, data)
    }
    fn i2c_read(&mut self, addr: u8, buf: &mut [u8]) -> Result<()> {
        self.0.lock().unwrap().i2c_read(addr, buf)
    }
}

impl Shared {
    fn new(reply: [u8; 4]) -> Self {
        Self(std::sync::Arc::new(std::sync::Mutex::new(fake(reply))))
    }
    fn take(&self) -> Vec<I2cOp> {
        self.0.lock().unwrap().take_ops()
    }
}

fn writes(ops: &[I2cOp]) -> Vec<Vec<u8>> {
    ops.iter()
        .filter_map(|o| match o {
            I2cOp::I2cWrite { addr, data } => {
                assert_eq!(*addr, ADDRESS);
                Some(data.clone())
            }
            _ => None,
        })
        .collect()
}

/// A 64-byte packet from its leading bytes.
fn pkt(head: &[u8]) -> Vec<u8> {
    let mut p = head.to_vec();
    p.resize(PACKET_LEN, 0);
    p
}

fn pci(vendor: u16, device: u16, svid: u16, ssid: u16) -> PciIdentity {
    PciIdentity {
        vendor,
        device,
        subsystem_vendor: svid,
        subsystem_device: ssid,
    }
}

const OWNER: PciIdentity = PciIdentity::from_words(0x2c05_10de, 0x41fe_1458);

fn card_with(layout: Layout) -> CardMatch {
    CardMatch {
        pci: OWNER,
        name: None,
        layout,
        source: LayoutSource::Config,
    }
}

fn open(layout: Layout) -> (Controller, Shared) {
    let bus = Shared::new([0x01, 0x01, 0x01, 0x00]);
    let mut c = Controller::open(Box::new(bus.clone()), card_with(layout)).expect("open");
    c.mode_gap = Duration::ZERO;
    bus.take();
    (c, bus)
}

const RED: Rgb = Rgb {
    r: 0xff,
    g: 0,
    b: 0,
};
const C1: Rgb = Rgb {
    r: 0x11,
    g: 0x22,
    b: 0x33,
};
const C2: Rgb = Rgb {
    r: 0x44,
    g: 0x55,
    b: 0x66,
};

#[test]
fn detection_sends_zero_writes() {
    let mut bus = fake([0x01, 0x01, 0x01, 0x00]);
    assert_eq!(detect(&mut bus).unwrap(), [1, 1, 1, 0]);
    assert_eq!(
        bus.ops(),
        &[I2cOp::I2cRead {
            addr: ADDRESS,
            len: 4
        }]
    );
    assert!(bus.writes().is_empty());
    // Nothing at 0x75: a no-acknowledge error, still nothing written.
    let mut empty = FakeI2c::new();
    assert!(detect(&mut empty).is_err());
    assert!(empty.writes().is_empty());
    // The read-only view refuses a write before it reaches the bus.
    let mut bus = fake([1, 1, 1, 0]);
    let err = ReadOnly(&mut bus).i2c_write(ADDRESS, &[0x10]).unwrap_err();
    assert_eq!(err.reason(), Some(orlum_core::reason::READ_ONLY_BUS));
    assert!(bus.ops().is_empty());
}

#[test]
fn handshake_golden_bytes() {
    let bus = Shared::new([0x01, 0x01, 0x01, 0x00]);
    let c = Controller::open(Box::new(bus.clone()), card_with(Layout::Single)).unwrap();
    assert_eq!(c.handshake_reply(), [1, 1, 1, 0]);
    let ops = bus.take();
    assert_eq!(
        ops,
        vec![
            I2cOp::I2cWrite {
                addr: 0x75,
                data: pkt(&[0x10, 0x01]),
            },
            I2cOp::I2cRead { addr: 0x75, len: 4 },
        ]
    );
}

#[test]
fn handshake_replies() {
    assert!(reply_ok(&[1, 1, 1, 0])); // RTX 5070 Ti Eagle / Gaming OC
    assert!(reply_ok(&[1, 1, 1, 0x10])); // RTX 5080 AORUS MASTER
    assert!(reply_ok(&[1, 2, 1, 0])); // RX 9070 XT GAMING OC
    for bad in [[0, 1, 1, 0], [1, 3, 1, 0], [1, 1, 0, 0], [0xff; 4], [0; 4]] {
        assert!(!reply_ok(&bad), "{bad:?}");
        let bus = Shared::new(bad);
        let err = Controller::open(Box::new(bus.clone()), card_with(Layout::Gaming))
            .err()
            .expect("rejected");
        assert_eq!(err.reason(), Some(orlum_core::reason::HANDSHAKE_REJECTED));
        // Only the handshake went out: one write, one read, no zone packet.
        assert_eq!(writes(&bus.take()), vec![pkt(&[0x10, 0x01])]);
    }
}

#[test]
fn direct_frame_per_layout() {
    let d = |zone: u8, c: Rgb| pkt(&[0x16, 0x01, 0x00, 0x00, 0x0a, c.r, c.g, c.b, 0x00, zone]);

    let (mut c, bus) = open(Layout::Single);
    c.write_frame(&[C1]).unwrap();
    assert_eq!(writes(&bus.take()), vec![d(0, C1)]);

    // Unknown card: one zone, mirrored to hardware zones 0-5.
    let (mut c, bus) = open(Layout::AllZones);
    c.write_frame(&[C1]).unwrap();
    assert_eq!(
        writes(&bus.take()),
        (0..6).map(|z| d(z, C1)).collect::<Vec<_>>()
    );

    // Gaming: fans 0-2, side 3; hardware zones 4 and 5 repeat the side.
    let side = Rgb { r: 7, g: 8, b: 9 };
    let (mut c, bus) = open(Layout::Gaming);
    c.write_frame(&[C1, C2, RED, side]).unwrap();
    assert_eq!(
        writes(&bus.take()),
        vec![
            d(0, C1),
            d(1, C2),
            d(2, RED),
            d(3, side),
            d(4, side),
            d(5, side)
        ]
    );

    let (mut c, bus) = open(Layout::Waterforce);
    c.write_frame(&[C1, C2]).unwrap();
    assert_eq!(writes(&bus.take()), vec![d(0, C1), d(1, C2), d(2, C2)]);

    // AORUS Waterforce: hardware zone 0 is skipped.
    let (mut c, bus) = open(Layout::AorusWaterforce);
    c.write_frame(&[C1, C2, RED, side]).unwrap();
    assert_eq!(
        writes(&bus.take()),
        vec![d(1, C1), d(2, C2), d(3, RED), d(4, side)]
    );
}

#[test]
fn aorus_master_5080_per_led_fans() {
    let (mut c, bus) = open(Layout::AorusMaster5080);
    assert_eq!(c.led_count(), 26);
    let mut frame = vec![C1; 8]; // right fan: uniform
    frame.extend([C1, C2, C1, C2, C1, C2, C1, C2]); // left fan: per LED
    frame.extend([RED; 8]); // middle fan
    frame.push(C2); // side logo
    frame.push(RED); // top logo
    c.write_frame(&frame).unwrap();
    let w = writes(&bus.take());
    assert_eq!(w.len(), 6);
    assert_eq!(w[0], pkt(&[0x16, 1, 0, 0, 0x0a, 0x11, 0x22, 0x33, 0, 0, 0]));
    // Eight triples from offset 11 on this layout.
    let mut left = vec![0x16, 1, 0, 0, 0x0a, 0x11, 0x22, 0x33, 0, 1, 8];
    for i in 0..8 {
        let c = if i % 2 == 0 { C1 } else { C2 };
        left.extend([c.r, c.g, c.b]);
    }
    assert_eq!(w[1], pkt(&left));
    assert_eq!(w[2], pkt(&[0x16, 1, 0, 0, 0x0a, 0xff, 0, 0, 0, 2, 0]));
    assert_eq!(w[3], pkt(&[0x16, 1, 0, 0, 0x0a, 0x44, 0x55, 0x66, 0, 3, 0]));
    assert_eq!(w[4], pkt(&[0x16, 1, 0, 0, 0x0a, 0xff, 0, 0, 0, 4, 0]));
    assert_eq!(w[5], pkt(&[0x16, 1, 0, 0, 0x0a, 0xff, 0, 0, 0, 5, 0]));
}

#[test]
fn colour_offset_twelve_on_other_layouts() {
    let p = zone_packet(REG_COLOR, 0, 0, 0x0a, 0, &[C1, C2], 12).unwrap();
    assert_eq!(
        p.to_vec(),
        pkt(&[
            0x16, 1, 0, 0, 0x0a, 0x11, 0x22, 0x33, 0, 0, 2, 0, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66
        ])
    );
    assert!(
        zone_packet(
            REG_COLOR,
            0,
            0,
            0x0a,
            0,
            &[C1, C2, C1, C2, C1, C2, C1, C2, C1],
            12
        )
        .is_err()
    );
}

#[test]
fn aorus_5090d_frames_go_to_the_mode_register_as_static() {
    let (mut c, bus) = open(Layout::AorusMaster5090DV2Ice);
    c.write_frame(&[C1, C2, RED, C1, C2]).unwrap();
    let w = writes(&bus.take());
    let s = |zone: u8, c: Rgb| pkt(&[0x12, 1, 0x01, 0, 0x0a, c.r, c.g, c.b, 0, zone]);
    assert_eq!(
        w,
        vec![s(0, C1), s(1, C2), s(2, RED), s(3, C1), s(4, C2), s(5, C2)]
    );
    let d = describe(Layout::AorusMaster5090DV2Ice).unwrap();
    assert_eq!(d.min_frame_interval, MODE_REGISTER_GAP * 6);
    assert!(d.min_frame_interval >= Duration::from_millis(6000 / 9));
}

#[test]
fn off_is_a_black_direct_frame() {
    let (mut c, bus) = open(Layout::Gaming);
    c.write_frame(&[Rgb::BLACK; 4]).unwrap();
    let w = writes(&bus.take());
    assert_eq!(w.len(), 6);
    for (zone, p) in w.iter().enumerate() {
        assert_eq!(
            p,
            &pkt(&[0x16, 0x01, 0x00, 0x00, 0x0a, 0, 0, 0, 0, zone as u8])
        );
    }
}

#[test]
fn hardware_modes() {
    let (mut c, bus) = open(Layout::Gaming);
    let names: Vec<&str> = c
        .description()
        .modes
        .iter()
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "Direct",
            "Static",
            "Breathing",
            "Flashing",
            "Double flashing",
            "Spectrum cycle",
            "Wave"
        ]
    );
    // Direct sends nothing.
    c.set_mode(0, &ModeSettings::default()).unwrap();
    assert!(bus.take().is_empty());
    // Static: register 0x12, mode 1, speed 0, brightness, colour, one packet per zone.
    let st = ModeSettings {
        brightness: Some(5),
        colors: vec![RED],
        ..ModeSettings::default()
    };
    c.set_mode(1, &st).unwrap();
    let w = writes(&bus.take());
    assert_eq!(w.len(), 6);
    for (zone, p) in w.iter().enumerate() {
        assert_eq!(
            p,
            &pkt(&[0x12, 0x01, 0x01, 0x00, 0x05, 0xff, 0, 0, 0, zone as u8])
        );
    }
    // Breathing: speed from the settings, brightness forced to the maximum.
    let br = ModeSettings {
        speed: Some(6),
        colors: vec![C1],
        ..ModeSettings::default()
    };
    c.set_mode(2, &br).unwrap();
    assert_eq!(
        writes(&bus.take())[0],
        pkt(&[0x12, 0x01, 0x02, 0x06, 0x0a, 0x11, 0x22, 0x33, 0, 0])
    );
    // Spectrum cycle with defaults: normal speed, full brightness, no colour.
    c.set_mode(5, &ModeSettings::default()).unwrap();
    assert_eq!(
        writes(&bus.take())[3],
        pkt(&[0x12, 0x01, 0x05, 0x03, 0x0a, 0, 0, 0, 0, 3])
    );
    // Out-of-range settings are refused before anything is sent.
    let bad = ModeSettings {
        brightness: Some(11),
        colors: vec![RED],
        ..ModeSettings::default()
    };
    assert!(c.set_mode(1, &bad).is_err());
    assert!(c.set_mode(1, &ModeSettings::default()).is_err()); // needs one colour
    assert!(c.set_mode(99, &ModeSettings::default()).is_err());
    assert!(bus.take().is_empty());
    // No wave on single-zone or unknown cards.
    for l in [Layout::Single, Layout::AllZones] {
        assert!(!describe(l).unwrap().modes.iter().any(|m| m.name == "Wave"));
    }
}

#[test]
fn mode_register_writes_are_paced() {
    let bus = Shared::new([0x01, 0x01, 0x01, 0x00]);
    let mut c = Controller::open(Box::new(bus), card_with(Layout::Waterforce)).unwrap();
    let st = ModeSettings {
        colors: vec![RED],
        ..ModeSettings::default()
    };
    let t0 = Instant::now();
    c.set_mode(1, &st).unwrap(); // three packets on 0x12
    assert!(t0.elapsed() >= MODE_REGISTER_GAP * 2);
    // Direct frames on 0x16 are not paced.
    let t1 = Instant::now();
    c.write_frame(&[C1, C2]).unwrap();
    assert!(t1.elapsed() < MODE_REGISTER_GAP);
    // Never more than 9 writes a second on the mode register.
    assert!(MODE_REGISTER_GAP >= Duration::from_millis(1000 / 9 + 1));
}

#[test]
fn description_per_layout() {
    let leds = |l: Layout| -> Vec<(String, usize)> {
        describe(l)
            .unwrap()
            .zones
            .iter()
            .map(|z| (z.name().to_owned(), z.leds().len()))
            .collect()
    };
    assert_eq!(leds(Layout::AllZones), [("All zones".to_owned(), 1)]);
    assert_eq!(leds(Layout::Single), [("Side".to_owned(), 1)]);
    assert_eq!(leds(Layout::Gaming).len(), 4);
    assert_eq!(
        leds(Layout::AorusMaster5080)[0],
        ("Right fan".to_owned(), 8)
    );
    let d = describe(Layout::Gaming).unwrap();
    assert!(d.caps.direct && d.caps.hardware_modes && !d.caps.save_to_flash);
    assert_eq!(d.min_frame_interval, DIRECT_FRAME_INTERVAL);
    for l in Layout::ALL {
        assert_eq!(Layout::from_name(l.name()), Some(l));
        // Every packet points at an existing zone and a hardware zone 0-5.
        for &(hw, ui) in l.packets() {
            assert!(hw <= 5 && ui < l.zones().len());
        }
    }
    assert_eq!(
        LayoutChoice::from_name("none"),
        Some(LayoutChoice::Disabled)
    );
    assert_eq!(LayoutChoice::from_name("bogus"), None);
}

#[test]
fn card_matching() {
    let none = LayoutOverrides::new();
    // The owner's card is in no table: same-generation default.
    let m = match_card(OWNER, &none).unwrap();
    assert_eq!(
        (m.layout, m.source, m.name),
        (Layout::AllZones, LayoutSource::UnknownCard, None)
    );
    // Table rows.
    let gaming = match_card(pci(0x10de, 0x2c05, 0x1458, 0x4181), &none).unwrap();
    assert_eq!(
        (gaming.layout, gaming.source),
        (Layout::Gaming, LayoutSource::Table)
    );
    assert_eq!(gaming.name, Some("GeForce RTX 5070 Ti Gaming OC 16G"));
    let eagle = match_card(pci(0x10de, 0x2c05, 0x1458, 0x4180), &none).unwrap();
    assert_eq!(eagle.layout, Layout::Single);
    // Not Gigabyte, or another generation (legacy protocol): not claimed.
    assert!(match_card(pci(0x10de, 0x2c05, 0x1043, 0x4183), &none).is_none());
    // A Gigabyte card known to have no lighting (WINDFORCE SFF): not claimed, no hint.
    assert!(match_card(pci(0x10de, 0x2c05, 0x1458, 0x4183), &none).is_none());
    assert!(match_card(pci(0x10de, 0x2782, 0x1458, 0x40df), &none).is_none());
    assert!(match_card(pci(0x10de, 0x2b87, 0x1458, 0x4188), &none).is_none());
    // Config wins over the table and the default, `none` drops the card, and it can
    // claim a card outside the generation list.
    let mut o = LayoutOverrides::new();
    o.insert((0x1458, 0x41fe), LayoutChoice::Layout(Layout::Gaming));
    o.insert((0x1458, 0x4181), LayoutChoice::Disabled);
    o.insert((0x1458, 0x4188), LayoutChoice::Layout(Layout::Single));
    let m = match_card(OWNER, &o).unwrap();
    assert_eq!((m.layout, m.source), (Layout::Gaming, LayoutSource::Config));
    assert!(match_card(pci(0x10de, 0x2c05, 0x1458, 0x4181), &o).is_none());
    assert_eq!(
        match_card(pci(0x10de, 0x2b87, 0x1458, 0x4188), &o)
            .unwrap()
            .layout,
        Layout::Single
    );
    // Table rows are unique.
    for (i, a) in CARDS.iter().enumerate() {
        assert!(
            CARDS[i + 1..]
                .iter()
                .all(|b| (a.vendor, a.device, a.subsystem) != (b.vendor, b.device, b.subsystem))
        );
        assert!(GENERATION.contains(&(a.vendor, a.device)));
    }
}

#[test]
fn no_flash_packet_is_ever_built() {
    // Every packet the controller can send starts with 0x10, 0x12 or 0x16; the
    // save-to-flash register 0x13 never appears.
    let (mut c, bus) = open(Layout::Gaming);
    c.write_frame(&[RED; 4]).unwrap();
    for i in 1..c.description().modes.len() {
        let mut s = ModeSettings::default();
        if *c.description().modes[i].params.colors.start() == 1 {
            s.colors = vec![RED];
        }
        c.set_mode(i, &s).unwrap();
    }
    for p in writes(&bus.take()) {
        assert!(matches!(p[0], REG_MODE | REG_COLOR), "{:02x}", p[0]);
    }
    assert_ne!(handshake_packet()[0], 0x13);
}
