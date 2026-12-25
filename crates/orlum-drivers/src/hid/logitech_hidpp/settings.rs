// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Settings of a HID++ 2.0 device: pointer speed, report rate, scroll wheel, sidetone,
//! equalizer, keys and so on (openspec change add-logitech-razer-features).
//!
//! A HID++ device says itself which features it has, so there is no table of models. One
//! [`Block`] is one feature the device answered for; it publishes one or more properties. All
//! of them are written to the device's RAM and kept by the daemon, which sends them again
//! after a reconnect. Nothing here writes the device's flash.
//!
//! Protocol notes: docs/protocols/logitech.md

use orlum_core::property::ids;
use orlum_core::{
    Error, ParamValue, PropertyGroup, PropertyOption, PropertyPersistence, PropertySpec,
    PropertyUnit, Result,
};

use super::session::{self, PARAMS_LEN, Reply};
use crate::transport::Transport;

/// Feature ids used only for settings.
pub(crate) mod feature {
    pub(crate) const HOSTS_INFO: u16 = 0x1815;
    pub(crate) const BACKLIGHT2: u16 = 0x1982;
    pub(crate) const ANALOG_BUTTONS: u16 = 0x1B0C;
    pub(crate) const ADC_MEASUREMENT: u16 = 0x1F20;
    pub(crate) const SMART_SHIFT: u16 = 0x2110;
    pub(crate) const SMART_SHIFT_ENHANCED: u16 = 0x2111;
    pub(crate) const HIRES_WHEEL: u16 = 0x2121;
    pub(crate) const THUMB_WHEEL: u16 = 0x2150;
    pub(crate) const ADJUSTABLE_DPI: u16 = 0x2201;
    pub(crate) const EXTENDED_DPI: u16 = 0x2202;
    pub(crate) const POINTER_SPEED: u16 = 0x2205;
    pub(crate) const FN_INVERSION: u16 = 0x40A2;
    pub(crate) const FN_INVERSION_HOSTS: u16 = 0x40A3;
    pub(crate) const DISABLE_KEYS: u16 = 0x4521;
    pub(crate) const BRIGHTNESS: u16 = 0x8040;
    pub(crate) const REPORT_RATE: u16 = 0x8060;
    pub(crate) const EXTENDED_REPORT_RATE: u16 = 0x8061;
    pub(crate) const ONBOARD_PROFILES: u16 = 0x8100;
    pub(crate) const SIDETONE: u16 = 0x8300;
    pub(crate) const EQUALIZER: u16 = 0x8310;
}

/// 0x8100 modes.
const MODE_ONBOARD: u8 = 1;
const MODE_HOST: u8 = 2;
/// Values of `pointer.settings_source`.
const SOURCE_DEVICE: &str = "device";
const SOURCE_SOFTWARE: &str = "software";

/// 0x8061 report rates, by bit and by value.
const EXTENDED_RATES: [u32; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
/// Highest free-spin threshold; the wheel stays in steps there.
const SMART_SHIFT_MAX: u8 = 50;
/// What the wheel gets for "never spin freely".
const SMART_SHIFT_NEVER: u8 = 0xFF;
const WHEEL_FREE_SPIN: &str = "free_spin";
const WHEEL_RATCHET: &str = "ratchet";
/// 0x2121 mode bit: reverse the scroll direction.
const WHEEL_INVERT: u8 = 0x04;
/// 0x2205 pointer speed: 256 is 100 %.
const POINTER_SPEED_RAW: (u16, u16) = (0x002E, 0x01FF);
/// Prefix of a 0x8310 band write.
const EQ_WRITE: u8 = 0x02;
/// 0x4521 keys by mask bit.
const DISABLED_KEYS: [(u8, &str, &str); 5] = [
    (0x01, "keys.disable_caps_lock", "Turn off Caps Lock"),
    (0x02, "keys.disable_num_lock", "Turn off Num Lock"),
    (0x04, "keys.disable_scroll_lock", "Turn off Scroll Lock"),
    (0x08, "keys.disable_insert", "Turn off Insert"),
    (0x10, "keys.disable_windows", "Turn off the Windows key"),
];
/// 0x2202 lift-off distances by value.
const LIFT_OFF: [(u8, &str, &str); 3] = [
    (0, "low", "Low"),
    (1, "medium", "Medium"),
    (2, "high", "High"),
];
/// 0x1982 backlight modes: (value, name, label).
const BACKLIGHT_OFF: &str = "off";
const BACKLIGHT_MODES: [(u8, &str, &str); 3] = [
    (0, "on", "On"),
    (1, "automatic", "Automatic"),
    (3, "manual", "Manual"),
];
const BACKLIGHT_MANUAL: u8 = 3;

const ASLEEP_HINT: &str = "It may be asleep, switched off or out of range. Wake it and try again.";

type Params = [u8; PARAMS_LEN];

/// One device on one transport.
pub(crate) struct Link<'a> {
    pub t: &'a mut dyn Transport,
    pub device: u8,
}

impl Link<'_> {
    /// `None` when the device answers with an error. A device that does not answer at all is
    /// an error.
    fn ask(&mut self, index: u8, function: u8, params: &[u8]) -> Result<Option<Params>> {
        match session::request(self.t, self.device, index, function, params)? {
            Reply::Ok(p) => Ok(Some(p)),
            Reply::Timeout => Err(no_answer()),
            reply => {
                tracing::debug!(
                    bus = "hid",
                    driver = super::DRIVER,
                    index,
                    function,
                    ?reply,
                    "HID++ request refused"
                );
                Ok(None)
            }
        }
    }

    /// Read before a write: every failure is an error.
    fn get(&mut self, index: u8, function: u8, params: &[u8]) -> Result<Params> {
        self.ask(index, function, params)?
            .ok_or_else(|| Error::device_io("the device refused to read its current setting"))
    }

    fn set(&mut self, index: u8, function: u8, params: &[u8]) -> Result<()> {
        match session::request(self.t, self.device, index, function, params)? {
            Reply::Ok(_) => Ok(()),
            Reply::Timeout => Err(no_answer()),
            Reply::Error20(code) => Err(refused(session::error20_name(code), code)),
            Reply::Error10(code) => Err(refused(session::error10_name(code), code)),
        }
    }

    /// The index and version of a feature, when the device has it.
    fn feature(&mut self, id: u16) -> Result<Option<(u8, u8)>> {
        Ok(self
            .ask(0x00, 0, &id.to_be_bytes())?
            .filter(|p| p[0] != 0)
            .map(|p| (p[0], p[2])))
    }
}

fn no_answer() -> Error {
    Error::device_io("the device did not answer").with_hint(ASLEEP_HINT)
}

fn refused(name: &str, code: u8) -> Error {
    Error::device_io(format!(
        "the device refused the setting (HID++ error 0x{code:02X}, {name})"
    ))
}

/// A run of evenly spaced DPI values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DpiSpan {
    first: u16,
    last: u16,
    step: u16,
}

/// The DPI values a sensor accepts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct DpiList(Vec<DpiSpan>);

impl DpiList {
    /// Parse the 0x2201 / 0x2202 list: BE16 values, 0 at the end. A value with the top three
    /// bits set is a step: the values run from the one before it to the one after it.
    fn parse(bytes: &[u8]) -> Self {
        let mut spans: Vec<DpiSpan> = Vec::new();
        let mut words = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair));
        while let Some(word) = words.next().filter(|w| *w != 0) {
            if word >> 13 != 0b111 {
                spans.push(DpiSpan {
                    first: word,
                    last: word,
                    step: 1,
                });
                continue;
            }
            let step = word & 0x1FFF;
            let (Some(from), Some(last)) = (spans.last().map(|s| s.last), words.next()) else {
                break;
            };
            if step == 0 || last <= from {
                break;
            }
            spans.push(DpiSpan {
                first: from,
                last,
                step,
            });
        }
        Self(spans)
    }

    fn range(&self) -> Option<(u16, u16)> {
        let min = self.0.iter().map(|s| s.first).min()?;
        let max = self.0.iter().map(|s| s.last).max()?;
        Some((min, max))
    }

    /// The largest step that reaches every value from the lowest one.
    fn step(&self) -> u16 {
        let min = self.range().map_or(0, |r| r.0);
        let step = self.0.iter().fold(0, |g, s| {
            let own = if s.first == s.last { 0 } else { s.step };
            gcd(gcd(g, own), s.first - min)
        });
        step.max(1)
    }

    /// The accepted value closest to `dpi`.
    fn nearest(&self, dpi: u16) -> u16 {
        self.0
            .iter()
            .map(|s| {
                let inside = dpi.clamp(s.first, s.last);
                let steps = (inside - s.first + s.step / 2) / s.step;
                s.first
                    .saturating_add(steps.saturating_mul(s.step))
                    .min(s.last)
            })
            .min_by_key(|v| v.abs_diff(dpi))
            .unwrap_or(dpi)
    }
}

fn gcd(a: u16, b: u16) -> u16 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// What a [`Block`] does with its feature.
#[derive(Debug, Clone, PartialEq)]
enum Kind {
    /// 0x8100: does the mouse use its own profile, or what software sets?
    Source,
    /// 0x2201.
    Dpi(DpiList),
    /// 0x2202: `y` = separate vertical speed, `lift_off` = lift-off distance.
    ExtendedDpi {
        list: DpiList,
        y: bool,
        lift_off: bool,
    },
    /// 0x8060: milliseconds.
    Rate,
    /// 0x8061: an index into [`EXTENDED_RATES`].
    ExtendedRate,
    /// 0x2110 and 0x2111: function numbers of get and set.
    SmartShift { get: u8, set: u8 },
    /// 0x2121.
    Wheel,
    /// 0x2150.
    ThumbWheel,
    /// 0x2205.
    PointerSpeed,
    /// 0x8300.
    Sidetone,
    /// 0x8310 with this many bands.
    Equalizer(usize),
    /// 0x1F20 version 2.
    AutoOff,
    /// 0x8040: `switch` = can be turned off, `min` = lowest level when on.
    Brightness { switch: bool, min: u16 },
    /// 0x1982: `manual` = has a level the user can set.
    Backlight { manual: bool },
    /// 0x40A2.
    FnKeys,
    /// 0x40A3, for this host.
    FnKeysOfHost(u8),
    /// 0x4521.
    DisableKeys,
    /// 0x1B0C.
    AnalogButtons,
}

/// One feature with settings.
#[derive(Debug, Clone, PartialEq)]
struct Block {
    index: u8,
    kind: Kind,
    specs: Vec<PropertySpec>,
}

/// A block and what it publishes, before it has a feature index.
type Found = Option<(Kind, Vec<PropertySpec>)>;
type Probe = fn(&mut Link<'_>, u8, u8) -> Result<Found>;

/// The features to look for, best one first within a group: once one of a group works, the
/// others are not asked for. Writes run in this order too, so the source comes first.
const PROBES: &[&[(u16, Probe)]] = &[
    &[(feature::ONBOARD_PROFILES, probe_source)],
    &[
        (feature::EXTENDED_DPI, probe_extended_dpi),
        (feature::ADJUSTABLE_DPI, probe_dpi),
    ],
    &[
        (feature::EXTENDED_REPORT_RATE, probe_extended_rate),
        (feature::REPORT_RATE, probe_rate),
    ],
    &[
        (feature::SMART_SHIFT_ENHANCED, probe_smart_shift_enhanced),
        (feature::SMART_SHIFT, probe_smart_shift),
    ],
    &[(feature::HIRES_WHEEL, probe_wheel)],
    &[(feature::THUMB_WHEEL, probe_thumb_wheel)],
    &[(feature::POINTER_SPEED, probe_pointer_speed)],
    &[(feature::ANALOG_BUTTONS, probe_analog)],
    &[(feature::SIDETONE, probe_sidetone)],
    &[(feature::EQUALIZER, probe_equalizer)],
    &[(feature::ADC_MEASUREMENT, probe_auto_off)],
    &[
        (feature::BRIGHTNESS, probe_brightness),
        (feature::BACKLIGHT2, probe_backlight),
    ],
    &[
        (feature::FN_INVERSION_HOSTS, probe_fn_keys_of_host),
        (feature::FN_INVERSION, probe_fn_keys),
    ],
    &[(feature::DISABLE_KEYS, probe_disable_keys)],
];

fn saved(spec: PropertySpec) -> PropertySpec {
    spec.writable(PropertyPersistence::Daemon)
}

fn switch(id: &str, group: PropertyGroup, label: &str) -> PropertySpec {
    saved(PropertySpec::boolean(id, group, label))
}

fn number(id: &str, group: PropertyGroup, label: &str, min: f64, max: f64) -> PropertySpec {
    saved(PropertySpec::number(id, group, label, min, max))
}

fn choice(id: &str, group: PropertyGroup, label: &str, options: &[(&str, &str)]) -> PropertySpec {
    let options = options
        .iter()
        .map(|(value, label)| PropertyOption::new(*value, *label))
        .collect();
    saved(PropertySpec::enumeration(id, group, label, options))
}

fn probe_source(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    if link.ask(index, 2, &[])?.is_none() {
        return Ok(None);
    }
    let spec = choice(
        ids::POINTER_SETTINGS_SOURCE,
        PropertyGroup::Pointer,
        "Use settings from",
        &[
            (SOURCE_DEVICE, "The mouse's own memory"),
            (SOURCE_SOFTWARE, "Orlum"),
        ],
    )
    .with_hint(
        "Choose Orlum to change pointer speed and polling rate here. \
         Button changes saved in the mouse are not used meanwhile.",
    );
    Ok(Some((Kind::Source, vec![spec])))
}

fn dpi_spec(list: &DpiList) -> Option<PropertySpec> {
    let (min, max) = list.range()?;
    let spec = number(
        ids::POINTER_DPI,
        PropertyGroup::Pointer,
        "Pointer speed",
        f64::from(min),
        f64::from(max),
    );
    Some(
        spec.with_unit(PropertyUnit::Dpi)
            .with_step(f64::from(list.step())),
    )
}

fn probe_dpi(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    // [sensor, list...]
    let Some([_, bytes @ ..]) = link.ask(index, 1, &[0])? else {
        return Ok(None);
    };
    let list = DpiList::parse(&bytes);
    Ok(dpi_spec(&list).map(|spec| (Kind::Dpi(list), vec![spec])))
}

fn probe_extended_dpi(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    /// The list takes one or two replies on every known sensor.
    const MAX_PAGES: u8 = 16;
    // getSensorCapabilities: [sensor, DPI levels, flags].
    let Some([_, _, flags, ..]) = link.ask(index, 1, &[0])? else {
        return Ok(None);
    };
    let (y, lift_off) = (flags & 0x01 != 0, flags & 0x02 != 0);
    // getSensorDpiRanges: [sensor, direction, page, list...].
    let mut bytes = Vec::new();
    for page in 0..MAX_PAGES {
        let Some([_, _, _, part @ ..]) = link.ask(index, 2, &[0, 0, page])? else {
            return Ok(None);
        };
        bytes.extend_from_slice(&part);
        if part.ends_with(&[0, 0]) {
            break;
        }
    }
    let list = DpiList::parse(&bytes);
    let Some(spec) = dpi_spec(&list) else {
        return Ok(None);
    };
    let mut specs = vec![spec];
    if lift_off {
        let options = LIFT_OFF.map(|(_, value, label)| (value, label));
        specs.push(
            choice(
                ids::POINTER_LIFT_OFF,
                PropertyGroup::Pointer,
                "Lift-off distance",
                &options,
            )
            .with_hint("How high you can lift the mouse before it stops tracking."),
        );
    }
    Ok(Some((Kind::ExtendedDpi { list, y, lift_off }, specs)))
}

fn rate_spec(rates: &[u32]) -> Option<PropertySpec> {
    if rates.is_empty() {
        return None;
    }
    let options = rates
        .iter()
        .map(|hz| PropertyOption::new(hz.to_string(), format!("{hz} Hz")))
        .collect();
    Some(saved(PropertySpec::enumeration(
        ids::POINTER_POLLING_RATE_HZ,
        PropertyGroup::Pointer,
        "Polling rate",
        options,
    )))
}

fn probe_rate(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    // Bit n: the device can report every n + 1 ms.
    let Some([mask, ..]) = link.ask(index, 0, &[])? else {
        return Ok(None);
    };
    let rates: Vec<u32> = (0..8u32)
        .rev()
        .filter(|bit| mask >> bit & 1 != 0)
        .map(|bit| 1000 / (bit + 1))
        .collect();
    Ok(rate_spec(&rates).map(|spec| (Kind::Rate, vec![spec])))
}

fn probe_extended_rate(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    // getActualReportRateList: what the present connection can do.
    let Some([hi, lo, ..]) = link.ask(index, 1, &[])? else {
        return Ok(None);
    };
    let mask = u16::from_be_bytes([hi, lo]);
    let rates: Vec<u32> = EXTENDED_RATES
        .iter()
        .enumerate()
        .filter(|(bit, _)| mask >> bit & 1 != 0)
        .map(|(_, hz)| *hz)
        .collect();
    Ok(rate_spec(&rates).map(|spec| (Kind::ExtendedRate, vec![spec])))
}

fn wheel_specs() -> Vec<PropertySpec> {
    vec![
        choice(
            ids::POINTER_WHEEL_MODE,
            PropertyGroup::Pointer,
            "Scroll wheel",
            &[
                (WHEEL_RATCHET, "In steps"),
                (WHEEL_FREE_SPIN, "Spins freely"),
            ],
        ),
        number(
            ids::POINTER_WHEEL_FREE_SPIN_AT,
            PropertyGroup::Pointer,
            "Spin freely when scrolled fast",
            1.0,
            f64::from(SMART_SHIFT_MAX),
        )
        .with_step(1.0)
        .with_hint("How fast you have to scroll. The highest value keeps the wheel in steps."),
    ]
}

fn probe_smart_shift(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    Ok(link
        .ask(index, 0, &[])?
        .map(|_| (Kind::SmartShift { get: 0, set: 1 }, wheel_specs())))
}

fn probe_smart_shift_enhanced(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    let Some([flags, ..]) = link.ask(index, 0, &[])? else {
        return Ok(None);
    };
    let mut specs = wheel_specs();
    if flags & 0x01 != 0 {
        specs.push(
            number(
                ids::POINTER_WHEEL_FORCE,
                PropertyGroup::Pointer,
                "Force of the wheel's steps",
                1.0,
                100.0,
            )
            .with_step(1.0)
            .with_unit(PropertyUnit::Percent),
        );
    }
    Ok(Some((Kind::SmartShift { get: 1, set: 2 }, specs)))
}

fn probe_wheel(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    Ok(link.ask(index, 1, &[])?.map(|_| {
        let spec = switch(
            ids::POINTER_WHEEL_INVERTED,
            PropertyGroup::Pointer,
            "Reverse scroll direction",
        );
        (Kind::Wheel, vec![spec])
    }))
}

fn probe_thumb_wheel(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    Ok(link.ask(index, 1, &[])?.map(|_| {
        let spec = switch(
            ids::POINTER_THUMB_WHEEL_INVERTED,
            PropertyGroup::Pointer,
            "Reverse the thumb wheel",
        );
        (Kind::ThumbWheel, vec![spec])
    }))
}

fn probe_pointer_speed(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    Ok(link.ask(index, 0, &[])?.map(|_| {
        let spec = number(
            ids::POINTER_SPEED,
            PropertyGroup::Pointer,
            "Pointer speed",
            20.0,
            195.0,
        )
        .with_step(5.0)
        .with_unit(PropertyUnit::Percent);
        (Kind::PointerSpeed, vec![spec])
    }))
}

fn probe_analog(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    /// The feature reports a third button that cannot be changed.
    const BUTTONS: [(u32, &str); 2] = [(1, "Left button"), (2, "Right button")];
    // [flags, buttons, most actuation, most rapid trigger, most haptics]; the levels sit in
    // bits 2..7.
    let Some([_, count, actuation, rapid, haptics, ..]) = link.ask(index, 0, &[])? else {
        return Ok(None);
    };
    let mut specs = Vec::new();
    for (n, button) in BUTTONS.iter().take(usize::from(count)) {
        let mut level = |name: &str, label: &str, min: u8, most: u8, hint: &str| {
            let most = most >> 2;
            if most > min {
                specs.push(
                    number(
                        &format!("buttons.{n}.{name}"),
                        PropertyGroup::Buttons,
                        &format!("{button}: {label}"),
                        f64::from(min),
                        f64::from(most),
                    )
                    .with_step(1.0)
                    .with_hint(hint),
                );
            }
        };
        level(
            "actuation",
            "press depth",
            1,
            actuation,
            "How far you press before it clicks. 1 is the lightest touch.",
        );
        level(
            "rapid_trigger",
            "rapid trigger",
            1,
            rapid,
            "How far the button must come up before you can click again.",
        );
        level(
            "haptics",
            "click feel",
            0,
            haptics,
            "How strong the click feels. 0 is no click.",
        );
    }
    Ok((!specs.is_empty()).then_some((Kind::AnalogButtons, specs)))
}

fn probe_sidetone(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    Ok(link.ask(index, 0, &[])?.map(|_| {
        let spec = number(
            ids::AUDIO_SIDETONE_LEVEL,
            PropertyGroup::Audio,
            "Sidetone level",
            0.0,
            100.0,
        )
        .with_step(1.0)
        .with_unit(PropertyUnit::Percent);
        (Kind::Sidetone, vec![spec])
    }))
}

fn probe_equalizer(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    /// Frequencies per getFrequencies reply.
    const PER_PAGE: usize = 7;
    // [bands, range in dB, -, lowest, highest]; 0 for the last two means minus / plus range.
    let Some([count, range, _, low, high, ..]) = link.ask(index, 0, &[])? else {
        return Ok(None);
    };
    let bands = usize::from(count);
    if bands == 0 || bands >= PARAMS_LEN {
        return Ok(None);
    }
    let signed = |v: u8| f64::from(v.cast_signed());
    let min = if low == 0 {
        -f64::from(range)
    } else {
        signed(low)
    };
    let max = if high == 0 {
        f64::from(range)
    } else {
        signed(high)
    };
    if min >= max {
        return Ok(None);
    }
    let mut specs = Vec::with_capacity(bands);
    let mut band = 0u8;
    while specs.len() < bands {
        let Some([_, freqs @ ..]) = link.ask(index, 1, &[band])? else {
            return Ok(None);
        };
        for hz in freqs
            .as_chunks::<2>()
            .0
            .iter()
            .take(PER_PAGE.min(bands - specs.len()))
        {
            let hz = u16::from_be_bytes(*hz);
            band += 1;
            specs.push(
                number(
                    &ids::eq_band(u32::from(band)),
                    PropertyGroup::Audio,
                    &format!("{hz} Hz"),
                    min,
                    max,
                )
                .with_step(1.0)
                .with_unit(PropertyUnit::Db),
            );
        }
    }
    Ok(Some((Kind::Equalizer(bands), specs)))
}

fn probe_auto_off(link: &mut Link<'_>, index: u8, version: u8) -> Result<Found> {
    // Version 1 only measures the battery.
    if version < 2 || link.ask(index, 1, &[])?.is_none() {
        return Ok(None);
    }
    let spec = number(
        ids::POWER_AUTO_OFF_MINUTES,
        PropertyGroup::Power,
        "Turn off when not used",
        0.0,
        f64::from(u8::MAX),
    )
    .with_step(1.0)
    .with_unit(PropertyUnit::Minutes)
    .with_hint("0 never turns it off.");
    Ok(Some((Kind::AutoOff, vec![spec])))
}

fn probe_brightness(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    // getInfo: [highest (BE16), steps, capabilities, lowest (BE16)].
    let Some([hi, lo, _, caps, min_hi, min_lo, ..]) = link.ask(index, 0, &[])? else {
        return Ok(None);
    };
    let max = u16::from_be_bytes([hi, lo]);
    let min = u16::from_be_bytes([min_hi, min_lo]);
    let switch = caps & 0x04 != 0;
    let lowest = if switch { 0 } else { min };
    if lowest >= max {
        return Ok(None);
    }
    let mut spec = number(
        ids::LIGHTING_BRIGHTNESS,
        PropertyGroup::Lighting,
        "Brightness of the lights",
        f64::from(lowest),
        f64::from(max),
    )
    .with_step(1.0);
    if max == 100 {
        spec = spec.with_unit(PropertyUnit::Percent);
    }
    Ok(Some((Kind::Brightness { switch, min }, vec![spec])))
}

fn probe_backlight(link: &mut Link<'_>, index: u8, version: u8) -> Result<Found> {
    /// Capability bits: follows the room light, has a level that stays.
    const AUTOMATIC: u8 = 0x08;
    const PERMANENT: u8 = 0x20;
    let Some([_, _, caps, ..]) = link.ask(index, 0, &[])? else {
        return Ok(None);
    };
    let mut options = vec![(BACKLIGHT_OFF, "Off")];
    for (mode, value, label) in BACKLIGHT_MODES {
        let has = match mode {
            1 => caps & AUTOMATIC != 0,
            BACKLIGHT_MANUAL => caps & PERMANENT != 0,
            _ => caps & (AUTOMATIC | PERMANENT) == 0,
        };
        if has {
            options.push((value, label));
        }
    }
    let mut specs = vec![choice(
        ids::LIGHTING_BACKLIGHT_MODE,
        PropertyGroup::Lighting,
        "Backlight",
        &options,
    )];
    let mut manual = false;
    if version >= 3
        && caps & PERMANENT != 0
        && let Some([levels, ..]) = link.ask(index, 2, &[])?
        && levels > 1
    {
        manual = true;
        specs.push(
            number(
                ids::LIGHTING_BRIGHTNESS,
                PropertyGroup::Lighting,
                "Backlight level",
                0.0,
                f64::from(levels - 1),
            )
            .with_step(1.0)
            .with_hint("Setting a level turns automatic brightness off."),
        );
    }
    Ok(Some((Kind::Backlight { manual }, specs)))
}

fn fn_keys_spec() -> PropertySpec {
    switch(
        ids::KEYS_MEDIA_FIRST,
        PropertyGroup::Keys,
        "Media keys without Fn",
    )
    .with_hint("The top row does volume, playback and so on. Hold Fn for F1 to F12.")
}

fn probe_fn_keys_of_host(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    /// "The host in use", where the device cannot name it.
    const CURRENT: u8 = 0xFF;
    // Some keyboards mishandle 0xFF here, so name the host when they can tell.
    let host = match link.feature(feature::HOSTS_INFO)? {
        Some((hosts, _)) => link.ask(hosts, 0, &[])?.map_or(CURRENT, |p| p[3]),
        None => CURRENT,
    };
    Ok(link
        .ask(index, 0, &[host])?
        .map(|_| (Kind::FnKeysOfHost(host), vec![fn_keys_spec()])))
}

fn probe_fn_keys(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    Ok(link
        .ask(index, 0, &[])?
        .map(|_| (Kind::FnKeys, vec![fn_keys_spec()])))
}

fn probe_disable_keys(link: &mut Link<'_>, index: u8, _version: u8) -> Result<Found> {
    let Some([mask, ..]) = link.ask(index, 0, &[])? else {
        return Ok(None);
    };
    let specs: Vec<PropertySpec> = DISABLED_KEYS
        .iter()
        .filter(|(bit, ..)| mask & bit != 0)
        .map(|(_, id, label)| switch(id, PropertyGroup::Keys, label))
        .collect();
    Ok((!specs.is_empty()).then_some((Kind::DisableKeys, specs)))
}

/// Values as they come from a read.
type Values = Vec<(String, ParamValue)>;

/// The values of one block in a write.
struct Wanted<'a>(&'a [(String, ParamValue)]);

impl Wanted<'_> {
    fn value(&self, id: &str) -> Option<&ParamValue> {
        self.0.iter().find(|(k, _)| k == id).map(|(_, v)| v)
    }

    fn number(&self, id: &str) -> Option<f64> {
        match self.value(id)? {
            ParamValue::Number(v) => Some(*v),
            _ => None,
        }
    }

    /// A number that fits a byte (the engine checked the range).
    fn byte(&self, id: &str) -> Option<u8> {
        self.number(id).and_then(|v| u8::try_from(to_u16(v)).ok())
    }

    fn switch(&self, id: &str) -> Option<bool> {
        match self.value(id)? {
            ParamValue::Bool(v) => Some(*v),
            _ => None,
        }
    }

    fn choice(&self, id: &str) -> Option<&str> {
        match self.value(id)? {
            ParamValue::Enum(v) => Some(v),
            _ => None,
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to the range of u16 first"
)]
fn to_u16(v: f64) -> u16 {
    v.round().clamp(0.0, f64::from(u16::MAX)) as u16
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped to the range of i8 first"
)]
fn to_i8(v: f64) -> i8 {
    v.round().clamp(f64::from(i8::MIN), f64::from(i8::MAX)) as i8
}

fn num(id: &str, v: impl Into<f64>) -> (String, ParamValue) {
    (id.to_owned(), ParamValue::Number(v.into()))
}

fn flag(id: &str, v: bool) -> (String, ParamValue) {
    (id.to_owned(), ParamValue::Bool(v))
}

fn pick(id: &str, v: impl Into<String>) -> (String, ParamValue) {
    (id.to_owned(), ParamValue::Enum(v.into()))
}

/// The current 0x2201 / 0x2202 value, or the default when the device is on its default.
fn dpi_or_default(current: [u8; 2], default: [u8; 2]) -> u16 {
    match u16::from_be_bytes(current) {
        0 => u16::from_be_bytes(default),
        dpi => dpi,
    }
}

impl Block {
    fn publishes(&self, id: &str) -> bool {
        self.specs.iter().any(|s| s.id == id)
    }

    /// Read every property of the block. An empty list: the device refused.
    fn read(&self, link: &mut Link<'_>) -> Result<Values> {
        let i = self.index;
        let (function, params): (u8, &[u8]) = match &self.kind {
            Kind::Source | Kind::ExtendedRate => (2, &[]),
            Kind::Dpi(_) | Kind::Equalizer(_) => (2, &[0]),
            Kind::ExtendedDpi { .. } => (5, &[0]),
            Kind::SmartShift { get, .. } => (*get, &[]),
            Kind::Rate | Kind::Wheel | Kind::ThumbWheel | Kind::AutoOff => (1, &[]),
            Kind::Brightness { switch, .. } => {
                if *switch
                    && let Some([on, ..]) = link.ask(i, 3, &[])?
                    && on & 1 == 0
                {
                    return Ok(vec![num(ids::LIGHTING_BRIGHTNESS, 0)]);
                }
                (1, &[])
            }
            Kind::PointerSpeed | Kind::Sidetone | Kind::Backlight { .. } | Kind::FnKeys => (0, &[]),
            Kind::FnKeysOfHost(host) => (0, std::slice::from_ref(host)),
            Kind::DisableKeys => (1, &[]),
            Kind::AnalogButtons => return self.read_analog(link),
        };
        let Some(p) = link.ask(i, function, params)? else {
            return Ok(Vec::new());
        };
        Ok(self.decode(&p))
    }

    fn decode(&self, p: &Params) -> Values {
        match &self.kind {
            Kind::Source => {
                let source = if p[0] == MODE_HOST {
                    SOURCE_SOFTWARE
                } else {
                    SOURCE_DEVICE
                };
                vec![pick(ids::POINTER_SETTINGS_SOURCE, source)]
            }
            Kind::Dpi(_) => {
                let dpi = dpi_or_default([p[1], p[2]], [p[3], p[4]]);
                vec![num(ids::POINTER_DPI, dpi)]
            }
            // [sensor, X, default X, Y, default Y (each BE16), lift-off distance].
            Kind::ExtendedDpi { lift_off, .. } => {
                let dpi = dpi_or_default([p[1], p[2]], [p[3], p[4]]);
                let mut out = vec![num(ids::POINTER_DPI, dpi)];
                if *lift_off && let Some((_, name, _)) = LIFT_OFF.iter().find(|l| l.0 == p[9]) {
                    out.push(pick(ids::POINTER_LIFT_OFF, *name));
                }
                out
            }
            Kind::Rate => match 1000u32.checked_div(u32::from(p[0])) {
                Some(hz) => vec![pick(ids::POINTER_POLLING_RATE_HZ, hz.to_string())],
                None => Vec::new(),
            },
            Kind::ExtendedRate => EXTENDED_RATES
                .get(usize::from(p[0]))
                .map(|hz| pick(ids::POINTER_POLLING_RATE_HZ, hz.to_string()))
                .into_iter()
                .collect(),
            // [mode, threshold, force].
            Kind::SmartShift { .. } => {
                let mode = if p[0] == 1 {
                    WHEEL_FREE_SPIN
                } else {
                    WHEEL_RATCHET
                };
                let mut out = vec![
                    pick(ids::POINTER_WHEEL_MODE, mode),
                    num(
                        ids::POINTER_WHEEL_FREE_SPIN_AT,
                        p[1].clamp(1, SMART_SHIFT_MAX),
                    ),
                ];
                if self.publishes(ids::POINTER_WHEEL_FORCE) {
                    out.push(num(ids::POINTER_WHEEL_FORCE, p[2].clamp(1, 100)));
                }
                out
            }
            Kind::Wheel => vec![flag(ids::POINTER_WHEEL_INVERTED, p[0] & WHEEL_INVERT != 0)],
            Kind::ThumbWheel => vec![flag(ids::POINTER_THUMB_WHEEL_INVERTED, p[1] & 1 != 0)],
            Kind::PointerSpeed => {
                let raw = f64::from(u16::from_be_bytes([p[0], p[1]]));
                vec![num(ids::POINTER_SPEED, (raw * 100.0 / 256.0).round())]
            }
            Kind::Sidetone => vec![num(ids::AUDIO_SIDETONE_LEVEL, p[0].min(100))],
            Kind::Equalizer(bands) => (1u32..)
                .zip(p.iter().take(*bands))
                .map(|(n, v)| num(&ids::eq_band(n), v.cast_signed()))
                .collect(),
            Kind::AutoOff => vec![num(ids::POWER_AUTO_OFF_MINUTES, p[0])],
            Kind::Brightness { .. } => {
                vec![num(
                    ids::LIGHTING_BRIGHTNESS,
                    u16::from_be_bytes([p[0], p[1]]),
                )]
            }
            Kind::Backlight { manual } => {
                let mode = if p[0] == 0 {
                    Some(BACKLIGHT_OFF)
                } else {
                    let mode = p[1] >> 3 & 0x03;
                    BACKLIGHT_MODES.iter().find(|m| m.0 == mode).map(|m| m.1)
                };
                let mut out: Values = mode
                    .map(|m| pick(ids::LIGHTING_BACKLIGHT_MODE, m))
                    .into_iter()
                    .collect();
                if *manual {
                    out.push(num(ids::LIGHTING_BRIGHTNESS, p[5]));
                }
                out
            }
            Kind::FnKeys => vec![flag(ids::KEYS_MEDIA_FIRST, p[0] & 1 != 0)],
            Kind::FnKeysOfHost(_) => vec![flag(ids::KEYS_MEDIA_FIRST, p[1] & 1 != 0)],
            Kind::DisableKeys => DISABLED_KEYS
                .iter()
                .filter(|(_, id, _)| self.publishes(id))
                .map(|(bit, id, _)| flag(id, p[0] & bit != 0))
                .collect(),
            Kind::AnalogButtons => Vec::new(),
        }
    }

    fn read_analog(&self, link: &mut Link<'_>) -> Result<Values> {
        let mut out = Vec::new();
        for button in 0..2u8 {
            let n = button + 1;
            if !self.publishes(&format!("buttons.{n}.actuation")) {
                continue;
            }
            let Some([_, actuation, rapid, haptics, ..]) = link.ask(self.index, 2, &[button])?
            else {
                continue;
            };
            for (name, raw) in [
                ("actuation", actuation),
                ("rapid_trigger", rapid),
                ("haptics", haptics),
            ] {
                let id = format!("buttons.{n}.{name}");
                if self.publishes(&id) {
                    out.push(num(&id, raw >> 2));
                }
            }
        }
        Ok(out)
    }

    /// Send the values of this block. Settings that share a request keep what is not named.
    fn write(&self, link: &mut Link<'_>, values: &[(String, ParamValue)]) -> Result<()> {
        let i = self.index;
        let want = Wanted(values);
        match &self.kind {
            Kind::Source => {
                let software = want.choice(ids::POINTER_SETTINGS_SOURCE) == Some(SOURCE_SOFTWARE);
                link.set(i, 1, &[if software { MODE_HOST } else { MODE_ONBOARD }])
            }
            Kind::Dpi(list) => {
                let Some(dpi) = want.number(ids::POINTER_DPI) else {
                    return Ok(());
                };
                let [hi, lo] = list.nearest(to_u16(dpi)).to_be_bytes();
                link.set(i, 3, &[0, hi, lo])
            }
            Kind::ExtendedDpi { list, y, lift_off } => {
                let now = link.get(i, 5, &[0])?;
                let mut x = [now[1], now[2]];
                let mut vertical = [now[5], now[6]];
                let mut lift = now[9];
                if let Some(dpi) = want.number(ids::POINTER_DPI) {
                    x = list.nearest(to_u16(dpi)).to_be_bytes();
                    vertical = x;
                }
                if let Some(name) = want.choice(ids::POINTER_LIFT_OFF)
                    && let Some((value, ..)) = LIFT_OFF.iter().find(|l| l.1 == name)
                {
                    lift = *value;
                }
                if !y {
                    vertical = [0, 0];
                }
                if !lift_off {
                    lift = 0;
                }
                link.set(i, 6, &[0, x[0], x[1], vertical[0], vertical[1], lift])
            }
            Kind::Rate | Kind::ExtendedRate => {
                let Some(hz) = want
                    .choice(ids::POINTER_POLLING_RATE_HZ)
                    .and_then(|v| v.parse::<u32>().ok())
                else {
                    return Ok(());
                };
                let (function, value) = if self.kind == Kind::Rate {
                    (2, (1..=8u8).find(|ms| 1000 / u32::from(*ms) == hz))
                } else {
                    let at = (0u8..).zip(EXTENDED_RATES).find(|(_, r)| *r == hz);
                    (3, at.map(|(n, _)| n))
                };
                let value = value.ok_or_else(|| {
                    Error::invalid_params(format!("{hz} Hz is not a rate of this device"))
                })?;
                link.set(i, function, &[value])
            }
            Kind::SmartShift { get, set } => {
                // 0 leaves a field alone, but some mice only take the force with the mode.
                let mode = match want.choice(ids::POINTER_WHEEL_MODE) {
                    Some(WHEEL_FREE_SPIN) => 1,
                    Some(_) => 2,
                    None => link.get(i, *get, &[])?[0],
                };
                let threshold = match want.byte(ids::POINTER_WHEEL_FREE_SPIN_AT) {
                    Some(v) if v >= SMART_SHIFT_MAX => SMART_SHIFT_NEVER,
                    Some(v) => v,
                    None => 0,
                };
                let force = want.byte(ids::POINTER_WHEEL_FORCE).unwrap_or(0);
                link.set(i, *set, &[mode, threshold, force])
            }
            Kind::Wheel => {
                let mode = link.get(i, 1, &[])?[0];
                let invert = want.switch(ids::POINTER_WHEEL_INVERTED) == Some(true);
                let bit = if invert { WHEEL_INVERT } else { 0 };
                link.set(i, 2, &[mode & !WHEEL_INVERT | bit])
            }
            Kind::ThumbWheel => {
                let mode = link.get(i, 1, &[])?[0];
                let invert = want.switch(ids::POINTER_THUMB_WHEEL_INVERTED) == Some(true);
                link.set(i, 2, &[mode, u8::from(invert)])
            }
            Kind::PointerSpeed => {
                let Some(percent) = want.number(ids::POINTER_SPEED) else {
                    return Ok(());
                };
                let (min, max) = POINTER_SPEED_RAW;
                let raw = to_u16(percent * 256.0 / 100.0).clamp(min, max);
                link.set(i, 1, &raw.to_be_bytes())
            }
            Kind::Sidetone => {
                let Some(level) = want.byte(ids::AUDIO_SIDETONE_LEVEL) else {
                    return Ok(());
                };
                link.set(i, 1, &[level])
            }
            Kind::Equalizer(bands) => {
                // All bands go in one request.
                let now = link.get(i, 2, &[0])?;
                let mut out = vec![EQ_WRITE];
                for (n, current) in (1u32..).zip(now.iter().take(*bands)) {
                    out.push(match want.number(&ids::eq_band(n)) {
                        Some(db) => to_i8(db).cast_unsigned(),
                        None => *current,
                    });
                }
                link.set(i, 3, &out)
            }
            Kind::AutoOff => {
                let Some(minutes) = want.byte(ids::POWER_AUTO_OFF_MINUTES) else {
                    return Ok(());
                };
                link.set(i, 2, &[minutes])
            }
            Kind::Brightness { switch, min } => {
                let Some(level) = want.number(ids::LIGHTING_BRIGHTNESS).map(to_u16) else {
                    return Ok(());
                };
                if *switch {
                    let on = level != 0 && level >= *min;
                    link.set(i, 4, &[u8::from(on)])?;
                    if !on {
                        return Ok(());
                    }
                }
                link.set(i, 2, &level.to_be_bytes())
            }
            Kind::Backlight { .. } => self.write_backlight(link, &want),
            Kind::FnKeys => {
                let media = want.switch(ids::KEYS_MEDIA_FIRST) == Some(true);
                link.set(i, 1, &[u8::from(media)])
            }
            Kind::FnKeysOfHost(host) => {
                let media = want.switch(ids::KEYS_MEDIA_FIRST) == Some(true);
                link.set(i, 1, &[*host, u8::from(media)])
            }
            Kind::DisableKeys => {
                let mut mask = link.get(i, 1, &[])?[0];
                for (bit, id, _) in DISABLED_KEYS {
                    match want.switch(id) {
                        Some(true) => mask |= bit,
                        Some(false) => mask &= !bit,
                        None => {}
                    }
                }
                link.set(i, 2, &[mask])
            }
            Kind::AnalogButtons => self.write_analog(link, &want),
        }
    }

    /// 0x1982 set: [on, options, effect (0xFF = keep), level, three durations (LE16)].
    fn write_backlight(&self, link: &mut Link<'_>, want: &Wanted<'_>) -> Result<()> {
        const KEEP_EFFECT: u8 = 0xFF;
        let now = link.get(self.index, 0, &[])?;
        let [mut on, options, _, _, _, mut level, times @ ..] = now;
        let mut mode = options >> 3 & 0x03;
        if let Some(name) = want.choice(ids::LIGHTING_BACKLIGHT_MODE) {
            on = u8::from(name != BACKLIGHT_OFF);
            if let Some((value, ..)) = BACKLIGHT_MODES.iter().find(|m| m.1 == name) {
                mode = *value;
            }
        }
        if let Some(wanted) = want.byte(ids::LIGHTING_BRIGHTNESS) {
            level = wanted;
            // A level only counts in manual mode. A mode named in the same call wins.
            if want.choice(ids::LIGHTING_BACKLIGHT_MODE).is_none() {
                (on, mode) = (1, BACKLIGHT_MANUAL);
            }
        }
        if mode != BACKLIGHT_MANUAL {
            level = 0;
        }
        let mut out = vec![on, options & 0x07 | mode << 3, KEEP_EFFECT, level];
        out.extend(times.iter().take(6));
        link.set(self.index, 1, &out)
    }

    /// 0x1B0C set: [button, press depth, rapid trigger, haptics], levels in bits 2..7. Bit 0
    /// of the rapid trigger belongs to the firmware and is sent back as it was.
    fn write_analog(&self, link: &mut Link<'_>, want: &Wanted<'_>) -> Result<()> {
        for button in 0..2u8 {
            let n = button + 1;
            let level = |name: &str| {
                want.byte(&format!("buttons.{n}.{name}"))
                    .map(|v| (v & 0x3F) << 2)
            };
            let (actuation, rapid, haptics) =
                (level("actuation"), level("rapid_trigger"), level("haptics"));
            if actuation.is_none() && rapid.is_none() && haptics.is_none() {
                continue;
            }
            let now = link.get(self.index, 2, &[button])?;
            link.set(
                self.index,
                1,
                &[
                    button,
                    actuation.unwrap_or(now[1]),
                    rapid.map_or(now[2], |r| r | now[2] & 0x01),
                    haptics.unwrap_or(now[3]),
                ],
            )?;
        }
        Ok(())
    }

    /// Pointer speed and polling rate only stick while software is in charge.
    fn needs_software_source(&self) -> bool {
        matches!(
            self.kind,
            Kind::Dpi(_) | Kind::ExtendedDpi { .. } | Kind::Rate | Kind::ExtendedRate
        )
    }
}

/// Every setting of an open device.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Settings(Vec<Block>);

impl Settings {
    /// Ask the device which settings it has. Reads only.
    pub(crate) fn discover(link: &mut Link<'_>) -> Result<Self> {
        let mut blocks = Vec::new();
        for group in PROBES {
            for (id, probe) in *group {
                let Some((index, version)) = link.feature(*id)? else {
                    continue;
                };
                if let Some((kind, specs)) = probe(link, index, version)? {
                    blocks.push(Block { index, kind, specs });
                    break;
                }
            }
        }
        // The source matters only for what it decides. On keyboards it would only turn off the
        // functions stored on their F row.
        if !blocks.iter().any(Block::needs_dpi) {
            blocks.retain(|b| b.kind != Kind::Source);
        }
        Ok(Self(blocks))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn specs(&self) -> impl Iterator<Item = &PropertySpec> {
        self.0.iter().flat_map(|b| &b.specs)
    }

    /// Read the properties named in `wanted`. Stops at the first request without an answer:
    /// the device is asleep, and the others would each wait as long.
    pub(crate) fn read(&self, link: &mut Link<'_>, wanted: &[&str]) -> Values {
        let mut out = Vec::new();
        for block in &self.0 {
            if !wanted.iter().any(|id| block.publishes(id)) {
                continue;
            }
            match block.read(link) {
                Ok(values) => out.extend(
                    values
                        .into_iter()
                        .filter(|(id, _)| wanted.contains(&id.as_str())),
                ),
                Err(error) => {
                    tracing::debug!(
                        bus = "hid",
                        driver = super::DRIVER,
                        %error,
                        "settings not read"
                    );
                    break;
                }
            }
        }
        out
    }

    /// Write `values`, in the order of [`PROBES`].
    pub(crate) fn write(&self, link: &mut Link<'_>, values: &[(String, ParamValue)]) -> Result<()> {
        let device_decides =
            Wanted(values).choice(ids::POINTER_SETTINGS_SOURCE) == Some(SOURCE_DEVICE);
        for block in &self.0 {
            let own: Values = values
                .iter()
                .filter(|(id, _)| block.publishes(id))
                .cloned()
                .collect();
            // The daemon sends every kept value after a reconnect. With the mouse on its own
            // memory the kept speed and rate have to wait.
            if own.is_empty() || (device_decides && block.needs_software_source()) {
                continue;
            }
            block.write(link, &own)?;
            if block.needs_software_source() {
                self.check_kept(link, block, &own)?;
            }
        }
        Ok(())
    }

    /// Some mice accept a speed or rate and then stay on their own profile. Say so instead of
    /// showing a value that is not in use.
    fn check_kept(
        &self,
        link: &mut Link<'_>,
        block: &Block,
        written: &[(String, ParamValue)],
    ) -> Result<()> {
        let Some(source) = self.0.iter().find(|b| b.kind == Kind::Source) else {
            return Ok(());
        };
        let now = block.read(link)?;
        let kept = written.iter().all(|(id, value)| {
            let Some((_, now)) = now.iter().find(|(k, _)| k == id) else {
                return true;
            };
            match (&block.kind, value, now) {
                (
                    Kind::Dpi(list) | Kind::ExtendedDpi { list, .. },
                    ParamValue::Number(v),
                    ParamValue::Number(now),
                ) => list.nearest(to_u16(*v)) == to_u16(*now),
                _ => value == now,
            }
        });
        if kept || link.get(source.index, 2, &[])?[0] == MODE_HOST {
            return Ok(());
        }
        Err(
            Error::device_io("the mouse is using the settings in its own memory").with_hint(
                "Set `pointer.settings_source` to `software` (\"Use settings from: Orlum\") first.",
            ),
        )
    }
}

impl Block {
    fn needs_dpi(&self) -> bool {
        matches!(self.kind, Kind::Dpi(_) | Kind::ExtendedDpi { .. })
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
