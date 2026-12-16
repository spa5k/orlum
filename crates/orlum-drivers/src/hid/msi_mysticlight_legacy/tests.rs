// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Golden packet tests (on `RecordingTransport`) and the "verified path unchanged" test.
//! Expected bytes are written out from the protocol notes' offset table, not computed by the
//! driver's own record mapping.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use orlum_core::{DeviceId, ErrorCode, Result, Rgb};

use super::boards::{self, BOARDS_162, BOARDS_185};
use super::device::{self, DeviceMeta, FW_REPORT_LEN, LegacyDevice};
use super::protocol::{Board, Layout, Report};
use super::*;
use crate::hid::{HID_DETECTORS, HidCandidate, HidInterface};
use crate::transport::{RecordingTransport, Transport, TransportOp};
use crate::{Bus, Claim, Detector, Device, DriverGate, Frame, find_claim};

#[derive(Clone, Default)]
struct Shared(Arc<Mutex<RecordingTransport>>);

impl Shared {
    fn new(reads: Vec<Vec<u8>>) -> Self {
        Self(Arc::new(Mutex::new(RecordingTransport::with_reads(reads))))
    }
    fn push_read(&self, r: Vec<u8>) {
        self.0.lock().expect("lock").push_read(r);
    }
    fn take_ops(&self) -> Vec<TransportOp> {
        self.0.lock().expect("lock").take_ops()
    }
}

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

fn candidate(vid: u16, pid: u16, interfaces: &[(u16, u16)]) -> Candidate {
    Candidate::Hid(HidCandidate {
        id: DeviceId::new("hid", vid, pid, "test").expect("id"),
        vid,
        pid,
        manufacturer: None,
        product: None,
        serial: None,
        instance_id: "TEST".to_owned(),
        location: "test".to_owned(),
        interfaces: interfaces
            .iter()
            .map(|(page, usage)| HidInterface {
                path: format!("path-{page}-{usage}"),
                interface_number: 0,
                usage_page: *page,
                usage: *usage,
                input_reports: Vec::new(),
                output_reports: Vec::new(),
            })
            .collect(),
    })
}

fn meta(pid: u16) -> DeviceMeta {
    DeviceMeta {
        id: DeviceId::new("hid", boards::VID, pid, "test").expect("id"),
        name: "MSI Mystic Light (test)".into(),
        location: "HID: test".into(),
        serial: None,
        model: None,
    }
}

fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

/// A report as the controller might return it: every zone byte `0x11`, the onboard master's
/// flags byte with every sync bit set, save byte 1.
fn read_back(len: usize, master: usize) -> Vec<u8> {
    let mut r = vec![0x11u8; len];
    r[0] = 0x52;
    r[master + 8] = 0xBF;
    r[len - 1] = 1;
    r
}

/// Write a static-colour record by hand: mode 1, colour, 0x28, colour 2, flags, padding.
fn put(buf: &mut [u8], at: usize, c: (u8, u8, u8), flags: u8) {
    buf[at..at + 9].copy_from_slice(&[1, c.0, c.1, c.2, 0x28, c.0, c.1, c.2, flags]);
}

fn sends(ops: &[TransportOp]) -> Vec<Vec<u8>> {
    ops.iter()
        .filter_map(|op| match op {
            TransportOp::SendFeatureReport(b) => Some(b.clone()),
            _ => None,
        })
        .collect()
}

fn open(pid: u16, layout: Layout, reads: Vec<Vec<u8>>) -> (LegacyDevice, Shared) {
    let t = Shared::new(reads);
    let dev = device::open(meta(pid), Box::new(t.clone()), layout, pid).expect("open");
    (dev, t)
}

#[test]
fn detector_claims_registered_pids_and_only_the_legacy_common_collection() {
    assert_eq!(DETECTOR.name(), "msi_mysticlight_legacy");
    assert_eq!(DETECTOR.stability(), Stability::Experimental);
    assert_eq!(boards::PIDS.len(), 109, "upstream registers 109 board PIDs");
    let legacy = (0x0001, 0x00);
    assert!(DETECTOR.matches(&candidate(0x1462, 0x7C56, &[legacy])));
    assert!(DETECTOR.matches(&candidate(0x1462, 0xB926, &[legacy])));
    assert!(!DETECTOR.matches(&candidate(0x1462, 0x7C56, &[(0xFF00, 0x01)])));
    // Upstream's untested PIDs (bricking risk) and unknown PIDs are not claimed.
    assert!(!DETECTOR.matches(&candidate(0x1462, 0x7B10, &[legacy])));
    assert!(!DETECTOR.matches(&candidate(0x1462, 0x3FA4, &[legacy])));
    assert!(DETECTOR.matches(&candidate(0x0DB0, 0x0076, &[legacy])));
    assert!(!DETECTOR.matches(&candidate(0x0DB0, 0x0076, &[(0xFF00, 0x01)])));
    assert!(!DETECTOR.matches(&candidate(0x0DB0, 0x0076, &[(0xFF00, 0x01), legacy])));
}

struct GateBus {
    table: &'static [&'static dyn Detector],
    gate: DriverGate,
}

impl Bus for GateBus {
    fn name(&self) -> &'static str {
        "hid"
    }
    fn scan(&self) -> Result<Vec<Candidate>> {
        Ok(Vec::new())
    }
    fn detectors(&self) -> &'static [&'static dyn Detector] {
        self.table
    }
    fn gate(&self) -> &DriverGate {
        &self.gate
    }
}

fn claim(table: &'static [&'static dyn Detector], gate: &DriverGate, c: &Candidate) -> String {
    let bus = GateBus {
        table,
        gate: gate.clone(),
    };
    match find_claim(&bus, c) {
        Some(Claim::Open(d)) => format!("open:{}", d.name()),
        Some(Claim::Gated(d)) => format!("gated:{}", d.name()),
        None => "none".to_owned(),
    }
}

#[test]
fn verified_path_unchanged_while_legacy_driver_is_off() {
    let full: &'static [&'static dyn Detector] = *HID_DETECTORS;
    let without: Vec<&'static dyn Detector> = full
        .iter()
        .copied()
        .filter(|d| d.name() != DRIVER)
        .collect();
    let without: &'static [&'static dyn Detector] = Box::leak(without.into_boxed_slice());
    assert_eq!(full.len(), without.len() + 1);
    let legacy_at = full
        .iter()
        .position(|d| d.name() == DRIVER)
        .expect("registered");
    let verified_at = full
        .iter()
        .position(|d| d.name() == "msi_mysticlight")
        .expect("verified");
    assert!(legacy_at < verified_at);

    let off = DriverGate::default();
    // Every 0db0:0076 shape: the owner's X870 board (0xFF00/0x01 only), a legacy board, both
    // collections, and a device with neither.
    let common = [
        candidate(0x0DB0, 0x0076, &[(0xFF00, 0x01)]),
        candidate(0x0DB0, 0x0076, &[(0x0001, 0x00)]),
        candidate(0x0DB0, 0x0076, &[(0xFF00, 0x01), (0x0001, 0x00)]),
        candidate(0x0DB0, 0x0076, &[(0x000C, 0x01)]),
    ];
    for c in &common {
        assert_eq!(claim(full, &off, c), claim(without, &off, c));
    }
    assert_eq!(claim(full, &off, &common[0]), "open:msi_mysticlight");
    assert_eq!(claim(full, &off, &common[1]), "open:msi_mysticlight");
    // A 1462 board was claimed by nothing before; now it is listed as switched off.
    let board = candidate(0x1462, 0x7C56, &[(0x0001, 0x00)]);
    assert_eq!(claim(without, &off, &board), "none");
    assert_eq!(claim(full, &off, &board), "gated:msi_mysticlight_legacy");

    // Switched on (by name or with every experimental driver), the X870 collection still
    // goes to the verified driver.
    let by_name = DriverGate {
        enable: std::iter::once(DRIVER.to_owned()).collect(),
        ..DriverGate::default()
    };
    for on in [by_name, DriverGate::allow_all()] {
        assert_eq!(claim(full, &on, &common[0]), "open:msi_mysticlight");
        assert_eq!(claim(full, &on, &common[2]), "open:msi_mysticlight");
        assert_eq!(claim(full, &on, &common[1]), "open:msi_mysticlight_legacy");
        assert_eq!(claim(full, &on, &board), "open:msi_mysticlight_legacy");
    }
}

#[test]
fn board_tables_write_distinct_records_inside_the_report() {
    let mut boards: Vec<Board> = vec![boards::board(
        Layout::L112,
        boards::board_row(Layout::L112, 0x7C02),
    )];
    for (layout, table) in [(Layout::L162, BOARDS_162), (Layout::L185, BOARDS_185)] {
        boards.extend(table.iter().map(|r| boards::board(layout, *r)));
        // Defaults (unknown board), below and above the 185 mixed-mode threshold.
        boards.push(boards::board(layout, boards::board_row(layout, 0x0001)));
        boards.push(boards::board(layout, boards::board_row(layout, 0xFFFF)));
    }
    assert_eq!(BOARDS_162.len(), 8);
    assert_eq!(BOARDS_185.len(), 97);
    for b in &boards {
        let mut recs = b.records();
        let n = recs.len();
        recs.sort_unstable();
        recs.dedup();
        assert_eq!(recs.len(), n, "board 0x{:04x} writes a record twice", b.id);
        for r in recs {
            assert!(
                r >= 1 && r + 10 <= b.layout.save_offset(),
                "record {r} of 0x{:04x}",
                b.id
            );
        }
        assert!(b.onboard_leds < b.layout.onboard_slots());
    }
}

#[test]
fn golden_112() {
    let read = read_back(112, 41);
    let (mut dev, t) = open(0x7C02, Layout::L112, vec![read.clone()]);
    assert_eq!(
        t.take_ops(),
        vec![TransportOp::GetFeatureReport {
            report_id: 0x52,
            response: read.clone()
        }]
    );
    let names: Vec<&str> = dev
        .info()
        .zones
        .iter()
        .map(orlum_core::Zone::name)
        .collect();
    assert_eq!(names, ["JRGB 1", "JRAINBOW 1", "JCORSAIR", "Onboard"]);
    assert_eq!(dev.info().zones[3].leds().len(), 6);

    let mut frame = vec![rgb(1, 2, 3), rgb(4, 5, 6), rgb(7, 8, 9)];
    frame.extend((0..6).map(|k| rgb(0x10 + k, 0x20 + k, 0x30 + k)));
    dev.write_frame(Frame::Rgb(&frame)).expect("frame");

    let mut want = read;
    put(&mut want, 1, (1, 2, 3), 0x91); // JRGB 1
    put(&mut want, 11, (4, 5, 6), 0x91); // JRAINBOW 1
    put(&mut want, 21, (7, 8, 9), 0x91); // JCORSAIR
    // OUTERLL120 @31 untouched. Onboard master @41 mirrors LED 0, all sync bits cleared.
    put(&mut want, 41, (0x10, 0x20, 0x30), 0x80);
    for k in 0..6u8 {
        put(
            &mut want,
            51 + 10 * usize::from(k),
            (0x10 + k, 0x20 + k, 0x30 + k),
            0x91,
        );
    }
    want[111] = 0;
    assert_eq!(sends(&t.take_ops()), vec![want]);

    // Same frame again: nothing sent. Close: nothing sent.
    dev.write_frame(Frame::Rgb(&frame)).expect("frame");
    dev.close().expect("close");
    assert!(t.take_ops().is_empty());
    assert!(dev.save_to_flash().is_err());
}

#[test]
fn golden_162_with_jrainbow2_on_onboard_slot_10() {
    // MPG Z390M GAMING EDGE AC: JRGB 1, JRGB 2, JRAINBOW 1, JRAINBOW 2, 6 onboard LEDs.
    let mut read = read_back(162, 41);
    read.push(0xEE); // one byte more than the report, as some hidapi backends return
    let (mut dev, t) = open(0x7B50, Layout::L162, vec![read.clone()]);
    t.take_ops();
    let names: Vec<&str> = dev
        .info()
        .zones
        .iter()
        .map(orlum_core::Zone::name)
        .collect();
    assert_eq!(
        names,
        ["JRGB 1", "JRGB 2", "JRAINBOW 1", "JRAINBOW 2", "Onboard"]
    );

    let mut frame = vec![rgb(1, 1, 1), rgb(2, 2, 2), rgb(3, 3, 3), rgb(4, 4, 4)];
    frame.extend((0..6).map(|k| rgb(0x40 + k, 0, 0)));
    dev.write_frame(Frame::Rgb(&frame)).expect("frame");

    let mut want = read[..162].to_vec();
    put(&mut want, 1, (1, 1, 1), 0x91);
    put(&mut want, 151, (2, 2, 2), 0x91);
    put(&mut want, 11, (3, 3, 3), 0x91);
    put(&mut want, 141, (4, 4, 4), 0x91);
    put(&mut want, 41, (0x40, 0, 0), 0x80);
    for k in 0..6u8 {
        put(&mut want, 51 + 10 * usize::from(k), (0x40 + k, 0, 0), 0x91);
    }
    want[161] = 0;
    assert_eq!(sends(&t.take_ops()), vec![want]);
}

#[test]
fn golden_185_firmware_check_and_double_send() {
    // MPG B550 GAMING PLUS: minimum firmware 6; JRGB 1, JRAINBOW 1, JRAINBOW 2, 6 onboard.
    let read = read_back(185, 74);
    let mut fw = vec![0u8; FW_REPORT_LEN];
    fw[0] = 0x01;
    fw[1] = 0xB0;
    fw[2] = 0x06;
    let (mut dev, t) = open(0x7C56, Layout::L185, vec![fw.clone(), read.clone()]);
    let mut req = vec![0xCCu8; 64];
    req[0] = 0x01;
    req[1] = 0xB0;
    let ops = t.take_ops();
    assert_eq!(ops[0], TransportOp::Write(req));
    assert!(matches!(&ops[1], TransportOp::ReadTimeout { response, .. } if response == &fw));
    assert!(matches!(
        &ops[2],
        TransportOp::GetFeatureReport {
            report_id: 0x52,
            ..
        }
    ));
    assert_eq!(ops.len(), 3);
    assert_eq!(dev.info().firmware_version.as_deref(), Some("0.6"));
    assert_eq!(dev.info().zones.last().map(|z| z.leds().len()), Some(1));

    // The controller state changed since open (another program): it is sent back first.
    let mut current = read.clone();
    current[2] = 0x77;
    t.push_read(current.clone());
    let frame = [
        rgb(1, 2, 3),
        rgb(4, 5, 6),
        rgb(7, 8, 9),
        rgb(0xA0, 0xB0, 0xC0),
    ];
    dev.write_frame(Frame::Rgb(&frame)).expect("frame");

    let mut old = current;
    old[184] = 0;
    let mut want = read;
    put(&mut want, 1, (1, 2, 3), 0x91); // JRGB 1
    put(&mut want, 31, (4, 5, 6), 0x91); // JRAINBOW 1 (byte 41, the LED count, kept)
    put(&mut want, 42, (7, 8, 9), 0x91); // JRAINBOW 2 (byte 52 kept)
    // Onboard master @74: one colour, header sync bits cleared, onboard sync bit kept.
    put(&mut want, 74, (0xA0, 0xB0, 0xC0), 0x81);
    for slot in 1..=6 {
        put(&mut want, 74 + 10 * slot, (0xA0, 0xB0, 0xC0), 0x91);
    }
    want[184] = 0;
    let ops = t.take_ops();
    assert!(matches!(
        &ops[0],
        TransportOp::GetFeatureReport {
            report_id: 0x52,
            ..
        }
    ));
    assert_eq!(sends(&ops), vec![old, want]);
}

#[test]
fn firmware_below_minimum_is_refused_without_writes() {
    let mut fw = vec![0u8; FW_REPORT_LEN];
    fw[2] = 0x05;
    let t = Shared::new(vec![fw]);
    let err = device::open(meta(0x7C56), Box::new(t.clone()), Layout::L185, 0x7C56)
        .err()
        .expect("refused");
    assert_eq!(err.code(), ErrorCode::Unsupported);
    let ops = t.take_ops();
    assert_eq!(ops.len(), 2, "only the version query: {ops:?}");
    assert!(sends(&ops).is_empty());
}

#[test]
fn golden_185_mixed_mode_without_onboard_leds() {
    // MAG B660M TOMAHAWK WIFI DDR4 (0x7D41 >= 0x7D03): JRGB 2 lives in onboard slot 6 (@134);
    // with no onboard zone the master mirrors the last JRGB zone and syncs the onboard LEDs.
    let read = read_back(185, 74);
    let (mut dev, t) = open(0x7D41, Layout::L185, vec![read.clone()]);
    t.take_ops();
    let frame = [rgb(1, 0, 0), rgb(2, 0, 0), rgb(3, 0, 0), rgb(4, 0, 0)];
    t.push_read(read.clone());
    dev.write_frame(Frame::Rgb(&frame)).expect("frame");
    let mut want = read;
    put(&mut want, 1, (1, 0, 0), 0x91);
    put(&mut want, 134, (2, 0, 0), 0x91);
    put(&mut want, 31, (3, 0, 0), 0x91);
    put(&mut want, 42, (4, 0, 0), 0x91);
    put(&mut want, 74, (2, 0, 0), 0x81);
    want[184] = 0;
    assert_eq!(sends(&t.take_ops())[1], want);
}

#[test]
fn golden_185_jcorsair_and_jrainbow3_records() {
    let read = Report::parse(Layout::L185, &read_back(185, 74)).expect("parse");
    // TRX40-A PRO: JRGB 1, JRAINBOW 1, JRAINBOW 2, JCORSAIR. The JCORSAIR record (@53) keeps
    // its Corsair quantity and padding bytes (58..=60, 62, 63).
    let corsair = boards::board(Layout::L185, boards::board_row(Layout::L185, 0x7C60));
    let c = rgb(9, 8, 7);
    let out = read.with_colors(&corsair, &[c, c, c, c]).expect("frame");
    let b = out.bytes();
    assert_eq!(
        &b[53..64],
        &[1, 9, 8, 7, 0x28, 0x11, 0x11, 0x11, 0x91, 0x11, 0x11]
    );
    // MAG Z690 TOMAHAWK WIFI DDR4: JRAINBOW 3 shares @53 and gets byte 62 = 4.
    let r3 = boards::board(Layout::L185, boards::board_row(Layout::L185, 0x7D32));
    let out = read.with_colors(&r3, &[c, c, c, c]).expect("frame");
    let b = out.bytes();
    assert_eq!(&b[53..64], &[1, 9, 8, 7, 0x28, 9, 8, 7, 0x91, 4, 0x11]);
    assert_eq!(b[184], 0);
}

#[test]
fn wrong_report_length_is_refused_without_writes() {
    let t = Shared::new(vec![read_back(162, 41)]);
    let err = device::open(meta(0x7C02), Box::new(t.clone()), Layout::L185, 0x7C02)
        .err()
        .expect("refused");
    assert_eq!(err.code(), ErrorCode::DeviceIo);
    assert!(sends(&t.take_ops()).is_empty());
}

#[test]
fn common_controller_board_id_comes_from_the_serial() {
    assert_eq!(boards::common_board_id(Some("7E12000001")), Some(0x7E12));
    assert_eq!(boards::common_board_id(Some("XYZ1")), None);
    assert_eq!(boards::common_board_id(Some("7E")), None);
    assert_eq!(boards::common_board_id(None), None);
}
