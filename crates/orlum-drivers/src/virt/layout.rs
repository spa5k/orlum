// SPDX-License-Identifier: GPL-3.0-or-later
//! Device description builders and 104-key ANSI matrix layout for virtual devices.

use std::time::Duration;

use orlum_core::{
    Caps, DeviceId, DeviceInfo, Direction, ModeInfo, ModeParams, OutputFormat, Result, Zone,
};

use super::config::{
    KeyboardLayout, STRIP_DEFAULT_LEDS, STRIP_MAX_LEDS, STRIP_MIN_LEDS, VirtualDeviceSpec,
    VirtualKind,
};

const DRAM_LEDS: usize = 8;
const KEYBOARD_WIDTH: usize = 22;
const KEYBOARD_HEIGHT: usize = 6;

/// Fixed 6x22 ANSI full-size 104-key layout table.
///
/// Row counts: 16 + 21 + 21 + 16 + 17 + 13 = 104 mapped cells.
#[rustfmt::skip]
const ANSI_104_LAYOUT: [[Option<&str>; KEYBOARD_WIDTH]; KEYBOARD_HEIGHT] = [
    // Row 0: Function row + system keys (16 keys)
    [
        Some("Esc"), None, Some("F1"), Some("F2"), Some("F3"), Some("F4"), None,
        Some("F5"), Some("F6"), Some("F7"), Some("F8"), Some("F9"), Some("F10"), Some("F11"), Some("F12"),
        Some("Print Screen"), Some("Scroll Lock"), Some("Pause"),
        None, None, None, None,
    ],
    // Row 1: Number row + nav + numpad (21 keys)
    [
        Some("`"), Some("1"), Some("2"), Some("3"), Some("4"), Some("5"), Some("6"),
        Some("7"), Some("8"), Some("9"), Some("0"), Some("-"), Some("="), Some("Backspace"), None,
        Some("Insert"), Some("Home"), Some("Page Up"),
        Some("Num Lock"), Some("Numpad /"), Some("Numpad *"), Some("Numpad -"),
    ],
    // Row 2: QWERTY row + nav + numpad (21 keys)
    [
        Some("Tab"), Some("Q"), Some("W"), Some("E"), Some("R"), Some("T"), Some("Y"),
        Some("U"), Some("I"), Some("O"), Some("P"), Some("["), Some("]"), Some("\\"), None,
        Some("Delete"), Some("End"), Some("Page Down"),
        Some("Numpad 7"), Some("Numpad 8"), Some("Numpad 9"), Some("Numpad +"),
    ],
    // Row 3: Home row + numpad (16 keys)
    [
        Some("Caps Lock"), Some("A"), Some("S"), Some("D"), Some("F"), Some("G"), Some("H"),
        Some("J"), Some("K"), Some("L"), Some(";"), Some("'"), Some("Enter"), None, None,
        None, None, None,
        Some("Numpad 4"), Some("Numpad 5"), Some("Numpad 6"), None,
    ],
    // Row 4: Shift row + Up arrow + numpad (17 keys)
    [
        Some("Left Shift"), Some("Z"), Some("X"), Some("C"), Some("V"), Some("B"), Some("N"),
        Some("M"), Some(","), Some("."), Some("/"), Some("Right Shift"), None, None, None,
        None, Some("Up"), None,
        Some("Numpad 1"), Some("Numpad 2"), Some("Numpad 3"), Some("Numpad Enter"),
    ],
    // Row 5: Bottom row + arrows + numpad (13 keys)
    [
        Some("Left Ctrl"), Some("Left Win"), Some("Left Alt"), None, None, None, Some("Space"),
        None, None, None, Some("Right Alt"), Some("Right Win"), Some("Menu"), Some("Right Ctrl"), None,
        Some("Left"), Some("Down"), Some("Right"),
        Some("Numpad 0"), None, Some("Numpad ."), None,
    ],
];

const ANSI_104_KEY_COUNT: usize = {
    let mut count = 0;
    let mut r = 0;
    while r < KEYBOARD_HEIGHT {
        let mut c = 0;
        while c < KEYBOARD_WIDTH {
            if ANSI_104_LAYOUT[r][c].is_some() {
                count += 1;
            }
            c += 1;
        }
        r += 1;
    }
    count
};
const _: () = assert!(ANSI_104_KEY_COUNT == 104);

const SYSTEM_KEYS: [&str; 4] = ["Print Screen", "Scroll Lock", "Pause", "Insert"];
const FUNCTION_ROW: [&str; 12] = [
    "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
];

/// Whether a key of the full layout is on a keyboard with `layout`.
fn has_key(layout: KeyboardLayout, key: &str) -> bool {
    let numpad = key.starts_with("Numpad") || key == "Num Lock";
    let system = SYSTEM_KEYS.contains(&key);
    let function = FUNCTION_ROW.contains(&key);
    // Compact boards put Fn where Menu was.
    let menu = key == "Menu";
    match layout {
        KeyboardLayout::Full | KeyboardLayout::Tkl if numpad => layout == KeyboardLayout::Full,
        KeyboardLayout::Full | KeyboardLayout::Tkl => true,
        KeyboardLayout::Compact96 => !system && !menu && key != "End",
        KeyboardLayout::Compact75 => !numpad && !system && !menu,
        KeyboardLayout::Compact65 => {
            !numpad && !system && !function && !menu && !matches!(key, "Home" | "End" | "`")
        }
        KeyboardLayout::Compact60 => {
            !numpad
                && !system
                && !function
                && !matches!(
                    key,
                    "Home"
                        | "End"
                        | "`"
                        | "Delete"
                        | "Page Up"
                        | "Page Down"
                        | "Up"
                        | "Down"
                        | "Left"
                        | "Right"
                )
        }
    }
}

pub(crate) fn build_keyboard_zone(layout: KeyboardLayout) -> Result<Zone> {
    let mut map = Vec::with_capacity(KEYBOARD_WIDTH * KEYBOARD_HEIGHT);
    let mut led_names = Vec::with_capacity(ANSI_104_KEY_COUNT);

    for row in &ANSI_104_LAYOUT {
        for cell in row {
            if let Some(key_name) = cell.filter(|k| has_key(layout, k)) {
                let idx = led_names.len();
                led_names.push((*key_name).to_owned());
                map.push(Some(idx));
            } else {
                map.push(None);
            }
        }
    }

    Zone::matrix("Keys", KEYBOARD_WIDTH, KEYBOARD_HEIGHT, map, led_names)
}

fn build_modes(kind: VirtualKind, direct: bool) -> Vec<ModeInfo> {
    let mut modes = Vec::with_capacity(5);

    if direct {
        modes.push(ModeInfo::new("Direct", ModeParams::default()));
    }

    modes.push(ModeInfo::new(
        "Static",
        ModeParams {
            speed: None,
            brightness: None,
            colors: 1..=1,
            directions: Vec::new(),
        },
    ));

    modes.push(ModeInfo::new(
        "Breathing",
        ModeParams {
            speed: Some(0..=100),
            brightness: None,
            colors: 1..=2,
            directions: Vec::new(),
        },
    ));

    modes.push(ModeInfo::new(
        "Rainbow",
        ModeParams {
            speed: Some(0..=100),
            brightness: None,
            colors: 0..=0,
            directions: vec![Direction::Left, Direction::Right],
        },
    ));

    if kind == VirtualKind::Keyboard {
        modes.push(ModeInfo::new(
            "Wave",
            ModeParams {
                speed: Some(0..=100),
                brightness: None,
                colors: 0..=0,
                directions: vec![
                    Direction::Left,
                    Direction::Right,
                    Direction::Up,
                    Direction::Down,
                ],
            },
        ));
    }

    modes
}

fn default_device_name(kind: VirtualKind, ordinal: usize) -> String {
    match kind {
        VirtualKind::Strip => {
            if ordinal == 0 {
                "Virtual LED Strip".to_owned()
            } else {
                format!("Virtual LED Strip {}", ordinal + 1)
            }
        }
        VirtualKind::Keyboard => {
            if ordinal == 0 {
                "Virtual Keyboard".to_owned()
            } else {
                format!("Virtual Keyboard {}", ordinal + 1)
            }
        }
        VirtualKind::Dram => format!("Virtual DRAM {}", ordinal + 1),
        VirtualKind::Mouse => {
            if ordinal == 0 {
                "Virtual Mouse".to_owned()
            } else {
                format!("Virtual Mouse {}", ordinal + 1)
            }
        }
        VirtualKind::Headset => {
            if ordinal == 0 {
                "Virtual Headset".to_owned()
            } else {
                format!("Virtual Headset {}", ordinal + 1)
            }
        }
        VirtualKind::System => {
            if ordinal == 0 {
                "Virtual PC".to_owned()
            } else {
                format!("Virtual PC {}", ordinal + 1)
            }
        }
        VirtualKind::Gpu => {
            if ordinal == 0 {
                "Virtual Graphics Card".to_owned()
            } else {
                format!("Virtual Graphics Card {}", ordinal + 1)
            }
        }
    }
}

/// Build and validate a [`DeviceInfo`] for a virtual candidate.
pub(crate) fn build_device_info(
    id: DeviceId,
    serial: String,
    ordinal: usize,
    spec: &VirtualDeviceSpec,
) -> Result<DeviceInfo> {
    let zones = match spec.kind {
        VirtualKind::Strip => {
            let leds = spec.leds.unwrap_or(STRIP_DEFAULT_LEDS);
            // The strip's default length is the length it was created with.
            vec![
                Zone::linear("Main", leds, Some(STRIP_MIN_LEDS..=STRIP_MAX_LEDS))?
                    .with_default_led_count(leds)?,
            ]
        }
        VirtualKind::Keyboard => vec![build_keyboard_zone(spec.layout.unwrap_or_default())?],
        VirtualKind::Dram => vec![Zone::linear("DIMM", DRAM_LEDS, None)?],
        VirtualKind::Mouse => vec![Zone::single("Logo")?],
        VirtualKind::Headset => vec![Zone::linear("Ear cups", 2, None)?],
        // A sensor device has no lights (not a lighting target).
        VirtualKind::System => Vec::new(),
        VirtualKind::Gpu => vec![Zone::single("Logo")?],
    };
    let lit = spec.kind != VirtualKind::System;
    let direct = spec.direct && lit;

    let mut caps = Caps::default();
    caps.direct = direct;
    caps.per_led = direct;
    caps.hardware_brightness = false;
    caps.resizable_zones = spec.kind == VirtualKind::Strip;
    caps.save_to_flash = spec.kind == VirtualKind::Keyboard;
    caps.hardware_modes = lit;
    caps.output_format = if spec.kind == VirtualKind::Strip {
        spec.format.unwrap_or(OutputFormat::Rgb)
    } else {
        OutputFormat::Rgb
    };

    let name = spec
        .name
        .clone()
        .unwrap_or_else(|| default_device_name(spec.kind, ordinal));
    let location = id.to_string();

    let info = DeviceInfo {
        id,
        kind: spec.kind.device_kind(),
        vendor: "Orlum".to_owned(),
        name,
        location,
        serial: Some(serial),
        zones,
        modes: if lit {
            build_modes(spec.kind, direct)
        } else {
            Vec::new()
        },
        caps,
        min_frame_interval: Duration::from_millis(spec.min_frame_interval_ms),
        keepalive_interval: spec.keepalive_ms.map(Duration::from_millis),
        model: None,
        firmware_version: super::props::firmware_for(spec.kind),
        properties: super::props::specs_for(spec.kind, spec.button_count()).0,
    };

    info.validate()?;
    Ok(info)
}

#[cfg(test)]
mod keyboard_layout_tests {
    use super::*;

    #[test]
    fn key_counts_per_layout() {
        for (layout, keys) in [
            (KeyboardLayout::Full, 104),
            (KeyboardLayout::Compact96, 98),
            (KeyboardLayout::Tkl, 87),
            (KeyboardLayout::Compact75, 82),
            (KeyboardLayout::Compact65, 67),
            (KeyboardLayout::Compact60, 61),
        ] {
            let zone = build_keyboard_zone(layout).unwrap();
            assert_eq!(zone.leds().len(), keys, "{layout:?}");
        }
    }

    #[test]
    fn tkl_has_no_numpad() {
        let zone = build_keyboard_zone(KeyboardLayout::Tkl).unwrap();
        assert!(zone.leds().iter().all(|l| !l.name.starts_with("Numpad")));
    }
}
