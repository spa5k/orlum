// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
// Ported from OpenRGB: Controllers/ENESMBusController/ENESMBusController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/ENESMBusController/ENESMBusController.h @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/ENESMBusController/ENESMBusControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/ENESMBusController/RGBController_ENESMBus.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/ENESMBusController/ENESMBusInterface/ENESMBusInterface_i2c_smbus.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/TForceXtreemController/TForceXtreemController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/TForceXtreemController/TForceXtreemController.h @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream copyright: Adam Honse (CalcProgrammer1) (ENE SMBus controller)
// Upstream copyright: Milan Cermak (krysmanta) (T-Force Xtreem controller)
//! ENE register-file controllers on the SMBus: ASUS Aura motherboard controllers, ENE
//! DIMM_LED memory (G.Skill Trident Z, TeamGroup T-Force Delta, GeIL, ...) and the
//! TeamGroup T-Force Xtreem ARGB variant (docs/protocols/asus.md §13, gskill.md,
//! teamgroup.md).
//!
//! Register access is two-step: a word write to command `0x00` sets the 16-bit register
//! pointer (high byte first on the wire), then a byte read at `0x81`, a byte write at `0x01`
//! or a block write at `0x03` (at most 3 bytes, as the upstream interface). Colours are R,B,G.
//!
//! Safety (binding):
//! - Every register write goes through [`check_write`]: only colour, mode, speed, direction,
//!   direct-select and apply registers are writable, and the apply registers take only
//!   `0x01`. The ENE "save to flash" value `0xAA` is a forbidden constant.
//! - The slot remap registers are writable only from [`remap_shared`], which runs only with
//!   `[smbus] allow_remap = true` and after the mirror, Micron and device-string checks.
//! - A pointer write and its data are one [`grouped`] operation, so the backend holds the
//!   system SMBus mutex across both and no other program can move the pointer in between.
//!   A failed pointer write is never followed by its data write.
//! - After writing an apply register or a remap register, the pointer is parked on the
//!   first direct-colour register before the bus is released, so a foreign byte write can
//!   only change a colour, never apply-with-save or move a module.
//! - While another lighting / SMBus program runs ([`super::conflicts`]), writes and remap
//!   are refused with `ownership_conflict`.

use std::sync::Arc;
use std::time::Duration;

use lightsmith_core::{
    Caps, DeviceId, DeviceInfo, DeviceKind, Direction, Error, ErrorCode, ModeInfo, ModeParams,
    ModeSettings, Result, Rgb, Zone,
};

use super::guard::{ENE_DRAM_ADDRESSES, ENE_MOBO_ADDRESSES, ENE_REMAP_TARGETS, Guard};
use super::host::Host;
use super::probe::{ADDRESS_DELAY, ene_mirror, xtreem_mirror};
use super::{REASON_SIGNATURE_MISMATCH, REASON_UNKNOWN_CONTROLLER, closed_error, mode_at};
use crate::i2c::{I2cBus, grouped};
use crate::{Device, Frame, check_frame_len};

/// Driver name of ENE motherboard and DIMM controllers.
pub const ENE_DRIVER: &str = "ene_smbus";
/// Driver name of T-Force Xtreem ARGB modules.
pub const XTREEM_DRIVER: &str = "tforce_xtreem_dram";

/// Error reason: a "Micron" string marks a Crucial module (another family's silicon).
pub const REASON_MICRON_FENCED: &str = "micron_fenced";
/// Error reason: the controllers at the shared address were moved to their own addresses.
pub const REASON_REMAPPED: &str = "remapped";

// ENE register map (asus.md §13).
pub const REG_DEVICE_NAME: u16 = 0x1000;
pub const REG_MICRON_CHECK: u16 = 0x1030;
pub const REG_CONFIG_TABLE: u16 = 0x1C00;
pub const REG_COLORS_DIRECT: u16 = 0x8000;
pub const REG_COLORS_EFFECT: u16 = 0x8010;
pub const REG_DIRECT: u16 = 0x8020;
pub const REG_MODE: u16 = 0x8021;
pub const REG_SPEED: u16 = 0x8022;
pub const REG_DIRECTION: u16 = 0x8023;
pub const REG_APPLY: u16 = 0x80A0;
pub const REG_SLOT_INDEX: u16 = 0x80F8;
pub const REG_I2C_ADDRESS: u16 = 0x80F9;
pub const REG_COLORS_DIRECT_V2: u16 = 0x8100;
pub const REG_COLORS_EFFECT_V2: u16 = 0x8160;

// T-Force Xtreem register map (teamgroup.md §2).
pub const XTREEM_REG_DIRECT: u16 = 0xE020;
pub const XTREEM_REG_MODE: u16 = 0xE021;
pub const XTREEM_REG_SPEED: u16 = 0xE022;
pub const XTREEM_REG_DIRECTION: u16 = 0xE023;
pub const XTREEM_REG_APPLY: u16 = 0xE02F;
pub const XTREEM_REG_COLORS_DIRECT: u16 = 0xE100;
pub const XTREEM_REG_COLORS_EFFECT: u16 = 0xE300;
/// LEDs on one Xtreem module.
pub const XTREEM_LED_COUNT: usize = 15;

/// The only value Lightsmith writes to an apply register (volatile apply).
pub const APPLY_VAL: u8 = 0x01;
/// ENE apply value that persists the current settings to the controller's flash.
/// **Forbidden**: never sent (`save_to_flash` stays unsupported).
pub const FORBIDDEN_SAVE_VAL: u8 = 0xAA;

/// Largest ENE block write (upstream `ENESMBusInterface_i2c_smbus::GetMaxBlock`).
pub const MAX_BLOCK: usize = 3;

/// SMBus command codes of the ENE interface.
pub const CMD_POINTER: u8 = 0x00;
pub const CMD_WRITE: u8 = 0x01;
pub const CMD_BLOCK: u8 = 0x03;
pub const CMD_READ: u8 = 0x81;

/// Minimum frame interval: a direct frame is up to 2 × (LEDs) SMBus transactions.
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(50);

/// Writable register ranges (inclusive). Everything else is refused.
const WRITABLE: &[(u16, u16)] = &[
    (0x8000, 0x800E), // direct colours, gen 1 (5 LEDs)
    (0x8010, 0x801E), // effect colours, gen 1
    (REG_DIRECT, REG_DIRECTION),
    (0x8100, 0x815F), // direct colours, gen 2 (32 LEDs)
    (0x8160, 0x81BF), // effect colours, gen 2
    (XTREEM_REG_DIRECT, XTREEM_REG_DIRECTION),
    (0xE100, 0xE12C), // Xtreem direct colours (15 LEDs)
    (0xE300, 0xE32C), // Xtreem effect colours
];

/// Central write check of the ENE layer: `len` bytes starting at `reg`, first value `val`.
pub fn check_write(reg: u16, data: &[u8], remap: bool) -> Result<()> {
    let refuse = |why: &str| {
        Error::internal(format!(
            "refused an ENE write to register 0x{reg:04x} ({} bytes): {why}",
            data.len()
        ))
    };
    if data.is_empty() || data.len() > MAX_BLOCK {
        return Err(refuse("bad length"));
    }
    if reg == REG_APPLY || reg == XTREEM_REG_APPLY {
        return if data == [APPLY_VAL] {
            Ok(())
        } else {
            Err(refuse(
                "apply registers only take 0x01 (0xAA would save to flash)",
            ))
        };
    }
    if reg == REG_SLOT_INDEX || reg == REG_I2C_ADDRESS {
        return if remap && data.len() == 1 {
            Ok(())
        } else {
            Err(refuse("slot remapping is not enabled"))
        };
    }
    let end = u32::from(reg) + data.len() as u32 - 1;
    if WRITABLE
        .iter()
        .any(|&(lo, hi)| reg >= lo && end <= u32::from(hi))
    {
        Ok(())
    } else {
        Err(refuse("not a lighting register"))
    }
}

/// Whether the pointer must not be left on `reg` when the bus is released: the apply
/// registers (`0xAA` there saves to flash) and the remap registers (a value there moves a
/// module to another address).
pub fn must_park_after(reg: u16) -> bool {
    matches!(
        reg,
        REG_APPLY | XTREEM_REG_APPLY | REG_SLOT_INDEX | REG_I2C_ADDRESS
    )
}

/// One ENE controller at `addr`, reached through `bus` (a [`Guard`]).
pub struct Ene<'a> {
    bus: &'a mut dyn I2cBus,
    addr: u8,
    /// Harmless register the pointer is parked on after an apply or remap write.
    park: u16,
}

impl<'a> Ene<'a> {
    /// A controller whose pointer is parked on [`REG_COLORS_DIRECT`].
    pub fn new(bus: &'a mut dyn I2cBus, addr: u8) -> Self {
        Self {
            bus,
            addr,
            park: REG_COLORS_DIRECT,
        }
    }

    /// Park the pointer on `reg` (the layout's first direct-colour register).
    pub fn with_park(mut self, reg: u16) -> Self {
        debug_assert!(check_write(reg, &[0], false).is_ok() && !must_park_after(reg));
        self.park = reg;
        self
    }

    fn pointer_on(bus: &mut dyn I2cBus, addr: u8, reg: u16) -> Result<()> {
        // Word data goes low byte first on the wire, so swap: register high byte first.
        bus.write_word_data(addr, CMD_POINTER, reg.swap_bytes())
    }

    /// Read one register: pointer write and data read as one group.
    pub fn read(&mut self, reg: u16) -> Result<u8> {
        let addr = self.addr;
        grouped(self.bus, |b| {
            Self::pointer_on(b, addr, reg)?;
            b.read_byte_data(addr, CMD_READ)
        })
    }

    /// Read `n` consecutive registers.
    pub fn read_n(&mut self, reg: u16, n: u16) -> Result<Vec<u8>> {
        (0..n).map(|i| self.read(reg + i)).collect()
    }

    /// Pointer write, data write and (after an apply or remap register) the park, as one
    /// group. Runs inside an enclosing group too (a remap step).
    fn write_checked(&mut self, reg: u16, val: u8, remap: bool) -> Result<()> {
        check_write(reg, &[val], remap)?;
        let (addr, park) = (self.addr, self.park);
        grouped(self.bus, |b| {
            Self::pointer_on(b, addr, reg)?;
            b.write_byte_data(addr, CMD_WRITE, val)?;
            if must_park_after(reg) && !remap {
                Self::pointer_on(b, addr, park)?;
            }
            Ok(())
        })
    }

    /// Write one register.
    pub fn write(&mut self, reg: u16, val: u8) -> Result<()> {
        self.write_checked(reg, val, false)
    }

    /// Write up to [`MAX_BLOCK`] consecutive registers. A host without block writes falls
    /// back to one pointer + byte write per register (same address).
    pub fn write_block(&mut self, reg: u16, data: &[u8]) -> Result<()> {
        check_write(reg, data, false)?;
        let addr = self.addr;
        let r = grouped(self.bus, |b| {
            Self::pointer_on(b, addr, reg)?;
            b.write_block_data(addr, CMD_BLOCK, data)
        });
        match r {
            Err(e) if e.code() == ErrorCode::Unsupported => {
                for (i, b) in data.iter().enumerate() {
                    self.write(reg + i as u16, *b)?;
                }
                Ok(())
            }
            other => other,
        }
    }
}

/// First direct-colour register of an ENE model (where its pointer is parked).
pub fn park_register(model: &EneModel) -> u16 {
    if model.v2 {
        REG_COLORS_DIRECT_V2
    } else {
        REG_COLORS_DIRECT
    }
}

/// Register layout shared by the ENE and Xtreem devices.
#[derive(Debug, Clone, Copy)]
struct Layout {
    direct_colors: u16,
    effect_colors: u16,
    direct_select: u16,
    mode: u16,
    speed: u16,
    direction: u16,
    apply: u16,
    /// Xtreem modules map UI "left" to reverse.
    invert_direction: bool,
    /// Xtreem modules wire LEDs zig-zag.
    zigzag: bool,
}

const ENE_LAYOUT_V1: Layout = Layout {
    direct_colors: REG_COLORS_DIRECT,
    effect_colors: REG_COLORS_EFFECT,
    direct_select: REG_DIRECT,
    mode: REG_MODE,
    speed: REG_SPEED,
    direction: REG_DIRECTION,
    apply: REG_APPLY,
    invert_direction: false,
    zigzag: false,
};

const ENE_LAYOUT_V2: Layout = Layout {
    direct_colors: REG_COLORS_DIRECT_V2,
    effect_colors: REG_COLORS_EFFECT_V2,
    ..ENE_LAYOUT_V1
};

const XTREEM_LAYOUT: Layout = Layout {
    direct_colors: XTREEM_REG_COLORS_DIRECT,
    effect_colors: XTREEM_REG_COLORS_EFFECT,
    direct_select: XTREEM_REG_DIRECT,
    mode: XTREEM_REG_MODE,
    speed: XTREEM_REG_SPEED,
    direction: XTREEM_REG_DIRECTION,
    apply: XTREEM_REG_APPLY,
    invert_direction: true,
    zigzag: true,
};

/// Physical position of logical LED `i` on a zig-zag Xtreem strip (upstream
/// `XTREEM_LED_OFFSET`): even LEDs count from the start, odd LEDs from the end.
pub fn xtreem_led_offset(i: usize) -> usize {
    if i & 1 == 1 {
        XTREEM_LED_COUNT - 1 - (i >> 1)
    } else {
        i >> 1
    }
}

/// A known ENE controller (device string at `0x1000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EneModel {
    pub id: &'static str,
    pub kind: DeviceKind,
    /// Generation 2 colour registers (`0x8100`/`0x8160`).
    pub v2: bool,
    /// Offset of the zone channel ids in the config table.
    pub channel_cfg: usize,
}

/// Controllers this driver accepts. Any other device string aborts with `unsupported`.
/// GPU controllers are deliberately absent (they are not on a motherboard SMBus).
pub const ENE_MODELS: &[EneModel] = &[
    EneModel {
        id: "DIMM_LED-0102",
        kind: DeviceKind::Dram,
        v2: false,
        channel_cfg: 0x13,
    },
    EneModel {
        id: "DIMM_LED-0103",
        kind: DeviceKind::Dram,
        v2: false,
        channel_cfg: 0x13,
    },
    EneModel {
        id: "AUDA0-E6K5-0101",
        kind: DeviceKind::Dram,
        v2: true,
        channel_cfg: 0x13,
    },
    EneModel {
        id: "LED-0116",
        kind: DeviceKind::Motherboard,
        v2: false,
        channel_cfg: 0x13,
    },
    EneModel {
        id: "AUMA0-E8K4-0101",
        kind: DeviceKind::Motherboard,
        v2: false,
        channel_cfg: 0x13,
    },
    EneModel {
        id: "AUMA0-E6K5-0104",
        kind: DeviceKind::Motherboard,
        v2: true,
        channel_cfg: 0x1B,
    },
    EneModel {
        id: "AUMA0-E6K5-0105",
        kind: DeviceKind::Motherboard,
        v2: true,
        channel_cfg: 0x1B,
    },
    EneModel {
        id: "AUMA0-E6K5-0106",
        kind: DeviceKind::Motherboard,
        v2: true,
        channel_cfg: 0x1B,
    },
];

/// The device string as upstream reads it: 16 registers, at most 15 characters, NUL-ended.
pub fn device_string(raw: &[u8]) -> String {
    raw.iter()
        .take(15)
        .take_while(|b| **b != 0)
        .map(|b| {
            if b.is_ascii_graphic() || *b == b' ' {
                *b as char
            } else {
                '?'
            }
        })
        .collect()
}

fn channel_name(id: u8) -> &'static str {
    match id {
        0x82 => "Center Start",
        0x83 => "Center",
        0x84 => "Audio",
        0x85 => "Back I/O",
        0x86 => "RGB Header",
        0x87 => "RGB Header 2",
        0x88 => "Backplate",
        0x8A | 0x05 | 0x0E => "DRAM",
        0x8B => "PCIe",
        0x91 => "RGB Header 3",
        _ => "Unknown",
    }
}

/// Zones from the 64-byte config table: `[0x02]` total LED count, `[0x03 + n]` LEDs of
/// config zone n, `[channel_cfg + n]` its channel id. Refuses anything inconsistent.
pub fn zones_from_config(model: &EneModel, cfg: &[u8]) -> Result<Vec<Zone>> {
    let bad = |why: String| {
        Error::unsupported(format!(
            "ENE controller {} has a config table this driver does not trust: {why}",
            model.id
        ))
        .with_reason(REASON_UNKNOWN_CONTROLLER)
    };
    if cfg.len() < 64 {
        return Err(bad("short read".into()));
    }
    let total = usize::from(cfg[0x02]);
    let max = if model.v2 { 32 } else { 5 };
    if total == 0 || total > max {
        return Err(bad(format!("LED count {total} (1..={max} expected)")));
    }
    let mut zones: Vec<Zone> = Vec::new();
    let mut sum = 0usize;
    for n in 0..8 {
        let count = usize::from(cfg[0x03 + n]);
        if count == 0 {
            continue;
        }
        sum += count;
        let base = channel_name(cfg[model.channel_cfg + n]);
        let mut name = base.to_owned();
        let mut k = 2;
        while zones.iter().any(|z| z.name() == name) {
            name = format!("{base} {k}");
            k += 1;
        }
        zones.push(if count == 1 {
            Zone::single(name)?
        } else {
            Zone::linear(name, count, None)?
        });
    }
    if sum != total {
        return Err(bad(format!(
            "zone LED counts add up to {sum}, the table says {total}"
        )));
    }
    Ok(zones)
}

fn modes() -> Vec<ModeInfo> {
    let speed = Some(0..=4);
    let dirs = vec![Direction::Left, Direction::Right];
    vec![
        ModeInfo::new("Direct", ModeParams::default()),
        ModeInfo::new("Off", ModeParams::default()),
        ModeInfo::new(
            "Static",
            ModeParams {
                colors: 0..=1,
                ..ModeParams::default()
            },
        ),
        ModeInfo::new(
            "Breathing",
            ModeParams {
                speed: speed.clone(),
                colors: 0..=1,
                ..ModeParams::default()
            },
        ),
        ModeInfo::new(
            "Spectrum Cycle",
            ModeParams {
                speed: speed.clone(),
                ..ModeParams::default()
            },
        ),
        ModeInfo::new(
            "Rainbow",
            ModeParams {
                speed,
                directions: dirs,
                ..ModeParams::default()
            },
        ),
    ]
}

/// Hardware mode codes (asus.md §13; the Xtreem codes 0x00-0x05 are the same).
fn mode_code(name: &str) -> Option<u8> {
    Some(match name {
        "Off" => 0x00,
        "Static" => 0x01,
        "Breathing" => 0x02,
        "Spectrum Cycle" => 0x04,
        "Rainbow" => 0x05,
        _ => return None,
    })
}

/// UI speed 0 (slowest) ..= 4 (fastest) to the register value (0x04 slowest ..= 0x00).
fn speed_code(speed: Option<u32>) -> u8 {
    4 - speed.unwrap_or(2).min(4) as u8
}

/// A live ENE or Xtreem controller.
pub struct EneDevice {
    info: DeviceInfo,
    host: Arc<Host>,
    addr: u8,
    layout: Layout,
    leds: usize,
    driver: &'static str,
    direct_active: bool,
    /// Last colour bytes sent per 3-byte block (physical order).
    last: Vec<Option<[u8; 3]>>,
    closed: bool,
}

impl EneDevice {
    /// Run `f` on the controller. Refused with `ownership_conflict`, before anything is
    /// sent, while another lighting / SMBus program runs.
    fn with_bus<T>(&self, f: impl FnOnce(&mut Ene<'_>) -> Result<T>) -> Result<T> {
        self.host.check_conflicts()?;
        let mut bus = self.host.lock();
        let addrs = [self.addr];
        let mut g = Guard::new(&mut *bus, &addrs, self.driver);
        let mut ene = Ene::new(&mut g, self.addr).with_park(self.layout.direct_colors);
        f(&mut ene)
    }

    /// Physical colour bytes (R,B,G per LED) for `colors` (logical order).
    fn physical(&self, colors: &[Rgb]) -> Vec<u8> {
        let mut buf = vec![0u8; self.leds * 3];
        for (i, c) in colors.iter().enumerate().take(self.leds) {
            let p = if self.layout.zigzag {
                xtreem_led_offset(i)
            } else {
                i
            };
            buf[p * 3..p * 3 + 3].copy_from_slice(&[c.r, c.b, c.g]);
        }
        buf
    }

    fn set_direct(&mut self, on: bool) -> Result<()> {
        let l = self.layout;
        self.with_bus(|e| {
            e.write(l.direct_select, u8::from(on))?;
            e.write(l.apply, APPLY_VAL)
        })?;
        self.direct_active = on;
        self.last.iter_mut().for_each(|b| *b = None);
        Ok(())
    }

    fn effect_mode(&mut self, code: u8, settings: &ModeSettings) -> Result<()> {
        let l = self.layout;
        let color = settings.colors.first().copied().unwrap_or(Rgb::WHITE);
        let uses_color = matches!(code, 0x01 | 0x02);
        let effect = self.physical(&vec![color; self.leds]);
        // Modes without a speed or direction parameter get 0, as upstream.
        let speed = if matches!(code, 0x02 | 0x04 | 0x05) {
            speed_code(settings.speed)
        } else {
            0
        };
        let dir = if code == 0x05 {
            let right = settings.direction == Some(Direction::Right);
            u8::from(right != l.invert_direction)
        } else {
            0
        };
        self.with_bus(|e| {
            if uses_color {
                for (i, chunk) in effect.chunks(MAX_BLOCK).enumerate() {
                    e.write_block(l.effect_colors + (i * MAX_BLOCK) as u16, chunk)?;
                }
                e.write(l.apply, APPLY_VAL)?;
            }
            e.write(l.mode, code)?;
            e.write(l.speed, speed)?;
            e.write(l.direction, dir)?;
            e.write(l.apply, APPLY_VAL)?;
            e.write(l.direct_select, 0)?;
            e.write(l.apply, APPLY_VAL)
        })?;
        self.direct_active = false;
        Ok(())
    }
}

impl Device for EneDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        if self.closed {
            return Err(closed_error(&self.info.id));
        }
        let mode = mode_at(&self.info, index, settings)?;
        let result = if mode == "Direct" {
            self.set_direct(true)
        } else {
            let code = mode_code(&mode).ok_or_else(|| Error::internal("unknown ENE mode"))?;
            self.effect_mode(code, settings)
        };
        if let Err(e) = &result {
            tracing::warn!(device_id = %self.info.id, bus = "smbus", driver = self.driver, mode = %mode, error = %e, "mode change failed");
        }
        result
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        if self.closed {
            return Err(closed_error(&self.info.id));
        }
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params(
                "SMBus lighting devices take RGB frames",
            ));
        };
        if !self.direct_active {
            self.set_direct(true)?;
        }
        let buf = self.physical(colors);
        let base = self.layout.direct_colors;
        let mut last = std::mem::take(&mut self.last);
        let r = self.with_bus(|e| {
            for (i, chunk) in buf.chunks(MAX_BLOCK).enumerate() {
                let block: [u8; 3] = [chunk[0], chunk[1], chunk[2]];
                if last[i] == Some(block) {
                    continue;
                }
                last[i] = None;
                e.write_block(base + (i * MAX_BLOCK) as u16, chunk)?;
                last[i] = Some(block);
            }
            Ok(())
        });
        self.last = last;
        r
    }

    fn close(&mut self) -> Result<()> {
        self.closed = true;
        Ok(())
    }
}

/// Whether anything acknowledges a read at `addr` (mirror register read, read-only).
fn answers(bus: &mut dyn I2cBus, addr: u8) -> bool {
    bus.read_byte_data(addr, 0xA0).is_ok()
}

/// Move the ENE DIMM controllers sharing [`ENE_SHARED_ADDRESS`] to free addresses from
/// [`ENE_REMAP_TARGETS`] (upstream `DetectENESMBusDRAMControllers`). Runs only with
/// `[smbus] allow_remap = true`, after the shared address passed the mirror, Micron and
/// device-string checks. Before every step the shared address must still pass the mirror
/// test and the target must not answer. Returns the addresses that now answer.
///
/// Each step (slot index, new address, parking the pointers) is one [`grouped`] operation:
/// the controllers still at the shared address and the moved one at its new address get
/// their pointer parked on `park` (a direct-colour register) before the bus is released.
///
/// [`ENE_SHARED_ADDRESS`]: super::guard::ENE_SHARED_ADDRESS
pub fn remap_shared(bus: &mut dyn I2cBus, park: u16, pause: &dyn Fn(Duration)) -> Result<Vec<u8>> {
    let shared = super::guard::ENE_SHARED_ADDRESS;
    let mut g = Guard::new(bus, ENE_DRAM_ADDRESSES, ENE_DRIVER);
    let mut moved = Vec::new();
    let mut targets = ENE_REMAP_TARGETS.iter().copied().peekable();
    for slot in 0..8u8 {
        if !ene_mirror(&mut g, shared).passed {
            break;
        }
        // Next target that nothing answers at.
        let target = loop {
            match targets.peek().copied() {
                Some(t) if answers(&mut g, t) => {
                    targets.next();
                }
                other => break other,
            }
        };
        let Some(target) = target else { break };
        grouped(&mut g, |b| {
            {
                let mut ene = Ene::new(b, shared).with_park(park);
                ene.write_checked(REG_SLOT_INDEX, slot, true)?;
                ene.write_checked(REG_I2C_ADDRESS, target << 1, true)?;
            }
            // The controllers left at the shared address saw both pointer writes.
            if let Err(e) = Ene::pointer_on(b, shared, park) {
                tracing::debug!(bus = "smbus", driver = ENE_DRIVER, error = %e, "no controller left at the shared address to park");
            }
            pause(ADDRESS_DELAY);
            // The moved controller keeps its pointer on the address register.
            if let Err(e) = Ene::pointer_on(b, target, park) {
                tracing::debug!(bus = "smbus", driver = ENE_DRIVER, address = target, error = %e, "moved controller did not take the pointer park");
            }
            Ok(())
        })?;
        if answers(&mut g, target) {
            tracing::info!(
                bus = "smbus",
                driver = ENE_DRIVER,
                slot,
                address = target,
                "remapped ENE DIMM controller"
            );
            moved.push(target);
            targets.next();
        }
    }
    Ok(moved)
}

/// What open() learned about an ENE controller.
pub struct EneIdentity {
    pub model: EneModel,
    pub string: String,
    pub zones: Vec<Zone>,
}

/// Re-verify and identify the ENE controller at `addr` (mirror test, Micron fence, device
/// string, config table). Only register-pointer writes are sent.
pub fn identify(bus: &mut dyn I2cBus, addr: u8) -> Result<EneIdentity> {
    let addrs = [addr];
    let mut g = Guard::new(bus, &addrs, ENE_DRIVER);
    if !ene_mirror(&mut g, addr).passed {
        return Err(Error::unsupported(format!(
            "no ENE controller at 0x{addr:02x} any more (mirror test failed)"
        ))
        .with_reason(REASON_SIGNATURE_MISMATCH));
    }
    let mut ene = Ene::new(&mut g, addr);
    let micron = ene.read_n(REG_MICRON_CHECK, 16)?;
    if micron.starts_with(b"Micron") {
        return Err(Error::unsupported(format!(
            "the controller at 0x{addr:02x} is a Micron/Crucial module, not an ENE DIMM_LED"
        ))
        .with_reason(REASON_MICRON_FENCED));
    }
    let string = device_string(&ene.read_n(REG_DEVICE_NAME, 16)?);
    let Some(model) = ENE_MODELS.iter().find(|m| m.id == string).copied() else {
        return Err(Error::unsupported(format!(
            "unknown ENE controller '{string}' at 0x{addr:02x}; it is left alone"
        ))
        .with_reason(REASON_UNKNOWN_CONTROLLER)
        .with_hint("Only known ENE device strings are driven. Please report the string with `lightsmith` logs so it can be added after review."));
    };
    let addr_fits = match model.kind {
        DeviceKind::Dram => ENE_DRAM_ADDRESSES.contains(&addr),
        _ => ENE_MOBO_ADDRESSES.contains(&addr),
    };
    if !addr_fits {
        return Err(Error::unsupported(format!(
            "ENE controller '{string}' answered at 0x{addr:02x}, an unexpected address for it"
        ))
        .with_reason(REASON_UNKNOWN_CONTROLLER));
    }
    let cfg = ene.read_n(REG_CONFIG_TABLE, 64)?;
    // Leave the register pointer on a plain colour register, not inside the config table:
    // a stray data byte from another program must not land there.
    let park = park_register(&model);
    grouped(&mut g, |b| Ene::pointer_on(b, addr, park))?;
    let zones = zones_from_config(&model, &cfg)?;
    Ok(EneIdentity {
        model,
        string,
        zones,
    })
}

fn caps() -> Caps {
    super::caps(true, false)
}

/// Open an ENE controller. No lighting register is written here.
pub fn open_ene(host: Arc<Host>, id: DeviceId, addr: u8, location: String) -> Result<EneDevice> {
    // Identification moves the controller's register pointer, so it is refused too while
    // another lighting tool may be using the same pointer.
    host.check_conflicts()?;
    let ident = {
        let mut bus = host.lock();
        identify(&mut *bus, addr)?
    };
    let leds: usize = ident.zones.iter().map(Zone::len).sum();
    let (vendor, name) = match ident.model.kind {
        DeviceKind::Dram => ("ENE", format!("ENE DRAM ({})", ident.string)),
        _ => ("ASUS", format!("ASUS Aura motherboard ({})", ident.string)),
    };
    let info = DeviceInfo {
        id,
        kind: ident.model.kind,
        vendor: vendor.into(),
        name,
        location,
        serial: None,
        zones: ident.zones,
        modes: modes(),
        caps: caps(),
        min_frame_interval: MIN_FRAME_INTERVAL,
        keepalive_interval: None,
        model: None,
        firmware_version: Some(ident.string),
        properties: Vec::new(),
    };
    info.validate()?;
    Ok(EneDevice {
        info,
        host,
        addr,
        layout: if ident.model.v2 {
            ENE_LAYOUT_V2
        } else {
            ENE_LAYOUT_V1
        },
        leds,
        driver: ENE_DRIVER,
        direct_active: false,
        last: vec![None; leds],
        closed: false,
    })
}

/// Open a T-Force Xtreem module after re-verifying its mirror registers.
pub fn open_xtreem(host: Arc<Host>, id: DeviceId, addr: u8, location: String) -> Result<EneDevice> {
    {
        let mut bus = host.lock();
        let addrs = [addr];
        let mut g = Guard::new(&mut *bus, &addrs, XTREEM_DRIVER);
        if !xtreem_mirror(&mut g, addr).passed {
            return Err(Error::unsupported(format!(
                "no T-Force Xtreem controller at 0x{addr:02x} any more (mirror test failed)"
            ))
            .with_reason(REASON_SIGNATURE_MISMATCH));
        }
    }
    let info = DeviceInfo {
        id,
        kind: DeviceKind::Dram,
        vendor: "TeamGroup".into(),
        name: "T-Force Xtreem ARGB".into(),
        location,
        serial: None,
        zones: vec![Zone::linear("DRAM", XTREEM_LED_COUNT, None)?],
        modes: modes(),
        caps: caps(),
        min_frame_interval: MIN_FRAME_INTERVAL,
        keepalive_interval: None,
        model: None,
        firmware_version: None,
        properties: Vec::new(),
    };
    info.validate()?;
    Ok(EneDevice {
        info,
        host,
        addr,
        layout: XTREEM_LAYOUT,
        leds: XTREEM_LED_COUNT,
        driver: XTREEM_DRIVER,
        direct_active: false,
        last: vec![None; XTREEM_LED_COUNT],
        closed: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_check_refuses_save_and_non_lighting_registers() {
        assert!(check_write(REG_APPLY, &[APPLY_VAL], false).is_ok());
        assert!(check_write(REG_APPLY, &[FORBIDDEN_SAVE_VAL], false).is_err());
        assert!(check_write(XTREEM_REG_APPLY, &[FORBIDDEN_SAVE_VAL], false).is_err());
        assert!(check_write(REG_APPLY, &[0x02], false).is_err());
        assert!(check_write(REG_SLOT_INDEX, &[0], false).is_err());
        assert!(check_write(REG_I2C_ADDRESS, &[0xE0], false).is_err());
        assert!(check_write(REG_SLOT_INDEX, &[0], true).is_ok());
        assert!(check_write(REG_DEVICE_NAME, &[0], false).is_err());
        assert!(check_write(REG_CONFIG_TABLE, &[0], false).is_err());
        assert!(check_write(0x800C, &[1, 2, 3], false).is_ok());
        // A block may not run out of its colour region.
        assert!(check_write(0x800E, &[1, 2, 3], false).is_err());
        assert!(check_write(0x8000, &[1, 2, 3, 4], false).is_err());
        assert!(check_write(0xE12A, &[1, 2, 3], false).is_ok());
    }

    #[test]
    fn park_registers_are_plain_colour_registers() {
        for m in ENE_MODELS {
            let r = park_register(m);
            assert!(check_write(r, &[0], false).is_ok());
            assert!(!must_park_after(r));
        }
        assert!(check_write(XTREEM_REG_COLORS_DIRECT, &[0], false).is_ok());
        for r in [REG_APPLY, XTREEM_REG_APPLY, REG_SLOT_INDEX, REG_I2C_ADDRESS] {
            assert!(must_park_after(r));
        }
    }

    #[test]
    fn xtreem_zigzag() {
        let order: Vec<usize> = (0..15).map(xtreem_led_offset).collect();
        assert_eq!(order, [0, 14, 1, 13, 2, 12, 3, 11, 4, 10, 5, 9, 6, 8, 7]);
    }

    #[test]
    fn device_string_and_config_table() {
        assert_eq!(device_string(b"DIMM_LED-0103\0\0\0"), "DIMM_LED-0103");
        assert_eq!(device_string(b"AUMA0-E6K5-0104X"), "AUMA0-E6K5-0104");
        let model = ENE_MODELS[1];
        let mut cfg = [0u8; 64];
        cfg[0x02] = 5;
        cfg[0x03] = 5;
        cfg[0x13] = 0x8A;
        let zones = zones_from_config(&model, &cfg).unwrap();
        assert_eq!(zones.len(), 1);
        assert_eq!(zones[0].name(), "DRAM");
        assert_eq!(zones[0].len(), 5);
        cfg[0x02] = 6;
        assert!(zones_from_config(&model, &cfg).is_err());
        cfg[0x02] = 0;
        cfg[0x03] = 0;
        assert!(zones_from_config(&model, &cfg).is_err());
    }
}
