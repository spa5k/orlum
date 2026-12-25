// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Properties of virtual devices (add-device-capabilities task 5.1): descriptors, values
//! held in memory, and slowly varying synthetic readings for the volatile ones.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use orlum_core::property::ids;
use orlum_core::{
    ParamValue, PropertyGroup as G, PropertyOption, PropertyPersistence as P, PropertySpec,
    PropertyUnit as U,
};

use super::config::VirtualKind;

const EQ_BANDS: [&str; 10] = [
    "32 Hz", "64 Hz", "125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz", "16 kHz",
];

const BUTTON_LABELS: [&str; 5] = [
    "Left button",
    "Right button",
    "Wheel button",
    "Back side button",
    "Front side button",
];
const BUTTON_DEFAULTS: [&str; 5] = ["click", "right_click", "middle_click", "back", "forward"];

fn opt(v: &str, l: &str) -> PropertyOption {
    PropertyOption::new(v, l)
}

fn connection_specs() -> Vec<PropertySpec> {
    vec![
        PropertySpec::number(ids::BATTERY_LEVEL, G::Battery, "Battery", 0.0, 100.0)
            .with_unit(U::Percent)
            .volatile(),
        PropertySpec::boolean(ids::BATTERY_CHARGING, G::Battery, "Charging").volatile(),
        PropertySpec::enumeration(
            ids::CONNECTION_TYPE,
            G::Connection,
            "Connection",
            vec![
                opt("usb", "USB cable"),
                opt("wireless_2g4", "2.4 GHz wireless"),
                opt("bluetooth", "Bluetooth"),
            ],
        ),
        PropertySpec::enumeration(
            ids::CONNECTION_LINK,
            G::Connection,
            "Link",
            vec![
                opt("connected", "Connected"),
                opt("sleeping", "Sleeping"),
                opt("disconnected", "Disconnected"),
            ],
        )
        .volatile(),
    ]
}

fn button_options() -> Vec<PropertyOption> {
    vec![
        opt("click", "Click"),
        opt("right_click", "Right click"),
        opt("middle_click", "Middle click"),
        opt("back", "Back"),
        opt("forward", "Forward"),
        opt("dpi_cycle", "Cycle pointer speed"),
        opt("none", "Do nothing"),
    ]
}

/// Descriptors and initial values for a virtual device kind.
///
/// `buttons` is how many buttons a mouse reports (ignored for other kinds): the first five are
/// left, right, wheel, back and forward; with more than five, buttons 4 and up are a side grid
/// ("Side button 1", "Side button 2", ...).
pub(crate) fn specs_for(
    kind: VirtualKind,
    buttons: u32,
) -> (Vec<PropertySpec>, BTreeMap<String, ParamValue>) {
    let mut specs = Vec::new();
    let mut values = BTreeMap::new();
    let mut set = |id: &str, v: ParamValue| {
        values.insert(id.to_owned(), v);
    };
    match kind {
        VirtualKind::Mouse => {
            specs.extend(connection_specs());
            specs.push(
                PropertySpec::number(ids::POINTER_DPI, G::Pointer, "Pointer speed", 400.0, 6400.0)
                    .with_step(400.0)
                    .with_unit(U::Dpi)
                    .writable(P::Device),
            );
            specs.push(
                PropertySpec::enumeration(
                    ids::POINTER_POLLING_RATE_HZ,
                    G::Pointer,
                    "Polling rate",
                    vec![
                        opt("125", "125 Hz"),
                        opt("250", "250 Hz"),
                        opt("500", "500 Hz"),
                        opt("1000", "1000 Hz"),
                    ],
                )
                .with_unit(U::Hz)
                .writable(P::Device),
            );
            specs.push(
                PropertySpec::enumeration(
                    ids::POINTER_LIFT_OFF,
                    G::Pointer,
                    "Lift-off distance",
                    vec![
                        opt("low", "Low"),
                        opt("medium", "Medium"),
                        opt("high", "High"),
                    ],
                )
                .with_hint("How high you can lift the mouse before it stops tracking.")
                .writable(P::Daemon),
            );
            specs.push(
                PropertySpec::enumeration(
                    ids::POINTER_WHEEL_MODE,
                    G::Pointer,
                    "Scroll wheel",
                    vec![opt("ratchet", "In steps"), opt("free_spin", "Spins freely")],
                )
                .writable(P::Daemon),
            );
            for n in 1..=buttons {
                let i = (n - 1) as usize;
                let (label, default) = if buttons <= 5 || n <= 3 {
                    (BUTTON_LABELS[i].to_owned(), BUTTON_DEFAULTS[i])
                } else {
                    (format!("Side button {}", n - 3), "none")
                };
                let id = ids::button_action(n);
                specs.push(
                    PropertySpec::enumeration(&id, G::Buttons, &label, button_options())
                        .writable(P::Device),
                );
                set(&id, ParamValue::Enum(default.to_owned()));
            }
            specs.push(
                PropertySpec::number(
                    ids::POWER_AUTO_OFF_MINUTES,
                    G::Power,
                    "Sleep after",
                    1.0,
                    30.0,
                )
                .with_step(1.0)
                .with_unit(U::Minutes)
                .writable(P::Device),
            );
            specs.push(
                PropertySpec::number(
                    ids::POWER_LOW_BATTERY_PERCENT,
                    G::Power,
                    "Low battery warning at",
                    5.0,
                    25.0,
                )
                .with_step(5.0)
                .with_unit(U::Percent)
                .writable(P::Daemon),
            );
            set(ids::POINTER_LIFT_OFF, ParamValue::Enum("low".to_owned()));
            set(
                ids::POINTER_WHEEL_MODE,
                ParamValue::Enum("ratchet".to_owned()),
            );
            set(ids::POWER_LOW_BATTERY_PERCENT, ParamValue::Number(15.0));
            set(
                ids::CONNECTION_TYPE,
                ParamValue::Enum("wireless_2g4".to_owned()),
            );
            set(ids::POINTER_DPI, ParamValue::Number(1600.0));
            set(
                ids::POINTER_POLLING_RATE_HZ,
                ParamValue::Enum("1000".to_owned()),
            );
            set(ids::POWER_AUTO_OFF_MINUTES, ParamValue::Number(5.0));
        }
        VirtualKind::Headset => {
            specs.extend(connection_specs());
            specs.push(
                PropertySpec::boolean(ids::AUDIO_SIDETONE, G::Audio, "Sidetone")
                    .writable(P::Daemon),
            );
            specs.push(
                PropertySpec::number(
                    ids::AUDIO_SIDETONE_LEVEL,
                    G::Audio,
                    "Sidetone level",
                    0.0,
                    100.0,
                )
                .with_step(1.0)
                .with_unit(U::Percent)
                .writable(P::Daemon),
            );
            specs.push(
                PropertySpec::enumeration(
                    ids::AUDIO_EQ_PRESET,
                    G::Audio,
                    "Equalizer",
                    vec![
                        opt("flat", "Flat"),
                        opt("bass_boost", "Bass boost"),
                        opt("voice", "Voice"),
                        opt("custom", "Custom"),
                    ],
                )
                .writable(P::Device),
            );
            for (i, label) in EQ_BANDS.iter().enumerate() {
                let n = u32::try_from(i + 1).unwrap_or(1);
                let id = ids::eq_band(n);
                specs.push(
                    PropertySpec::number(&id, G::Audio, label, -12.0, 12.0)
                        .with_step(1.0)
                        .with_unit(U::Db)
                        .writable(P::Device),
                );
                set(&id, ParamValue::Number(0.0));
            }
            specs.push(
                PropertySpec::number(ids::MIC_GAIN, G::Microphone, "Microphone level", 0.0, 100.0)
                    .with_step(1.0)
                    .with_unit(U::Percent)
                    .writable(P::Daemon),
            );
            specs.push(
                PropertySpec::boolean(ids::MIC_MUTE, G::Microphone, "Microphone muted")
                    .writable(P::None),
            );
            specs.push(
                PropertySpec::boolean(ids::MIC_MONITOR, G::Microphone, "Hear yourself")
                    .writable(P::Daemon),
            );
            specs.push(
                PropertySpec::number(
                    ids::POWER_AUTO_OFF_MINUTES,
                    G::Power,
                    "Turn off after",
                    0.0,
                    60.0,
                )
                .with_step(5.0)
                .with_unit(U::Minutes)
                .with_hint("0 means never.")
                .writable(P::Device),
            );
            set(
                ids::CONNECTION_TYPE,
                ParamValue::Enum("wireless_2g4".to_owned()),
            );
            set(ids::AUDIO_SIDETONE, ParamValue::Bool(false));
            set(ids::AUDIO_SIDETONE_LEVEL, ParamValue::Number(50.0));
            set(ids::AUDIO_EQ_PRESET, ParamValue::Enum("flat".to_owned()));
            set(ids::MIC_GAIN, ParamValue::Number(70.0));
            set(ids::MIC_MUTE, ParamValue::Bool(false));
            set(ids::MIC_MONITOR, ParamValue::Bool(false));
            set(ids::POWER_AUTO_OFF_MINUTES, ParamValue::Number(20.0));
        }
        VirtualKind::System => {
            for (name, label) in [
                ("cpu", "Processor temperature"),
                ("gpu", "Graphics temperature"),
            ] {
                specs.push(
                    PropertySpec::number(&ids::temp(name), G::Sensors, label, 0.0, 120.0)
                        .with_unit(U::Celsius)
                        .volatile(),
                );
            }
            for (name, label) in [("cpu", "Processor load"), ("memory", "Memory load")] {
                specs.push(
                    PropertySpec::number(&ids::load(name), G::Sensors, label, 0.0, 100.0)
                        .with_unit(U::Percent)
                        .volatile(),
                );
            }
            for (n, label) in [(1, "Processor fan"), (2, "Rear fan")] {
                specs.push(
                    PropertySpec::number(&ids::fan_rpm(n), G::Fans, label, 0.0, 5000.0)
                        .with_unit(U::Rpm)
                        .volatile(),
                );
                specs.push(
                    PropertySpec::number(
                        &ids::fan_duty(n),
                        G::Fans,
                        &format!("{label} duty"),
                        0.0,
                        100.0,
                    )
                    .with_unit(U::Percent)
                    .volatile(),
                );
            }
        }
        VirtualKind::Gpu => {
            specs.push(
                PropertySpec::number(
                    &ids::temp("gpu"),
                    G::Sensors,
                    "Graphics temperature",
                    0.0,
                    120.0,
                )
                .with_unit(U::Celsius)
                .volatile(),
            );
            for (name, label) in [
                ("gpu", "Graphics load"),
                ("gpu_memory", "Graphics memory load"),
            ] {
                specs.push(
                    PropertySpec::number(&ids::load(name), G::Sensors, label, 0.0, 100.0)
                        .with_unit(U::Percent)
                        .volatile(),
                );
            }
            for n in 1..=3 {
                let label = format!("Fan {n}");
                specs.push(
                    PropertySpec::number(&ids::fan_rpm(n), G::Fans, &label, 0.0, 5000.0)
                        .with_unit(U::Rpm)
                        .volatile(),
                );
                specs.push(
                    PropertySpec::number(
                        &ids::fan_duty(n),
                        G::Fans,
                        &format!("{label} duty"),
                        0.0,
                        100.0,
                    )
                    .with_unit(U::Percent)
                    .volatile(),
                );
            }
        }
        VirtualKind::Keyboard => {
            specs.push(
                PropertySpec::enumeration(
                    ids::POINTER_POLLING_RATE_HZ,
                    G::Pointer,
                    "Polling rate",
                    vec![
                        opt("125", "125 Hz"),
                        opt("500", "500 Hz"),
                        opt("1000", "1000 Hz"),
                    ],
                )
                .writable(P::Daemon),
            );
            set(
                ids::POINTER_POLLING_RATE_HZ,
                ParamValue::Enum("1000".to_owned()),
            );
            for (id, label) in [
                (ids::KEYS_MEDIA_FIRST, "Media keys without Fn"),
                ("keys.disable_caps_lock", "Turn off Caps Lock"),
                ("keys.disable_windows", "Turn off the Windows key"),
            ] {
                specs.push(PropertySpec::boolean(id, G::Keys, label).writable(P::Daemon));
                set(id, ParamValue::Bool(false));
            }
        }
        VirtualKind::Strip | VirtualKind::Dram => {}
    }
    (specs, values)
}

/// Firmware version text shown for virtual peripherals.
pub(crate) fn firmware_for(kind: VirtualKind) -> Option<String> {
    match kind {
        VirtualKind::Mouse => Some("1.2.0".to_owned()),
        VirtualKind::Headset => Some("2.0.4".to_owned()),
        _ => None,
    }
}

/// Poll interval for a kind with volatile properties.
pub(crate) fn poll_interval_for(kind: VirtualKind) -> Option<Duration> {
    match kind {
        VirtualKind::Mouse | VirtualKind::Headset => Some(Duration::from_secs(5)),
        VirtualKind::System | VirtualKind::Gpu => Some(Duration::from_secs(2)),
        _ => None,
    }
}

/// Synthetic reading for a volatile property, `t` after the device opened.
pub(crate) fn synthetic(
    kind: VirtualKind,
    id: &str,
    opened: Instant,
    salt: u64,
) -> Option<ParamValue> {
    let t = opened.elapsed().as_secs_f64();
    let phase = (salt % 97) as f64;
    let wave = |period: f64| ((t + phase) / period * std::f64::consts::TAU).sin();
    if kind == VirtualKind::Gpu {
        return gpu_synthetic(id, wave);
    }
    let v = match id {
        // Drains one percent every two minutes, from 78 down to 5.
        ids::BATTERY_LEVEL => {
            let drained = (t / 120.0).floor();
            ParamValue::Number((78.0 - drained).max(5.0))
        }
        ids::BATTERY_CHARGING => ParamValue::Bool(false),
        ids::CONNECTION_LINK => ParamValue::Enum("connected".to_owned()),
        "temp.cpu" => ParamValue::Number((48.0 + 8.0 * wave(90.0)).round()),
        "temp.gpu" => ParamValue::Number((44.0 + 6.0 * wave(120.0)).round()),
        "load.cpu" => ParamValue::Number((22.0 + 15.0 * wave(30.0)).round().clamp(0.0, 100.0)),
        "load.memory" => ParamValue::Number((41.0 + 3.0 * wave(300.0)).round()),
        "fan.1.rpm" => ParamValue::Number((1100.0 + 250.0 * wave(90.0)).round()),
        "fan.2.rpm" => ParamValue::Number((850.0 + 120.0 * wave(150.0)).round()),
        "fan.1.duty" => ParamValue::Number((40.0 + 10.0 * wave(90.0)).round()),
        "fan.2.duty" => ParamValue::Number((30.0 + 5.0 * wave(150.0)).round()),
        _ => return None,
    };
    Some(v)
}

/// A graphics card that is mostly idle: a short burst of load every few minutes warms it past
/// 55 °C, which starts its fans; below that they stop (like real zero-rpm cards).
fn gpu_synthetic(id: &str, wave: impl Fn(f64) -> f64) -> Option<ParamValue> {
    let busy = wave(240.0).max(0.0);
    let temp = (38.0 + 24.0 * busy).round();
    let spinning = temp >= 55.0;
    let v = match id {
        "temp.gpu" => ParamValue::Number(temp),
        "load.gpu" => ParamValue::Number((3.0 + 80.0 * busy).round()),
        "load.gpu_memory" => ParamValue::Number((6.0 + 30.0 * busy).round()),
        "fan.1.rpm" | "fan.2.rpm" | "fan.3.rpm" => ParamValue::Number(if spinning {
            (900.0 + 900.0 * busy).round()
        } else {
            0.0
        }),
        "fan.1.duty" | "fan.2.duty" | "fan.3.duty" => ParamValue::Number(if spinning {
            (30.0 + 30.0 * busy).round()
        } else {
            0.0
        }),
        _ => return None,
    };
    Some(v)
}
