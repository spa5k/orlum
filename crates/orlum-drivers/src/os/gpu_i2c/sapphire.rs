// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
// Ported from OpenRGB: Controllers/SapphireGPUController/SapphireGPUControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/SapphireGPUController/SapphireNitroGlowV1Controller/SapphireNitroGlowV1Controller.h @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/SapphireGPUController/SapphireNitroGlowV1Controller/RGBController_SapphireNitroGlowV1.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/SapphireGPUController/SapphireNitroGlowV3Controller/SapphireNitroGlowV3Controller.h @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/SapphireGPUController/SapphireNitroGlowV3Controller/RGBController_SapphireNitroGlowV3.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream authors: Adam Honse (CalcProgrammer1) (Nitro Glow V1, 15 Jul 2020); K900 (Nitro Glow
// V3, 03 Feb 2021). Part of the OpenRGB project.
//! Sapphire Nitro Glow lighting on Sapphire Radeon cards (experimental driver
//! `sapphire_nitro_glow`). Protocol notes: docs/protocols/sapphire.md.
//!
//! Both generations are a handful of byte registers on the GPU's I2C bus: V1 (Polaris/Vega
//! Nitro+) at `0x55`, V3 (Navi 1x to Navi 4x Nitro+/Pure/Toxic) at `0x28`. One logical LED.
//!
//! - Matching is by PCI device + subsystem only (the upstream detection table).
//! - Identification is one documented register read (the mode register) through
//!   [`ReadOnly`].
//! - Opening writes nothing. The first frame (or a switch back to "Direct") puts the card in
//!   its static-colour mode; frames then write the three colour registers.
//! - There is no save command in either generation; `save_to_flash` stays unsupported.

use std::time::Duration;

use orlum_core::{
    Caps, Error, ModeInfo, ModeParams, ModeSettings, OutputFormat, Result, Rgb, Zone,
};

use super::{CardMatch, GpuI2cDriver, GpuLighting, LightingLayout, PciIds};
use crate::Stability;
use crate::i2c::{I2cBus, ReadOnly};

/// Driver name used with the `[drivers]` gate.
pub(crate) const DRIVER_NAME: &str = "sapphire_nitro_glow";

/// Frame interval floor: six byte writes per frame on a 100 kHz bus.
pub(crate) const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(50);

/// The registry entry.
pub(crate) static DRIVER: GpuI2cDriver = GpuI2cDriver {
    name: DRIVER_NAME,
    stability: Stability::Experimental,
    addresses: &[V1_ADDR, V3_ADDR],
    lookup,
    identify,
    open,
};

/// Controller generation (the [`CardMatch::variant`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Generation {
    V1 = 1,
    V3 = 3,
}

impl Generation {
    fn from_variant(v: u8) -> Result<Self> {
        match v {
            1 => Ok(Self::V1),
            3 => Ok(Self::V3),
            _ => Err(Error::internal(format!("unknown Nitro Glow variant {v}"))),
        }
    }

    fn address(self) -> u8 {
        match self {
            Self::V1 => V1_ADDR,
            Self::V3 => V3_ADDR,
        }
    }

    fn mode_register(self) -> u8 {
        match self {
            Self::V1 => v1::REG_MODE,
            Self::V3 => v3::REG_MODE,
        }
    }
}

/// Nitro Glow V1 address.
pub(crate) const V1_ADDR: u8 = 0x55;
/// Nitro Glow V3 address.
pub(crate) const V3_ADDR: u8 = 0x28;

/// Nitro Glow V1 registers and mode values.
pub(crate) mod v1 {
    pub(crate) const REG_MODE: u8 = 0x00;
    /// Inverted three-step scale: `0x00` brightest, `0x02` dimmest.
    pub(crate) const REG_BRIGHTNESS: u8 = 0x01;
    pub(crate) const REG_RED: u8 = 0x03;
    pub(crate) const REG_GREEN: u8 = 0x04;
    pub(crate) const REG_BLUE: u8 = 0x05;

    pub(crate) const MODE_SAPPHIRE_BLUE: u8 = 0x00;
    pub(crate) const MODE_RAINBOW: u8 = 0x01;
    pub(crate) const MODE_BOARD_TEMPERATURE: u8 = 0x02;
    pub(crate) const MODE_FAN_SPEED: u8 = 0x03;
    pub(crate) const MODE_CUSTOM: u8 = 0x04;
    pub(crate) const MODE_OFF: u8 = 0x05;

    pub(crate) const BRIGHTNESS_MAX: u8 = 0x00;
    pub(crate) const BRIGHTNESS_MIN: u8 = 0x02;
}

/// Nitro Glow V3 registers and mode values.
pub(crate) mod v3 {
    /// `0x01` hands the LEDs to an external source (the "External Control" mode upstream).
    pub(crate) const REG_EXTERNAL_CONTROL: u8 = 0x0F;
    pub(crate) const REG_MODE: u8 = 0x10;
    pub(crate) const REG_RED: u8 = 0x1A;
    pub(crate) const REG_GREEN: u8 = 0x1B;
    pub(crate) const REG_BLUE: u8 = 0x1C;

    pub(crate) const MODE_RAINBOW: u8 = 0x00;
    pub(crate) const MODE_RUNWAY: u8 = 0x01;
    pub(crate) const MODE_COLOR_CYCLE: u8 = 0x02;
    pub(crate) const MODE_SERIAL: u8 = 0x03;
    pub(crate) const MODE_CUSTOM: u8 = 0x06;
    pub(crate) const MODE_OFF: u8 = 0x07;
}

const SAPPHIRE: u16 = 0x1da2;
const SAPPHIRE_LEGACY: u16 = 0x174b;

/// `(PCI device, subsystem vendor, subsystem device, generation, board)`: the upstream
/// detection table (vendor is always AMD `1002`).
const CARDS: &[(u16, u16, u16, Generation, &str)] = &[
    (
        0x67df,
        SAPPHIRE_LEGACY,
        0xe347,
        Generation::V1,
        "Sapphire Radeon RX 470/480 Nitro+",
    ),
    (
        0x67df,
        SAPPHIRE,
        0xe366,
        Generation::V1,
        "Sapphire Radeon RX 570/580/590 Nitro+",
    ),
    (
        0x67df,
        SAPPHIRE,
        0xe399,
        Generation::V1,
        "Sapphire Radeon RX 570/580/590 Nitro+",
    ),
    (
        0x6fdf,
        SAPPHIRE,
        0xe366,
        Generation::V1,
        "Sapphire Radeon RX 580 Nitro+ (2048SP)",
    ),
    (
        0x687f,
        SAPPHIRE,
        0xe37f,
        Generation::V1,
        "Sapphire Radeon RX Vega 56/64 Nitro+",
    ),
    (
        0x7340,
        SAPPHIRE,
        0xe423,
        Generation::V3,
        "Sapphire Radeon RX 5500 XT Nitro+",
    ),
    (
        0x731f,
        SAPPHIRE,
        0xe409,
        Generation::V3,
        "Sapphire Radeon RX 5700 XT Nitro+",
    ),
    (
        0x731f,
        SAPPHIRE,
        0xe410,
        Generation::V3,
        "Sapphire Radeon RX 5700 XT Nitro+",
    ),
    (
        0x731f,
        SAPPHIRE,
        0x426e,
        Generation::V3,
        "Sapphire Radeon RX 5700 XT Nitro+",
    ),
    (
        0x73ff,
        SAPPHIRE,
        0xe448,
        Generation::V3,
        "Sapphire Radeon RX 6600 XT Nitro+",
    ),
    (
        0x73ef,
        SAPPHIRE,
        0xe448,
        Generation::V3,
        "Sapphire Radeon RX 6650 XT Nitro+",
    ),
    (
        0x73df,
        SAPPHIRE,
        0xe445,
        Generation::V3,
        "Sapphire Radeon RX 6700 XT Nitro+",
    ),
    (
        0x73df,
        SAPPHIRE,
        0xe465,
        Generation::V3,
        "Sapphire Radeon RX 6750 XT Nitro+",
    ),
    (
        0x73bf,
        SAPPHIRE,
        0xe439,
        Generation::V3,
        "Sapphire Radeon RX 6800 Nitro+",
    ),
    (
        0x73bf,
        SAPPHIRE,
        0x438e,
        Generation::V3,
        "Sapphire Radeon RX 6800 XT Nitro+ SE",
    ),
    (
        0x73bf,
        SAPPHIRE,
        0xe438,
        Generation::V3,
        "Sapphire Radeon RX 6800 XT/6900 XT Nitro+",
    ),
    (
        0x73bf,
        SAPPHIRE,
        0x440e,
        Generation::V3,
        "Sapphire Radeon RX 6900 XT Nitro+ SE",
    ),
    (
        0x73af,
        SAPPHIRE,
        0xf440,
        Generation::V3,
        "Sapphire Radeon RX 6900 XT Toxic",
    ),
    (
        0x73bf,
        SAPPHIRE,
        0x440f,
        Generation::V3,
        "Sapphire Radeon RX 6900 XT Toxic",
    ),
    (
        0x73bf,
        SAPPHIRE,
        0xf441,
        Generation::V3,
        "Sapphire Radeon RX 6900 XT Toxic Limited Edition",
    ),
    (
        0x73a5,
        SAPPHIRE,
        0xd440,
        Generation::V3,
        "Sapphire Radeon RX 6950 XT Toxic",
    ),
    (
        0x73a5,
        SAPPHIRE,
        0x441d,
        Generation::V3,
        "Sapphire Radeon RX 6950 XT Nitro+",
    ),
    (
        0x73a5,
        SAPPHIRE,
        0x440d,
        Generation::V3,
        "Sapphire Radeon RX 6950 XT Nitro+ Pure",
    ),
    (
        0x747e,
        SAPPHIRE,
        0xf475,
        Generation::V3,
        "Sapphire Radeon RX 7700 XT Nitro+",
    ),
    (
        0x747e,
        SAPPHIRE,
        0xc475,
        Generation::V3,
        "Sapphire PURE RX 7700 XT Frostpunk 2",
    ),
    (
        0x747e,
        SAPPHIRE,
        0xd475,
        Generation::V3,
        "Sapphire Radeon RX 7800 XT Nitro+",
    ),
    (
        0x744c,
        SAPPHIRE,
        0xe475,
        Generation::V3,
        "Sapphire Radeon RX 7900 GRE Nitro+",
    ),
    (
        0x744c,
        SAPPHIRE,
        0xe471,
        Generation::V3,
        "Sapphire Radeon RX 7900 XTX Nitro+",
    ),
    (
        0x7590,
        SAPPHIRE,
        0x493e,
        Generation::V3,
        "Sapphire Radeon RX 9060 XT Pure",
    ),
    (
        0x7590,
        SAPPHIRE,
        0xe493,
        Generation::V3,
        "Sapphire Radeon RX 9060 XT Nitro+",
    ),
    (
        0x7550,
        SAPPHIRE,
        0x4499,
        Generation::V3,
        "Sapphire Radeon RX 9070 Pure",
    ),
    (
        0x7550,
        SAPPHIRE,
        0xe489,
        Generation::V3,
        "Sapphire Radeon RX 9070 XT Nitro+",
    ),
    (
        0x7550,
        SAPPHIRE,
        0x4892,
        Generation::V3,
        "Sapphire Radeon RX 9070 XT Nitro+",
    ),
    (
        0x7550,
        SAPPHIRE,
        0x3490,
        Generation::V3,
        "Sapphire Radeon RX 9070 XT Pure",
    ),
];

fn lookup(pci: &PciIds) -> Option<CardMatch> {
    if pci.vendor != super::PCI_VENDOR_AMD {
        return None;
    }
    CARDS
        .iter()
        .find(|(dev, svid, ssid, _, _)| {
            *dev == pci.device && *svid == pci.subsystem_vendor && *ssid == pci.subsystem_device
        })
        .map(|&(_, _, _, generation, board)| CardMatch {
            address: generation.address(),
            board,
            variant: generation as u8,
        })
}

/// One read of the mode register. Any answer counts as present (the PCI subsystem match is
/// the real identification); a missing acknowledge means "no controller".
fn identify(bus: &mut ReadOnly<'_>, card: &CardMatch) -> Result<()> {
    let generation = Generation::from_variant(card.variant)?;
    let mode = bus.read_byte_data(card.address, generation.mode_register())?;
    tracing::debug!(
        bus = "os",
        driver = DRIVER_NAME,
        address = card.address,
        mode,
        "Nitro Glow controller answered"
    );
    Ok(())
}

fn open(bus: Box<dyn I2cBus>, card: &CardMatch) -> Result<Box<dyn GpuLighting>> {
    Ok(Box::new(NitroGlow::new(
        bus,
        Generation::from_variant(card.variant)?,
    )))
}

/// A hardware mode: Orlum name, register value and whether it takes brightness (V1).
struct HwMode {
    name: &'static str,
    value: u8,
    brightness: bool,
}

const V1_MODES: &[HwMode] = &[
    HwMode {
        name: "Sapphire Blue",
        value: v1::MODE_SAPPHIRE_BLUE,
        brightness: true,
    },
    HwMode {
        name: "Rainbow",
        value: v1::MODE_RAINBOW,
        brightness: true,
    },
    HwMode {
        name: "PCB Temperature",
        value: v1::MODE_BOARD_TEMPERATURE,
        brightness: true,
    },
    HwMode {
        name: "Fan Speed",
        value: v1::MODE_FAN_SPEED,
        brightness: true,
    },
    HwMode {
        name: "Off",
        value: v1::MODE_OFF,
        brightness: false,
    },
];

const V3_MODES: &[HwMode] = &[
    HwMode {
        name: "Rainbow",
        value: v3::MODE_RAINBOW,
        brightness: false,
    },
    HwMode {
        name: "Runway",
        value: v3::MODE_RUNWAY,
        brightness: false,
    },
    HwMode {
        name: "Spectrum Cycle",
        value: v3::MODE_COLOR_CYCLE,
        brightness: false,
    },
    HwMode {
        name: "Serial",
        value: v3::MODE_SERIAL,
        brightness: false,
    },
    HwMode {
        name: "Off",
        value: v3::MODE_OFF,
        brightness: false,
    },
];

/// Orlum brightness range of V1 modes: 1 (dimmest) ..= 3 (brightest).
const V1_BRIGHTNESS: std::ops::RangeInclusive<u32> = 1..=3;

/// V1 register value for an Orlum brightness (unset: brightest).
fn v1_brightness(b: Option<u32>) -> u8 {
    match b {
        Some(1) => v1::BRIGHTNESS_MIN,
        Some(2) => 0x01,
        _ => v1::BRIGHTNESS_MAX,
    }
}

/// An opened Nitro Glow controller.
pub(crate) struct NitroGlow {
    bus: Box<dyn I2cBus>,
    generation: Generation,
    /// Whether the card is in the static-colour mode Orlum frames need.
    direct: bool,
    last: Option<Rgb>,
}

impl NitroGlow {
    pub(crate) fn new(bus: Box<dyn I2cBus>, generation: Generation) -> Self {
        Self {
            bus,
            generation,
            direct: false,
            last: None,
        }
    }

    fn hw_modes(&self) -> &'static [HwMode] {
        match self.generation {
            Generation::V1 => V1_MODES,
            Generation::V3 => V3_MODES,
        }
    }

    fn write(&mut self, reg: u8, value: u8) -> Result<()> {
        self.bus
            .write_byte_data(self.generation.address(), reg, value)
    }

    /// Put the card in its static-colour mode.
    fn enter_direct(&mut self) -> Result<()> {
        self.direct = false;
        self.last = None;
        match self.generation {
            Generation::V1 => {
                self.write(v1::REG_MODE, v1::MODE_CUSTOM)?;
                self.write(v1::REG_BRIGHTNESS, v1::BRIGHTNESS_MAX)?;
            }
            Generation::V3 => {
                self.write(v3::REG_EXTERNAL_CONTROL, 0x00)?;
                self.write(v3::REG_MODE, v3::MODE_CUSTOM)?;
            }
        }
        self.direct = true;
        Ok(())
    }

    fn write_color(&mut self, c: Rgb) -> Result<()> {
        let (r, g, b) = match self.generation {
            Generation::V1 => (v1::REG_RED, v1::REG_GREEN, v1::REG_BLUE),
            Generation::V3 => (v3::REG_RED, v3::REG_GREEN, v3::REG_BLUE),
        };
        self.write(r, c.r)?;
        self.write(g, c.g)?;
        self.write(b, c.b)
    }

    fn set_hw_mode(&mut self, mode: &HwMode, settings: &ModeSettings) -> Result<()> {
        self.direct = false;
        self.last = None;
        match self.generation {
            Generation::V1 => {
                self.write(v1::REG_MODE, mode.value)?;
                if mode.brightness {
                    self.write(v1::REG_BRIGHTNESS, v1_brightness(settings.brightness))?;
                }
            }
            Generation::V3 => {
                self.write(v3::REG_EXTERNAL_CONTROL, 0x00)?;
                if mode.value == v3::MODE_OFF {
                    self.write_color(Rgb { r: 0, g: 0, b: 0 })?;
                }
                self.write(v3::REG_MODE, mode.value)?;
            }
        }
        Ok(())
    }
}

impl GpuLighting for NitroGlow {
    fn layout(&self) -> LightingLayout {
        let mut modes = vec![ModeInfo::new("Direct", ModeParams::default())];
        modes.extend(self.hw_modes().iter().map(|m| {
            ModeInfo::new(
                m.name,
                ModeParams {
                    brightness: m.brightness.then_some(V1_BRIGHTNESS),
                    ..ModeParams::default()
                },
            )
        }));
        let mut caps = Caps::default();
        caps.direct = true;
        caps.per_led = true;
        caps.hardware_brightness = self.generation == Generation::V1;
        caps.hardware_modes = true;
        caps.output_format = OutputFormat::Rgb;
        LightingLayout {
            zones: vec![Zone::single("GPU").expect("non-empty zone name")],
            modes,
            caps,
            min_frame_interval: MIN_FRAME_INTERVAL,
        }
    }

    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        if index == 0 {
            return self.enter_direct();
        }
        let modes = self.hw_modes();
        let mode = modes
            .get(index - 1)
            .ok_or_else(|| Error::not_found(format!("mode index {index} not found")))?;
        self.set_hw_mode(mode, settings)
    }

    fn write_colors(&mut self, colors: &[Rgb]) -> Result<()> {
        let &[c] = colors else {
            return Err(Error::invalid_params(format!(
                "Nitro Glow has one LED, got {} colours",
                colors.len()
            )));
        };
        if !self.direct {
            self.enter_direct()?;
        }
        if self.last == Some(c) {
            return Ok(());
        }
        self.write_color(c)?;
        self.last = Some(c);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i2c::{FakeI2c, I2cOp};
    use std::sync::{Arc, Mutex};

    /// A bus shared between the test and the boxed driver.
    #[derive(Clone)]
    struct Shared(Arc<Mutex<FakeI2c>>);

    impl I2cBus for Shared {
        fn label(&self) -> String {
            "shared fake".into()
        }
        fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8> {
            self.0.lock().unwrap().read_byte_data(addr, command)
        }
        fn write_byte_data(&mut self, addr: u8, command: u8, value: u8) -> Result<()> {
            self.0.lock().unwrap().write_byte_data(addr, command, value)
        }
    }

    fn fake(addr: u8) -> Shared {
        Shared(Arc::new(Mutex::new(
            FakeI2c::new().with_registers(addr, []),
        )))
    }

    fn take(bus: &Shared) -> Vec<(u8, u8, u8)> {
        bus.0
            .lock()
            .unwrap()
            .take_ops()
            .into_iter()
            .map(|op| match op {
                I2cOp::WriteByteData {
                    addr,
                    command,
                    value,
                } => (addr, command, value),
                other => panic!("unexpected transaction {other:?}"),
            })
            .collect()
    }

    fn pci(device: u16, svid: u16, ssid: u16) -> PciIds {
        PciIds {
            vendor: 0x1002,
            device,
            subsystem_vendor: svid,
            subsystem_device: ssid,
        }
    }

    #[test]
    fn table_lookup() {
        let m = lookup(&pci(0x67df, 0x174b, 0xe347)).unwrap();
        assert_eq!((m.address, m.variant), (0x55, 1));
        let m = lookup(&pci(0x7590, 0x1da2, 0xe493)).unwrap();
        assert_eq!((m.address, m.variant), (0x28, 3));
        assert_eq!(m.board, "Sapphire Radeon RX 9060 XT Nitro+");
        // Same subsystem on another GPU, or a non-AMD vendor: no match.
        assert!(lookup(&pci(0x7551, 0x1da2, 0xe489)).is_none());
        assert!(
            lookup(&PciIds {
                vendor: 0x10de,
                ..pci(0x7550, 0x1da2, 0xe489)
            })
            .is_none()
        );
        assert_eq!(CARDS.len(), 34);
    }

    #[test]
    fn identify_reads_only_the_mode_register() {
        for (variant, addr, reg) in [(1u8, 0x55u8, 0x00u8), (3, 0x28, 0x10)] {
            let mut bus = FakeI2c::new().with_registers(addr, [(reg, 0x04)]);
            let card = CardMatch {
                address: addr,
                board: "test",
                variant,
            };
            identify(&mut ReadOnly(&mut bus), &card).unwrap();
            assert_eq!(bus.ops(), &[I2cOp::ReadByteData { addr, command: reg }]);
            assert!(bus.writes().is_empty());
        }
        // Absent controller: the read is not acknowledged and nothing else is tried.
        let mut bus = FakeI2c::new();
        let card = lookup(&pci(0x7550, 0x1da2, 0xe489)).unwrap();
        assert!(identify(&mut ReadOnly(&mut bus), &card).is_err());
        assert_eq!(bus.ops().len(), 1);
        assert!(bus.writes().is_empty());
    }

    #[test]
    fn open_writes_nothing() {
        let bus = fake(0x28);
        let card = lookup(&pci(0x7550, 0x1da2, 0xe489)).unwrap();
        let light = open(Box::new(bus.clone()), &card).unwrap();
        let layout = light.layout();
        assert_eq!(layout.zones.len(), 1);
        assert_eq!(layout.modes[0].name, "Direct");
        assert!(take(&bus).is_empty());
    }

    #[test]
    fn v3_golden_bytes() {
        let bus = fake(0x28);
        let mut light = NitroGlow::new(Box::new(bus.clone()), Generation::V3);
        let red = Rgb {
            r: 0xff,
            g: 0x00,
            b: 0x00,
        };
        light.write_colors(&[red]).unwrap();
        assert_eq!(
            take(&bus),
            [
                (0x28, 0x0f, 0x00),
                (0x28, 0x10, 0x06),
                (0x28, 0x1a, 0xff),
                (0x28, 0x1b, 0x00),
                (0x28, 0x1c, 0x00),
            ]
        );
        // Same colour again: nothing. A new colour: only the colour registers.
        light.write_colors(&[red]).unwrap();
        assert!(take(&bus).is_empty());
        light
            .write_colors(&[Rgb {
                r: 0x12,
                g: 0x34,
                b: 0x56,
            }])
            .unwrap();
        assert_eq!(
            take(&bus),
            [(0x28, 0x1a, 0x12), (0x28, 0x1b, 0x34), (0x28, 0x1c, 0x56)]
        );
        // "Off": colour zero, then mode 7. The next frame re-enters static mode.
        let off = light
            .layout()
            .modes
            .iter()
            .position(|m| m.name == "Off")
            .unwrap();
        light.set_mode(off, &ModeSettings::default()).unwrap();
        assert_eq!(
            take(&bus),
            [
                (0x28, 0x0f, 0x00),
                (0x28, 0x1a, 0x00),
                (0x28, 0x1b, 0x00),
                (0x28, 0x1c, 0x00),
                (0x28, 0x10, 0x07),
            ]
        );
        light.write_colors(&[red]).unwrap();
        assert_eq!(take(&bus).len(), 5);
        // Rainbow: external control off, mode 0.
        light.set_mode(1, &ModeSettings::default()).unwrap();
        assert_eq!(take(&bus), [(0x28, 0x0f, 0x00), (0x28, 0x10, 0x00)]);
    }

    #[test]
    fn v1_golden_bytes() {
        let bus = fake(0x55);
        let mut light = NitroGlow::new(Box::new(bus.clone()), Generation::V1);
        light
            .write_colors(&[Rgb {
                r: 0x01,
                g: 0x02,
                b: 0x03,
            }])
            .unwrap();
        assert_eq!(
            take(&bus),
            [
                (0x55, 0x00, 0x04),
                (0x55, 0x01, 0x00),
                (0x55, 0x03, 0x01),
                (0x55, 0x04, 0x02),
                (0x55, 0x05, 0x03),
            ]
        );
        // Rainbow at the dimmest brightness, then "Off" (mode only).
        let settings = ModeSettings {
            brightness: Some(1),
            ..ModeSettings::default()
        };
        light.set_mode(2, &settings).unwrap();
        assert_eq!(take(&bus), [(0x55, 0x00, 0x01), (0x55, 0x01, 0x02)]);
        let off = light
            .layout()
            .modes
            .iter()
            .position(|m| m.name == "Off")
            .unwrap();
        light.set_mode(off, &ModeSettings::default()).unwrap();
        assert_eq!(take(&bus), [(0x55, 0x00, 0x05)]);
        assert!(light.set_mode(99, &ModeSettings::default()).is_err());
        assert!(take(&bus).is_empty());
    }

    #[test]
    fn wrong_led_count_sends_nothing() {
        let bus = fake(0x28);
        let mut light = NitroGlow::new(Box::new(bus.clone()), Generation::V3);
        let c = Rgb { r: 1, g: 2, b: 3 };
        assert!(light.write_colors(&[c, c]).is_err());
        assert!(take(&bus).is_empty());
    }
}
