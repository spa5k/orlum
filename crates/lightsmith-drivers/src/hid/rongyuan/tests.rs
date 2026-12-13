// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Golden-packet and safety tests for the experimental `rongyuan_keyboard` driver (fake
//! transport only; touches no hardware).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use lightsmith_core::property::ids;
use lightsmith_core::{
    DeviceId, DeviceKind, Direction, ErrorCode, ModeSettings, ParamValue, Result, Rgb,
};

use super::protocol::{
    self, ALLOWED_OPCODES, PAYLOAD_LEN, REASON_IDENTIFY_FAILED, REPORT_ID, WIRE_LEN, cmd,
};
use super::{
    DETECTOR, DEVICES, DISPLAY_NAME, DRIVER, RongyuanConfig, RongyuanDetector, RongyuanDevice,
    VENDOR, VID, lookup_device, parse_vid_pid,
};
use crate::hid::descriptor::ReportDescriptor;
use crate::hid::{HidCandidate, HidInterface};
use crate::transport::{RecordingTransport, Transport, TransportOp};
use crate::{Candidate, Detector, Device, Frame, Stability};

/// Shares a [`RecordingTransport`] between the test and the opened device.
struct Shared(Arc<Mutex<RecordingTransport>>);

impl Transport for Shared {
    fn write(&mut self, data: &[u8]) -> Result<usize> {
        self.0.lock().expect("lock").write(data)
    }
    fn send_feature_report(&mut self, data: &[u8]) -> Result<()> {
        self.0.lock().expect("lock").send_feature_report(data)
    }
    fn get_feature_report(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.0.lock().expect("lock").get_feature_report(buf)
    }
    fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize> {
        self.0.lock().expect("lock").read_timeout(buf, timeout)
    }
}

fn hid_candidate(vid: u16, pid: u16, interfaces: &[(i32, u16, u16)]) -> HidCandidate {
    HidCandidate {
        id: DeviceId::new("hid", vid, pid, "test").expect("id"),
        vid,
        pid,
        manufacturer: Some("Rongyuan".to_owned()),
        product: Some("Gaming Keyboard".to_owned()),
        serial: None,
        instance_id: "TEST".to_owned(),
        location: "port0".to_owned(),
        interfaces: interfaces
            .iter()
            .map(|&(n, page, usage)| HidInterface {
                path: format!("path-{n}-{page:04x}-{usage:04x}"),
                interface_number: n,
                usage_page: page,
                usage,
                input_reports: Vec::new(),
                output_reports: Vec::new(),
            })
            .collect(),
    }
}

/// Build a 65-byte zero-padded wire report (byte 0 = report id `0x00`).
fn wire_report(prefix: &[u8]) -> Vec<u8> {
    let mut buf = vec![0u8; WIRE_LEN];
    buf[..prefix.len()].copy_from_slice(prefix);
    buf
}

fn feature_sends(rec: &Arc<Mutex<RecordingTransport>>) -> Vec<Vec<u8>> {
    rec.lock()
        .expect("lock")
        .ops()
        .iter()
        .filter_map(|op| match op {
            TransportOp::SendFeatureReport(b) => Some(b.clone()),
            _ => None,
        })
        .collect()
}

fn open_fake(
    pid: u16,
    reads: impl IntoIterator<Item = Vec<u8>>,
    config: &RongyuanConfig,
) -> (RongyuanDevice, Arc<Mutex<RecordingTransport>>) {
    let h = hid_candidate(VID, pid, &[(2, 0xFFFF, 0x0002)]);
    let entry = lookup_device(VID, pid).expect("supported pid");
    let rec = Arc::new(Mutex::new(RecordingTransport::with_reads(reads)));
    let dev = RongyuanDevice::open_with_delay(
        Box::new(Shared(rec.clone())),
        &h,
        &entry,
        config,
        Duration::ZERO,
    )
    .expect("open");
    (dev, rec)
}

#[test]
fn passive_matching_and_descriptor_check() {
    assert_eq!(DETECTOR.name(), DRIVER);
    assert_eq!(DETECTOR.stability(), Stability::Experimental);
    assert_eq!(DEVICES.len(), 8);

    // Every listed VID:PID matches only on usage page 0xFFFF usage 2.
    for entry in DEVICES {
        let ok = Candidate::Hid(hid_candidate(
            entry.vid,
            entry.pid,
            &[(0, 0x0001, 0x0006), (2, 0xFFFF, 0x0002)],
        ));
        assert!(
            DETECTOR.matches(&ok),
            "{:04x}:{:04x} should match",
            entry.vid,
            entry.pid
        );
        assert!(DETECTOR.identify(&ok).is_some());

        let boot_only = Candidate::Hid(hid_candidate(entry.vid, entry.pid, &[(0, 0x0001, 0x0006)]));
        assert!(!DETECTOR.matches(&boot_only));

        let usage1_only =
            Candidate::Hid(hid_candidate(entry.vid, entry.pid, &[(1, 0xFFFF, 0x0001)]));
        assert!(!DETECTOR.matches(&usage1_only));
    }

    // Forbidden / boot-keyboard / Sonix / bootloader VID:PIDs never match even on 0xFFFF:2.
    for (vid, pid) in [
        (0x05AC, 0x024F), // Apple Mac-mode id
        (0x25A7, 0x2301), // MonsGeek MG108W/MG75W (01:06 boot-keyboard collection)
        (0x3151, 0x4002), // Akko 3098B (01:06)
        (0x3151, 0x4003), // Older yc300 boards (01:06)
        (0x3151, 0x502A), // RY bootloader
        (0x3141, 0x504A), // USB boot mode 1
        (0x0C45, 0x8006), // Attack Shark X85 Sonix revision
    ] {
        let c = Candidate::Hid(hid_candidate(vid, pid, &[(2, 0xFFFF, 0x0002)]));
        assert!(
            !DETECTOR.matches(&c),
            "forbidden {:04x}:{:04x} must not match",
            vid,
            pid
        );
    }

    // Standard 20-byte Rongyuan interface-2 descriptor: UsagePage 0xFFFF, Usage 0x02, Feature 64 B.
    let valid_desc = ReportDescriptor::parse(&[
        0x06, 0xFF, 0xFF, 0x09, 0x02, 0xA1, 0x01, 0x09, 0x02, 0x15, 0x80, 0x25, 0x7F, 0x95, 0x40,
        0x75, 0x08, 0xB1, 0x02, 0xC0,
    ]);
    assert!(protocol::has_feature_64(&valid_desc));

    // Input-only descriptor (like the 0xFFFF:0x0001 travel stream) must be rejected.
    let input_only = ReportDescriptor::parse(&[
        0x06, 0xFF, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x05, 0x09, 0x01, 0x95, 0x40, 0x75, 0x08,
        0x81, 0x02, 0xC0,
    ]);
    assert!(!protocol::has_feature_64(&input_only));
}

#[test]
fn identify_golden_request_and_reply_parsing() {
    // Hand-calculated 0x8F Bit7 request:
    // wire[0]=0x00 (report id), wire[1]=0x8F, wire[2..8]=0x00, wire[8]=0xFF - 0x8F = 0x70.
    let expected_req = wire_report(&[0x00, 0x8F, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x70]);
    assert_eq!(
        protocol::identify_request().as_slice(),
        expected_req.as_slice()
    );

    // First reply is a stale LEDPARAM echo; second reply is the real 0x8F with model id 0x00000ac1.
    let stale = wire_report(&[0x00, 0x87, 0x01, 0x04, 0x04, 0x08, 0xFF, 0x00, 0x00]);
    let reply = wire_report(&[0x00, 0x8F, 0xC1, 0x0A, 0x00, 0x00, 0x06, 0x00, 0x08, 0x01]);
    let (dev, rec) = open_fake(0x4015, [stale, reply], &RongyuanConfig::default());

    assert_eq!(feature_sends(&rec), vec![expected_req]);
    assert_eq!(dev.info().kind, DeviceKind::Keyboard);
    assert_eq!(dev.info().vendor, VENDOR);
    assert_eq!(dev.info().name, DISPLAY_NAME);
    assert_eq!(dev.info().model.as_deref(), Some("model 0x00000ac1"));
    assert!(!dev.info().caps.direct);
    assert!(dev.info().caps.hardware_modes);
    assert!(!dev.info().caps.save_to_flash);

    // 64-byte raw reply (without leading report id 0) also parses cleanly.
    let mut raw64 = [0u8; PAYLOAD_LEN];
    raw64[..5].copy_from_slice(&[0x8F, 0x85, 0x0B, 0x00, 0x00]);
    assert_eq!(protocol::parse_identify_reply(&raw64), Some(0x0000_0B85));
}

#[test]
fn identify_failure_sends_nothing_further() {
    let expected_req = wire_report(&[0x00, 0x8F, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x70]);
    let h = hid_candidate(VID, 0x4015, &[(2, 0xFFFF, 0x0002)]);
    let entry = lookup_device(VID, 0x4015).expect("entry");
    let cfg = RongyuanConfig::default();

    // Case 1: replies never echo 0x8F.
    let bad_replies = vec![
        wire_report(&[0x00, 0x87, 0x01, 0x02, 0x03, 0x04]),
        wire_report(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
        wire_report(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]),
        wire_report(&[0x00, 0x8F, 0xFF, 0xFF, 0xFF, 0xFF]), // u32::MAX rejected
    ];
    let rec = Arc::new(Mutex::new(RecordingTransport::with_reads(bad_replies)));
    let err = RongyuanDevice::open_with_delay(
        Box::new(Shared(rec.clone())),
        &h,
        &entry,
        &cfg,
        Duration::ZERO,
    )
    .err()
    .expect("must fail");
    assert_eq!(err.code(), ErrorCode::Unsupported);
    assert_eq!(err.reason(), Some(REASON_IDENTIFY_FAILED));
    assert_eq!(
        feature_sends(&rec),
        vec![expected_req.clone()],
        "must send only the single 0x8F identify probe"
    );

    // Case 2: transport read error (no replies scripted).
    let rec = Arc::new(Mutex::new(RecordingTransport::new()));
    let err = RongyuanDevice::open_with_delay(
        Box::new(Shared(rec.clone())),
        &h,
        &entry,
        &cfg,
        Duration::ZERO,
    )
    .err()
    .expect("must fail");
    assert_eq!(err.code(), ErrorCode::Unsupported);
    assert_eq!(err.reason(), Some(REASON_IDENTIFY_FAILED));
    assert_eq!(feature_sends(&rec), vec![expected_req]);

    // Case 3: verbatim echo and ADX refusal echo are rejected.
    assert_eq!(
        protocol::parse_identify_reply(&wire_report(&[
            0x00, 0x8F, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x70
        ])),
        None
    );
    assert_eq!(
        protocol::parse_identify_reply(&wire_report(&[
            0x00, 0x8F, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x00, 0x70
        ])),
        None
    );
}

#[test]
fn golden_ledparam_frames_across_representative_modes() {
    // Confirm mode 0x0D (User Picture) is not in MODES, and no music mode (>= 0x11) exists.
    assert!(
        protocol::MODES
            .iter()
            .all(|m| m.wire_id != 0x0D && m.wire_id <= 0x10)
    );

    let id_reply = wire_report(&[0x00, 0x8F, 0x12, 0x04, 0x00, 0x00]);
    let (mut yc_dev, yc_rec) = open_fake(0x4015, [id_reply.clone()], &RongyuanConfig::default());
    yc_rec.lock().expect("lock").clear();

    let set_by_name = |dev: &mut RongyuanDevice, name: &str, settings: ModeSettings| {
        let (idx, _) = dev.info().mode_by_name(name).expect("mode");
        dev.set_mode(idx, &settings).expect("set_mode");
    };

    // 1. Off (mode 0x00): wire_speed = 5 - 0 = 5, brightness 0, flags 0x07, RGB 0,0,0 -> sum=0x13, ck8=0xEC.
    set_by_name(&mut yc_dev, "Off", ModeSettings::default());
    // 2. Static (mode 0x01): red #FF0000, brightness 4, wire_speed 5, flags 0x07 -> sum=0x117, ck8=0xE8.
    set_by_name(
        &mut yc_dev,
        "Static",
        ModeSettings {
            brightness: Some(4),
            colors: vec![Rgb { r: 255, g: 0, b: 0 }],
            ..ModeSettings::default()
        },
    );
    // 3. Breathing (mode 0x02): #00FF80, speed 3 (wire 5-3=2), brightness 4, flags 0x07 -> sum=0x195, ck8=0x6A.
    set_by_name(
        &mut yc_dev,
        "Breathing",
        ModeSettings {
            speed: Some(3),
            brightness: Some(4),
            colors: vec![Rgb {
                r: 0,
                g: 255,
                b: 128,
            }],
            direction: None,
        },
    );
    // 4. Spectrum (mode 0x03): rainbow (0x08), speed 4 (wire 5-4=1), brightness 2 -> sum=0x15, ck8=0xEA.
    set_by_name(
        &mut yc_dev,
        "Spectrum",
        ModeSettings {
            speed: Some(4),
            brightness: Some(2),
            ..ModeSettings::default()
        },
    );
    // 5. Wave (mode 0x04): fixed #0000FF, Left (0x10|0x07=0x17), speed 1 (wire 5-1=4), brightness 3 -> sum=0x128, ck8=0xD7.
    set_by_name(
        &mut yc_dev,
        "Wave",
        ModeSettings {
            speed: Some(1),
            brightness: Some(3),
            colors: vec![Rgb { r: 0, g: 0, b: 255 }],
            direction: Some(Direction::Left),
        },
    );
    // 6. Reactive (mode 0x08): fixed #FF8000, speed 2 (wire 5-2=3), brightness 4, flags 0x07 -> sum=0x19C, ck8=0x63.
    set_by_name(
        &mut yc_dev,
        "Reactive",
        ModeSettings {
            speed: Some(2),
            brightness: Some(4),
            colors: vec![Rgb {
                r: 255,
                g: 128,
                b: 0,
            }],
            direction: None,
        },
    );
    // 7. Laser (mode 0x0E): fixed #00FF00, speed 0 (wire 5-0=5), brightness 4, flags 0x07 -> sum=0x124, ck8=0xDB.
    set_by_name(
        &mut yc_dev,
        "Laser",
        ModeSettings {
            speed: Some(0),
            brightness: Some(4),
            colors: vec![Rgb { r: 0, g: 255, b: 0 }],
            direction: None,
        },
    );

    assert_eq!(
        feature_sends(&yc_rec),
        vec![
            wire_report(&[0x00, 0x07, 0x00, 0x05, 0x00, 0x07, 0x00, 0x00, 0x00, 0xEC]),
            wire_report(&[0x00, 0x07, 0x01, 0x05, 0x04, 0x07, 0xFF, 0x00, 0x00, 0xE8]),
            wire_report(&[0x00, 0x07, 0x02, 0x02, 0x04, 0x07, 0x00, 0xFF, 0x80, 0x6A]),
            wire_report(&[0x00, 0x07, 0x03, 0x01, 0x02, 0x08, 0x00, 0x00, 0x00, 0xEA]),
            wire_report(&[0x00, 0x07, 0x04, 0x04, 0x03, 0x17, 0x00, 0x00, 0xFF, 0xD7]),
            wire_report(&[0x00, 0x07, 0x08, 0x03, 0x04, 0x07, 0xFF, 0x80, 0x00, 0x63]),
            wire_report(&[0x00, 0x07, 0x0E, 0x05, 0x04, 0x07, 0x00, 0xFF, 0x00, 0xDB]),
        ]
    );

    // Gen2 speed inversion (max_speed = 4): Wave rainbow Up (0x30|0x08=0x38), speed 4 -> wire 0, brightness 4 -> sum=0x47, ck8=0xB8.
    let (mut gen2_dev, gen2_rec) = open_fake(0x5030, [id_reply], &RongyuanConfig::default());
    gen2_rec.lock().expect("lock").clear();
    set_by_name(
        &mut gen2_dev,
        "Wave",
        ModeSettings {
            speed: Some(4),
            brightness: Some(4),
            colors: Vec::new(),
            direction: Some(Direction::Up),
        },
    );
    assert_eq!(
        feature_sends(&gen2_rec),
        vec![wire_report(&[
            0x00, 0x07, 0x04, 0x00, 0x04, 0x38, 0x00, 0x00, 0x00, 0xB8
        ])]
    );

    // Direct frames and save_to_flash are unsupported and send nothing.
    gen2_rec.lock().expect("lock").clear();
    assert_eq!(
        gen2_dev
            .write_frame(Frame::Rgb(&[Rgb::WHITE]))
            .expect_err("no direct")
            .code(),
        ErrorCode::Unsupported
    );
    assert_eq!(
        gen2_dev.save_to_flash().expect_err("no save").code(),
        ErrorCode::Unsupported
    );
    assert!(feature_sends(&gen2_rec).is_empty());
}

#[test]
fn swapped_color_flag_config_swaps_fixed_and_rainbow() {
    let mut cfg = RongyuanConfig::default();
    cfg.swap_color_flag
        .insert(parse_vid_pid("3151:4015").expect("vid:pid"));
    cfg.swap_color_flag
        .insert(parse_vid_pid("3151:502D").expect("vid:pid"));

    let det = RongyuanDetector::with_config(cfg.clone());
    assert!(det.config().swaps_color_flag(0x3151, 0x4015));
    assert!(det.config().swaps_color_flag(0x3151, 0x502D));
    assert!(!det.config().swaps_color_flag(0x3151, 0x5030));

    let id_reply = wire_report(&[0x00, 0x8F, 0x55, 0x02, 0x00, 0x00]);

    // Swapped yc500 Static #112233 brightness 3: fixed flag becomes 0x08 -> sum=0x7E, ck8=0x81.
    let (mut yc_dev, yc_rec) = open_fake(0x4015, [id_reply.clone()], &cfg);
    yc_rec.lock().expect("lock").clear();
    let (idx, _) = yc_dev.info().mode_by_name("Static").expect("Static");
    yc_dev
        .set_mode(
            idx,
            &ModeSettings {
                brightness: Some(3),
                colors: vec![Rgb {
                    r: 0x11,
                    g: 0x22,
                    b: 0x33,
                }],
                ..ModeSettings::default()
            },
        )
        .expect("static");
    assert_eq!(
        feature_sends(&yc_rec),
        vec![wire_report(&[
            0x00, 0x07, 0x01, 0x05, 0x03, 0x08, 0x11, 0x22, 0x33, 0x81
        ])]
    );

    // Swapped gen2 Wave rainbow Down (0x20|0x07=0x27), speed 2 (wire 4-2=2), brightness 4 -> sum=0x38, ck8=0xC7.
    let (mut gen2_dev, gen2_rec) = open_fake(0x502D, [id_reply], &cfg);
    gen2_rec.lock().expect("lock").clear();
    let (idx, _) = gen2_dev.info().mode_by_name("Wave").expect("Wave");
    gen2_dev
        .set_mode(
            idx,
            &ModeSettings {
                speed: Some(2),
                brightness: Some(4),
                colors: Vec::new(),
                direction: Some(Direction::Down),
            },
        )
        .expect("wave");
    assert_eq!(
        feature_sends(&gen2_rec),
        vec![wire_report(&[
            0x00, 0x07, 0x04, 0x02, 0x04, 0x27, 0x00, 0x00, 0x00, 0xC7
        ])]
    );
}

#[test]
fn opcode_allow_list_refuses_everything_else() {
    let mut t = RecordingTransport::new();
    for opcode in 0u8..=u8::MAX {
        let report = wire_report(&[REPORT_ID, opcode]);
        let res = protocol::send_feature(&mut t, &report);
        if ALLOWED_OPCODES.contains(&opcode) {
            assert!(res.is_ok(), "allowed opcode 0x{opcode:02X} should pass");
        } else {
            assert!(
                res.is_err(),
                "disallowed opcode 0x{opcode:02X} must be refused"
            );
        }
    }
    // Only the three allowed opcodes ever reached the transport.
    let sent_opcodes: Vec<u8> = t
        .ops()
        .iter()
        .map(|op| match op {
            TransportOp::SendFeatureReport(b) => b[1],
            other => panic!("unexpected op {other:?}"),
        })
        .collect();
    assert_eq!(sent_opcodes.len(), ALLOWED_OPCODES.len());
    for op in &sent_opcodes {
        assert!(ALLOWED_OPCODES.contains(op));
    }

    // Explicit sanity check: dangerous opcodes are never in ALLOWED_OPCODES.
    for dangerous in [
        0x01u8, // gen2 reset
        0x02,   // yc500 reset
        0x09,   // keymatrix / kboption
        0x0A,   // legacy reset / gen2 keymatrix
        0x0B,   // gen2 macro
        0x0C,   // USERPIC
        0x10,   // Fn write
        0x13,   // single key write
        0x15,   // Fn single write
        0x16,   // yc500 macro
        0x1C,   // magnetism min cal
        0x1E,   // magnetism max cal
        0x1F,   // magnetism cal
        0x2C,   // display flash erase
        0x30,   // OLED bootloader
        0x31,   // OLED boot start
        0x65,   // magnetism bulk write
        0x7F,   // USB bootloader entry
        0xAC,   // flash chip erase
        0xF6,   // dongle route / Epomaker wrapper
        0xF8,   // RF pairing
    ] {
        assert!(!ALLOWED_OPCODES.contains(&dangerous));
    }

    // Wrong report length or non-zero report id is also refused with zero writes.
    let mut t2 = RecordingTransport::new();
    assert!(protocol::send_feature(&mut t2, &[0x00, cmd::IDENTIFY]).is_err());
    let mut bad_id = wire_report(&[0x01, cmd::IDENTIFY]);
    bad_id[0] = 0x01;
    assert!(protocol::send_feature(&mut t2, &bad_id).is_err());
    assert!(t2.ops().is_empty());
}

#[test]
fn battery_read_validation_and_generation_gating() {
    // Hand-calculated 0x82 Bit7 request: wire[1]=0x82, wire[8]=0xFF - 0x82 = 0x7D.
    let expected_req = wire_report(&[0x00, 0x82, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7D]);
    assert_eq!(
        protocol::battery_request().as_slice(),
        expected_req.as_slice()
    );

    // yc500 PID (3151:4015) does not declare battery properties and sends no 0x82.
    let id_reply = wire_report(&[0x00, 0x8F, 0x34, 0x01, 0x00, 0x00]);
    let (mut yc_dev, yc_rec) = open_fake(0x4015, [id_reply.clone()], &RongyuanConfig::default());
    assert!(yc_dev.properties().is_empty());
    assert_eq!(yc_dev.property_poll_interval(), None);
    yc_rec.lock().expect("lock").clear();
    assert!(
        yc_dev
            .read_properties(&[ids::BATTERY_LEVEL, ids::BATTERY_CHARGING])
            .expect("read")
            .is_empty()
    );
    assert!(feature_sends(&yc_rec).is_empty());

    // gen2 wireless-capable PID (3151:5030) exposes battery.level and battery.charging.
    let (mut gen2_dev, gen2_rec) = open_fake(0x5030, [id_reply], &RongyuanConfig::default());
    let prop_ids: Vec<&str> = gen2_dev
        .info()
        .properties
        .iter()
        .map(|p| p.id.as_str())
        .collect();
    assert_eq!(prop_ids, [ids::BATTERY_LEVEL, ids::BATTERY_CHARGING]);
    assert!(gen2_dev.property_poll_interval().is_some());

    // Charging at 85% (state 1).
    {
        let mut t = gen2_rec.lock().expect("lock");
        t.clear();
        t.push_read(wire_report(&[0x00, 0x82, 85, 1, 0]));
    }
    let vals = gen2_dev
        .read_properties(&[ids::BATTERY_LEVEL, ids::BATTERY_CHARGING])
        .expect("read");
    assert_eq!(
        vals,
        vec![
            (ids::BATTERY_LEVEL.to_owned(), ParamValue::Number(85.0)),
            (ids::BATTERY_CHARGING.to_owned(), ParamValue::Bool(true)),
        ]
    );
    assert_eq!(feature_sends(&gen2_rec), vec![expected_req]);

    // Full (state 2 -> charging = false) and discharging (state 0 -> charging = false).
    assert_eq!(
        protocol::parse_battery_reply(&wire_report(&[0x00, 0x82, 100, 2, 0])),
        Some(protocol::BatteryReading {
            percent: 100,
            charging: false,
        })
    );
    assert_eq!(
        protocol::parse_battery_reply(&wire_report(&[0x00, 0x82, 42, 0, 1])),
        Some(protocol::BatteryReading {
            percent: 42,
            charging: false,
        })
    );

    // Invalid replies: percent > 100, unknown state 3, wrong opcode, verbatim request echo.
    for bad in [
        wire_report(&[0x00, 0x82, 101, 0, 0]),
        wire_report(&[0x00, 0x82, 50, 3, 0]),
        wire_report(&[0x00, 0x87, 50, 1, 0]),
        wire_report(&[0x00, 0x82, 0, 0, 0, 0, 0, 0, 0x7D]),
    ] {
        assert_eq!(protocol::parse_battery_reply(&bad), None);
    }

    // Invalid reply on the wire reports properties as unavailable (empty result, not error).
    {
        let mut t = gen2_rec.lock().expect("lock");
        for _ in 0..protocol::REPLY_RETRIES {
            t.push_read(wire_report(&[0x00, 0x82, 120, 9, 0]));
        }
    }
    assert!(
        gen2_dev
            .read_properties(&[ids::BATTERY_LEVEL, ids::BATTERY_CHARGING])
            .expect("unavailable, not error")
            .is_empty()
    );
}

#[test]
fn shared_table_ids_get_conservative_settings_and_no_bootloader_id_is_listed() {
    let e = lookup_device(0x342D, 0xE3D7).expect("shared table id");
    assert_eq!(e.max_speed, 4);
    assert!(!e.has_gen2_battery);
    for boot in [
        (0x3141, 0x504A),
        (0x3141, 0x404A),
        (0x3151, 0x502A),
        (0x046A, 0x012E),
        (0x046A, 0x0130),
        (0x05AC, 0x024F),
    ] {
        assert!(lookup_device(boot.0, boot.1).is_none(), "{boot:04x?}");
    }
}
