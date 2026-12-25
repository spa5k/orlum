// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Tests for the Logitech settings: what is published, and the exact bytes of every write.

use super::super::fake::FakeHidpp;
use super::*;

fn link(fake: &mut FakeHidpp) -> Link<'_> {
    Link {
        t: fake,
        device: session::INDEX_DIRECT,
    }
}

fn discover(fake: &FakeHidpp) -> Settings {
    let settings = Settings::discover(&mut link(&mut fake.clone())).expect("discover");
    for spec in settings.specs() {
        spec.check().expect("spec");
        assert_eq!(spec.persistence, PropertyPersistence::Daemon, "{}", spec.id);
    }
    fake.take_log();
    settings
}

fn published(settings: &Settings) -> Vec<&str> {
    settings.specs().map(|s| s.id.as_str()).collect()
}

fn read_all(settings: &Settings, fake: &FakeHidpp) -> Values {
    let ids = published(settings);
    let values = settings.read(&mut link(&mut fake.clone()), &ids);
    for (id, value) in &values {
        let spec = settings.specs().find(|s| s.id == *id).expect("published");
        spec.check_value(value).expect("value fits its descriptor");
    }
    fake.take_log();
    values
}

fn write(settings: &Settings, fake: &FakeHidpp, values: &[(String, ParamValue)]) -> Result<()> {
    for (id, value) in values {
        let spec = settings.specs().find(|s| s.id == *id).expect("published");
        spec.validate(value).expect("valid value");
    }
    settings.write(&mut link(&mut fake.clone()), values)
}

/// The bytes of the last request of a write.
fn sent(
    settings: &Settings,
    fake: &FakeHidpp,
    values: &[(String, ParamValue)],
) -> (u16, u8, Vec<u8>) {
    write(settings, fake, values).expect("write");
    fake.take_log().pop().expect("a request")
}

#[test]
fn dpi_lists() {
    // 100 to 32000 in steps of 50.
    let list = DpiList::parse(&[0x00, 0x64, 0xE0, 0x32, 0x7D, 0x00, 0, 0]);
    assert_eq!(list.range(), Some((100, 32000)));
    assert_eq!(list.step(), 50);
    assert_eq!(list.nearest(1624), 1600);
    assert_eq!(list.nearest(1625), 1650);
    assert_eq!(list.nearest(60000), 32000);

    // Single values.
    let list = DpiList::parse(&[0x01, 0x90, 0x03, 0x20, 0x06, 0x40, 0, 0]);
    assert_eq!(list.range(), Some((400, 1600)));
    assert_eq!(list.step(), 400);
    assert_eq!(list.nearest(1200), 800);

    // Finer steps at the bottom: 100..200 by 5, then to 1000 by 50.
    let list = DpiList::parse(&[0, 100, 0xE0, 5, 0, 200, 0xE0, 50, 0x03, 0xE8, 0, 0]);
    assert_eq!(list.step(), 5);
    assert_eq!(list.nearest(115), 115);
    assert_eq!(list.nearest(415), 400);

    // Broken lists give what was readable, never a panic.
    for bytes in [&[][..], &[0, 0], &[0xE0, 0x32, 1, 0], &[0, 100, 0xE0]] {
        let _ = DpiList::parse(bytes).nearest(800);
    }
    assert_eq!(DpiList::parse(&[0xE0, 0x32, 1, 0]).range(), None);
}

/// A PRO X SUPERLIGHT 2 as far as Orlum uses it.
fn superlight_2() -> FakeHidpp {
    FakeHidpp::new()
        .with(
            feature::EXTENDED_DPI,
            0,
            &[
                (1, &[0], &[0, 5, 0x03]),
                (
                    2,
                    &[0, 0, 0],
                    &[
                        0, 0, 0, 0x00, 0x64, 0xE0, 0x32, 0x7D, 0x00, 0, 0, 0, 0, 0, 0, 0,
                    ],
                ),
                (
                    5,
                    &[0],
                    &[0, 0x03, 0x20, 0x06, 0x40, 0x03, 0x20, 0x06, 0x40, 2],
                ),
                (6, &[], &[]),
            ],
        )
        // Not used: 0x2202 is better.
        .with(
            feature::ADJUSTABLE_DPI,
            0,
            &[(1, &[0], &[0, 1, 0x90, 0, 0])],
        )
        .with(
            feature::EXTENDED_REPORT_RATE,
            0,
            &[(1, &[], &[0x00, 0x7F]), (2, &[], &[3]), (3, &[], &[])],
        )
        .with(
            feature::ONBOARD_PROFILES,
            0,
            &[(1, &[], &[]), (2, &[], &[MODE_HOST])],
        )
}

#[test]
fn superlight_2_settings() {
    let fake = superlight_2();
    let settings = discover(&fake);
    assert_eq!(
        published(&settings),
        [
            "pointer.settings_source",
            "pointer.dpi",
            "pointer.lift_off",
            "pointer.polling_rate_hz",
        ]
    );
    let dpi = settings
        .specs()
        .find(|s| s.id == "pointer.dpi")
        .expect("dpi");
    assert_eq!(
        (dpi.min, dpi.max, dpi.step),
        (Some(100.0), Some(32000.0), Some(50.0))
    );
    assert_eq!(
        read_all(&settings, &fake),
        [
            pick("pointer.settings_source", "software"),
            num("pointer.dpi", 800),
            pick("pointer.lift_off", "high"),
            pick("pointer.polling_rate_hz", "1000"),
        ]
    );

    // Both directions change together; the lift-off distance stays.
    fake.answer(
        feature::EXTENDED_DPI,
        5,
        &[0],
        &[0, 0x06, 0x40, 0x06, 0x40, 0x06, 0x40, 0x06, 0x40, 2],
    );
    write(&settings, &fake, &[num("pointer.dpi", 1600)]).expect("dpi");
    let log = fake.take_log();
    assert!(log.contains(&(feature::EXTENDED_DPI, 6, vec![0, 0x06, 0x40, 0x06, 0x40, 2])));

    write(&settings, &fake, &[pick("pointer.polling_rate_hz", "8000")]).expect("rate");
    let log = fake.take_log();
    assert!(log.contains(&(feature::EXTENDED_REPORT_RATE, 3, vec![6])));
}

#[test]
fn source_goes_first() {
    let fake = superlight_2();
    let settings = discover(&fake);
    write(
        &settings,
        &fake,
        &[
            num("pointer.dpi", 800),
            pick("pointer.settings_source", "software"),
        ],
    )
    .expect("write");
    assert_eq!(
        fake.take_log()[0],
        (feature::ONBOARD_PROFILES, 1, vec![MODE_HOST])
    );

    // Back to the mouse's memory: a kept speed is not forced on it.
    write(
        &settings,
        &fake,
        &[
            num("pointer.dpi", 800),
            pick("pointer.settings_source", "device"),
        ],
    )
    .expect("write");
    assert_eq!(
        fake.take_log(),
        [(feature::ONBOARD_PROFILES, 1, vec![MODE_ONBOARD])]
    );
}

#[test]
fn a_speed_the_mouse_ignores_is_an_error() {
    let fake = superlight_2();
    let settings = discover(&fake);
    fake.answer(feature::ONBOARD_PROFILES, 2, &[], &[MODE_ONBOARD]);
    // It still reports 800 after the write.
    let e = write(&settings, &fake, &[num("pointer.dpi", 1600)]).expect_err("ignored");
    assert_eq!(e.code(), orlum_core::ErrorCode::DeviceIo);
    assert!(e.message().contains("its own memory"), "{}", e.message());
}

#[test]
fn older_gaming_mouse() {
    let fake = FakeHidpp::new()
        .with(
            feature::ADJUSTABLE_DPI,
            1,
            &[
                (1, &[0], &[0, 0x00, 0x64, 0xE0, 0x32, 0x64, 0x00, 0, 0]),
                // On its default.
                (2, &[0], &[0, 0, 0, 0x03, 0x20]),
                (3, &[0], &[]),
            ],
        )
        .with(
            feature::REPORT_RATE,
            0,
            &[(0, &[], &[0x8B]), (1, &[], &[1]), (2, &[], &[])],
        );
    let settings = discover(&fake);
    assert_eq!(
        read_all(&settings, &fake),
        [
            num("pointer.dpi", 800),
            pick("pointer.polling_rate_hz", "1000"),
        ]
    );
    let rate = settings.specs().nth(1).expect("rate");
    let values: Vec<&str> = rate.options.iter().map(|o| o.value.as_str()).collect();
    assert_eq!(values, ["125", "250", "500", "1000"]);
    assert_eq!(
        sent(&settings, &fake, &[num("pointer.dpi", 1600)]),
        (feature::ADJUSTABLE_DPI, 3, vec![0, 0x06, 0x40])
    );
    assert_eq!(
        sent(&settings, &fake, &[pick("pointer.polling_rate_hz", "250")]),
        (feature::REPORT_RATE, 2, vec![4])
    );
}

#[test]
fn scroll_wheels() {
    let fake = FakeHidpp::new()
        .with(
            feature::SMART_SHIFT_ENHANCED,
            0,
            &[(0, &[], &[1]), (1, &[], &[2, 0xFF, 40]), (2, &[], &[])],
        )
        .with(feature::HIRES_WHEEL, 0, &[(1, &[], &[0x02]), (2, &[], &[])])
        .with(feature::THUMB_WHEEL, 0, &[(1, &[], &[0, 1]), (2, &[], &[])]);
    let settings = discover(&fake);
    assert_eq!(
        read_all(&settings, &fake),
        [
            pick("pointer.wheel_mode", "ratchet"),
            num("pointer.wheel_free_spin_at", 50),
            num("pointer.wheel_force", 40),
            flag("pointer.wheel_inverted", false),
            flag("pointer.thumb_wheel_inverted", true),
        ]
    );
    for (value, want) in [
        (
            pick("pointer.wheel_mode", "free_spin"),
            (feature::SMART_SHIFT_ENHANCED, 2, vec![1]),
        ),
        (
            num("pointer.wheel_free_spin_at", 50),
            (feature::SMART_SHIFT_ENHANCED, 2, vec![2, 0xFF]),
        ),
        (
            num("pointer.wheel_force", 75),
            (feature::SMART_SHIFT_ENHANCED, 2, vec![2, 0, 75]),
        ),
        // The resolution bit stays.
        (
            flag("pointer.wheel_inverted", true),
            (feature::HIRES_WHEEL, 2, vec![0x06]),
        ),
        (
            flag("pointer.thumb_wheel_inverted", false),
            (feature::THUMB_WHEEL, 2, vec![]),
        ),
    ] {
        assert_eq!(sent(&settings, &fake, &[value]), want);
    }
}

#[test]
fn first_smart_shift_has_no_force() {
    let fake = FakeHidpp::new().with(
        feature::SMART_SHIFT,
        0,
        &[(0, &[], &[1, 12, 12]), (1, &[], &[])],
    );
    let settings = discover(&fake);
    assert_eq!(
        read_all(&settings, &fake),
        [
            pick("pointer.wheel_mode", "free_spin"),
            num("pointer.wheel_free_spin_at", 12),
        ]
    );
    assert_eq!(
        sent(&settings, &fake, &[pick("pointer.wheel_mode", "ratchet")]),
        (feature::SMART_SHIFT, 1, vec![2])
    );
}

#[test]
fn analog_buttons() {
    let fake = FakeHidpp::new().with(
        feature::ANALOG_BUTTONS,
        0,
        &[
            // Three buttons reported, two usable; 10, 5 and 5 levels.
            (0, &[], &[0, 3, 40, 20, 20]),
            (1, &[], &[]),
            (2, &[0], &[0, 5 << 2, 3 << 2 | 1, 2 << 2]),
            (2, &[1], &[1, 6 << 2, 4 << 2, 0]),
        ],
    );
    let settings = discover(&fake);
    assert_eq!(
        read_all(&settings, &fake),
        [
            num("buttons.1.actuation", 5),
            num("buttons.1.rapid_trigger", 3),
            num("buttons.1.haptics", 2),
            num("buttons.2.actuation", 6),
            num("buttons.2.rapid_trigger", 4),
            num("buttons.2.haptics", 0),
        ]
    );
    // The firmware's flag in the rapid trigger byte stays.
    assert_eq!(
        sent(&settings, &fake, &[num("buttons.1.rapid_trigger", 5)]),
        (feature::ANALOG_BUTTONS, 1, vec![0, 20, 21, 8])
    );
    assert_eq!(
        sent(&settings, &fake, &[num("buttons.2.haptics", 5)]),
        (feature::ANALOG_BUTTONS, 1, vec![1, 24, 16, 20])
    );
}

#[test]
fn headset() {
    let fake = FakeHidpp::new()
        .with(feature::SIDETONE, 0, &[(0, &[], &[30]), (1, &[], &[])])
        .with(
            feature::EQUALIZER,
            0,
            &[
                (0, &[], &[8, 12, 0, 0, 0]),
                (
                    1,
                    &[],
                    &[0, 0, 32, 0, 64, 0, 125, 0, 250, 1, 244, 3, 232, 7, 208],
                ),
                (1, &[7], &[7, 0x0F, 0xA0]),
                (2, &[], &[0, 0xFE, 3, 0, 0, 0, 0, 1]),
                (3, &[], &[]),
            ],
        )
        .with(
            feature::ADC_MEASUREMENT,
            3,
            &[(1, &[], &[15]), (2, &[], &[])],
        );
    let settings = discover(&fake);
    let labels: Vec<&str> = settings.specs().map(|s| s.label.as_str()).collect();
    assert_eq!(labels[1], "32 Hz");
    assert_eq!(labels[8], "4000 Hz");
    let values = read_all(&settings, &fake);
    assert_eq!(values[0], num("audio.sidetone_level", 30));
    assert_eq!(values[2], num("audio.eq.band2", -2));
    assert_eq!(values.last(), Some(&num("power.auto_off_minutes", 15)));
    // The other bands go along unchanged.
    assert_eq!(
        sent(&settings, &fake, &[num("audio.eq.band1", -5)]),
        (feature::EQUALIZER, 3, vec![2, 0xFB, 0xFE, 3, 0, 0, 0, 0, 1])
    );
    assert_eq!(
        sent(&settings, &fake, &[num("audio.sidetone_level", 100)]),
        (feature::SIDETONE, 1, vec![100])
    );
    assert_eq!(
        sent(&settings, &fake, &[num("power.auto_off_minutes", 5)]),
        (feature::ADC_MEASUREMENT, 2, vec![5])
    );
}

#[test]
fn first_adc_version_only_measures() {
    let fake = FakeHidpp::new().with(feature::ADC_MEASUREMENT, 1, &[(1, &[], &[15])]);
    assert!(discover(&fake).is_empty());
}

#[test]
fn keyboard() {
    let fake = FakeHidpp::new()
        .with(
            feature::BRIGHTNESS,
            0,
            &[
                (0, &[], &[0, 100, 5, 0x04, 0, 10]),
                (1, &[], &[0, 60]),
                (2, &[], &[]),
                (3, &[], &[1]),
                (4, &[], &[]),
            ],
        )
        .with(feature::HOSTS_INFO, 0, &[(0, &[], &[0, 0, 3, 1])])
        .with(
            feature::FN_INVERSION_HOSTS,
            0,
            &[(0, &[1], &[1, 1]), (1, &[1], &[])],
        )
        .with(
            feature::DISABLE_KEYS,
            0,
            &[(0, &[], &[0x11]), (1, &[], &[0x01]), (2, &[], &[])],
        )
        // Without a pointer the source is left alone.
        .with(feature::ONBOARD_PROFILES, 0, &[(2, &[], &[1])]);
    let settings = discover(&fake);
    assert_eq!(
        read_all(&settings, &fake),
        [
            num("lighting.brightness", 60),
            flag("keys.media_first", true),
            flag("keys.disable_caps_lock", true),
            flag("keys.disable_windows", false),
        ]
    );
    assert_eq!(
        sent(&settings, &fake, &[flag("keys.disable_windows", true)]),
        (feature::DISABLE_KEYS, 2, vec![0x11])
    );
    assert_eq!(
        sent(&settings, &fake, &[flag("keys.media_first", false)]),
        (feature::FN_INVERSION_HOSTS, 1, vec![1])
    );
    write(&settings, &fake, &[num("lighting.brightness", 40)]).expect("write");
    assert_eq!(
        fake.take_log(),
        [
            (feature::BRIGHTNESS, 4, vec![1]),
            (feature::BRIGHTNESS, 2, vec![0, 40]),
        ]
    );
    assert_eq!(
        sent(&settings, &fake, &[num("lighting.brightness", 0)]),
        (feature::BRIGHTNESS, 4, vec![])
    );
    // Off reads as 0.
    fake.answer(feature::BRIGHTNESS, 3, &[], &[0]);
    assert_eq!(read_all(&settings, &fake)[0], num("lighting.brightness", 0));
}

#[test]
fn backlight() {
    let fake = FakeHidpp::new().with(
        feature::BACKLIGHT2,
        3,
        &[
            // On, automatic, both modes, level 4, times 5, 6 and 7.
            (0, &[], &[1, 0x0D, 0x28, 0, 0, 4, 5, 0, 6, 0, 7, 0]),
            (1, &[], &[]),
            (2, &[], &[8]),
        ],
    );
    let settings = discover(&fake);
    assert_eq!(
        read_all(&settings, &fake),
        [
            pick("lighting.backlight_mode", "automatic"),
            num("lighting.brightness", 4),
        ]
    );
    // A level turns manual mode on; the times stay.
    assert_eq!(
        sent(&settings, &fake, &[num("lighting.brightness", 7)]),
        (
            feature::BACKLIGHT2,
            1,
            vec![1, 0x1D, 0xFF, 7, 5, 0, 6, 0, 7]
        )
    );
    assert_eq!(
        sent(&settings, &fake, &[pick("lighting.backlight_mode", "off")]),
        (
            feature::BACKLIGHT2,
            1,
            vec![0, 0x0D, 0xFF, 0, 5, 0, 6, 0, 7]
        )
    );
}

#[test]
fn pointer_speed_in_percent() {
    let fake = FakeHidpp::new().with(
        feature::POINTER_SPEED,
        0,
        &[(0, &[], &[0x01, 0x00]), (1, &[], &[])],
    );
    let settings = discover(&fake);
    assert_eq!(read_all(&settings, &fake), [num("pointer.speed", 100)]);
    assert_eq!(
        sent(&settings, &fake, &[num("pointer.speed", 150)]),
        (feature::POINTER_SPEED, 1, vec![0x01, 0x80])
    );
}

#[test]
fn a_sleeping_device_is_asked_once() {
    let fake = superlight_2();
    let settings = discover(&fake);
    fake.sleep(true);
    assert_eq!(read_all(&settings, &fake), []);
    let e = write(&settings, &fake, &[num("pointer.dpi", 800)]).expect_err("asleep");
    assert!(e.message().contains("did not answer"), "{}", e.message());
}
