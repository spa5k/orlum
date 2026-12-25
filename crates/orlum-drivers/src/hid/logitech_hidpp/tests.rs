// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Tests for the Logitech HID++ driver as a whole.

use super::fake::FakeHidpp;
use super::*;

const COLOR_LED: u16 = session::feature::COLOR_LED_EFFECTS;
const RGB: u16 = session::feature::RGB_EFFECTS;

fn meta() -> Meta {
    Meta {
        id: DeviceId::new("hid", VID, 0xC08B, "test").expect("id"),
        vid: VID,
        pid: 0xC08B,
        product: Some("Gaming Mouse".into()),
        location: "port".into(),
        serial: None,
        kind: DeviceKind::Mouse,
    }
}

fn open(fake: &FakeHidpp) -> HidppDevice {
    HidppDevice::open(Box::new(fake.clone()), &meta()).expect("open")
}

/// Two zones, "fixed colour" at effect index 1.
fn two_zones() -> FakeHidpp {
    FakeHidpp::new().with(
        COLOR_LED,
        0,
        &[
            (0, &[], &[2]),
            (1, &[0], &[0, 0x00, 0x01, 2]),
            (1, &[1], &[1, 0x00, 0x02, 2]),
            (2, &[0, 0], &[0, 0, 0x00, 0x00]),
            (2, &[0, 1], &[0, 1, 0x00, 0x01]),
            (2, &[1, 0], &[1, 0, 0x00, 0x00]),
            (2, &[1, 1], &[1, 1, 0x00, 0x01]),
            (3, &[], &[]),
            (8, &[], &[]),
        ],
    )
}

const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };
const BLUE: Rgb = Rgb { r: 0, g: 0, b: 255 };

#[test]
fn lights_are_claimed_set_and_given_back() {
    let fake = two_zones();
    let mut dev = open(&fake);
    let names: Vec<&str> = dev.info().zones.iter().map(Zone::name).collect();
    assert_eq!(names, ["Primary", "Logo"]);
    assert_eq!(dev.info().modes[0].name, "Direct");
    assert_eq!(dev.property_poll_interval(), None);
    // Opening changes nothing on the device.
    assert!(fake.take_log().iter().all(|(_, function, _)| *function < 3));

    dev.write_frame(Frame::Rgb(&[RED, BLUE])).expect("frame");
    dev.write_frame(Frame::Rgb(&[RED, BLUE])).expect("same");
    dev.close().expect("close");
    assert_eq!(
        fake.take_log(),
        [
            (COLOR_LED, 8, vec![1, 1]),
            (COLOR_LED, 3, vec![0, 1, 255, 0, 0, 2]),
            (COLOR_LED, 3, vec![1, 1, 0, 0, 255, 2]),
            (COLOR_LED, 8, vec![]),
        ]
    );
}

#[test]
fn untouched_lights_are_not_given_back() {
    let fake = two_zones();
    let mut dev = open(&fake);
    fake.take_log();
    dev.close().expect("close");
    assert_eq!(fake.take_log(), []);
}

#[test]
fn per_key_keyboards_are_not_claimed() {
    let fake = two_zones().with(session::feature::PER_KEY_LIGHTING, 0, &[]);
    let mut dev = open(&fake);
    fake.take_log();
    dev.write_frame(Frame::Rgb(&[RED, RED])).expect("frame");
    dev.close().expect("close");
    let functions: Vec<u8> = fake.take_log().iter().map(|r| r.1).collect();
    assert_eq!(functions, [3, 3]);
}

#[test]
fn rgb_effects_claim() {
    let fake = FakeHidpp::new().with(
        RGB,
        0,
        &[
            (0, &[0xFF, 0xFF], &[0xFF, 0xFF, 1]),
            (0, &[0, 0xFF], &[0, 0xFF, 0, 2, 1]),
            (0, &[0, 0], &[0, 0, 0x00, 0x01]),
            (1, &[], &[]),
            (5, &[], &[]),
        ],
    );
    let mut dev = open(&fake);
    fake.take_log();
    dev.write_frame(Frame::Rgb(&[RED])).expect("frame");
    dev.close().expect("close");
    assert_eq!(
        fake.take_log(),
        [
            (RGB, 5, vec![1, 3, 5]),
            (RGB, 1, vec![0, 0, 255, 0, 0, 2, 0, 0, 0, 0, 0, 0, 1]),
            (RGB, 5, vec![1]),
        ]
    );
}

#[test]
fn battery_only_device_reads_properties() {
    let fake = FakeHidpp::new()
        .with(session::feature::BATTERY_LEVEL_STATUS, 0, &[])
        .with(
            session::feature::UNIFIED_BATTERY,
            0,
            &[(0, &[], &[0x0F, 0x02]), (1, &[], &[42, 0x04, 0, 0])],
        );
    let mut dev = open(&fake);
    assert!(dev.info().zones.is_empty());
    assert_eq!(dev.property_poll_interval(), Some(POLL_INTERVAL));
    let values = dev
        .read_properties(&[ids::BATTERY_LEVEL, ids::BATTERY_CHARGING])
        .expect("read");
    assert_eq!(
        values,
        [
            (ids::BATTERY_LEVEL.to_owned(), ParamValue::Number(42.0)),
            (ids::BATTERY_CHARGING.to_owned(), ParamValue::Bool(false)),
        ]
    );
}

#[test]
fn nothing_useful_is_not_published() {
    let e = HidppDevice::open(Box::new(FakeHidpp::new()), &meta())
        .err()
        .expect("not published");
    assert_eq!(e.reason(), None);
    assert_eq!(crate::classify_open_error(&e), None);
}
