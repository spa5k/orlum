// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from OpenRGB: Controllers/CorsairHydroPlatinumController/CorsairHydroPlatinumController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/CorsairHydroPlatinumController/CorsairHydroPlatinumControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream copyright: Kasper, 2021; Nikola Jurkovic (jurkovic.nikola), 2025; part of the OpenRGB project.
// Ported from liquidctl: liquidctl/driver/hydro_platinum.py @ 292dc561361cfbc0cdee155c26662131fe160989 (GPL-3.0-or-later)
// Upstream copyright: Jonas Malaco and contributors (liquidctl).
// Copyright (C) 2026 Lightsmith contributors
//! `corsair_hydro_platinum`: lighting of the Corsair Hydro Platinum, Pro XT and Elite RGB
//! all-in-one coolers. Experimental. **Lighting only.**
//!
//! Every report is 65 bytes (report id 0 included): `[1] = 0x3F`, `[2] = (sequence << 3) |
//! command`, data at 3..64, `[64]` = CRC-8 (polynomial `0x07`, init 0) over bytes 2..64.
//! The sequence number rolls 1..=31 and advances on every report.
//!
//! - open: the three lighting set-up tables (commands 1, 2, 3, the same "magic" tables
//!   OpenRGB and liquidctl send before their first colour write); the first reply carries
//!   the firmware version.
//! - frame: BGR triplets, 20 LEDs per report, commands 4, 5 and 6 (up to 48 LEDs).
//! - close: OpenRGB's hardware-lighting tables in the order 2, 3, 4, 1, also when dropped.
//!
//! The cooling command (command 0 or 3 with sub-command `0x14` at byte 3, which carries the
//! pump mode and the fan duties and curves) and the status command (`0xFF`) are never sent:
//! [`Session::packet`] refuses them. No lighting report contains a cooling field. Each report
//! is followed by a 5 ms pause (upstream: it keeps the pump MCU from soft-locking).
//!
//! Layout: the pump head has 16 LEDs; the fan LEDs follow (liquidctl's counts: 4 per fan on
//! the H100i/H115i Platinum, 16 per fan on the H100i Platinum SE, none on Pro XT and Elite).

use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use lightsmith_core::{
    DeviceId, DeviceInfo, DeviceKind, Error, ModeInfo, ModeParams, ModeSettings, Result, Rgb, Zone,
};

use super::{VID, direct_caps, hid, traffic_lock, unsupported, with_device};
use crate::hid::{HidCandidate, HidInterface};
use crate::transport::Transport;
use crate::{Candidate, Detector, Device, Frame, Stability, check_frame_len};

/// Driver name.
pub const DRIVER: &str = "corsair_hydro_platinum";

/// Report size including the report id byte.
pub const REPORT_LEN: usize = 65;
/// Byte 1 of every report.
pub const PREFIX: u8 = 0x3F;

/// Lighting set-up tables (low 3 bits of byte 2).
pub const CMD_MAGIC_1: u8 = 0b001;
pub const CMD_MAGIC_2: u8 = 0b010;
pub const CMD_MAGIC_3: u8 = 0b011;
/// Colour reports for LEDs 0..20, 20..40 and 40..48.
pub const CMD_SET_LIGHTING_1: u8 = 0b100;
pub const CMD_SET_LIGHTING_2: u8 = 0b101;
pub const CMD_SET_LIGHTING_3: u8 = 0b110;

/// Cooling feature selectors and sub-command (liquidctl); never sent by this driver.
const FEATURE_COOLING: u8 = 0b000;
const FEATURE_COOLING2: u8 = 0b011;
const SUB_SET_COOLING: u8 = 0x14;
/// Status sub-command of [`FEATURE_COOLING`].
#[cfg(test)]
const SUB_GET_STATUS: u8 = 0xFF;

/// LEDs per colour report.
pub const LEDS_PER_REPORT: usize = 20;
/// LEDs on the pump head.
pub const PUMP_LEDS: usize = 16;
/// Most LEDs the three colour reports can carry.
pub const MAX_LEDS: usize = 48;

/// Pause after every report.
pub const REPORT_DELAY: Duration = Duration::from_millis(5);
const READ_TIMEOUT: Duration = Duration::from_millis(100);
/// At most 20 frames per second (up to three reports and 15 ms of pauses each).
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(50);

/// Set-up table 1, sent with command 1 on open.
pub const MAGIC_1: [u8; 61] = [
    0x01, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x7F,
    0x7F, 0x7F, 0x7F, 0xFF, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0xFF,
    0xFF, 0xFF, 0xFF, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
];
/// Set-up table 2 (LED indices 0..40), command 2.
pub const MAGIC_2: [u8; 61] = [
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F,
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F,
    0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
];
/// Set-up table 3 (LED indices 40..80), command 3.
pub const MAGIC_3: [u8; 61] = [
    0x28, 0x29, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37,
    0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47,
    0x48, 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
];

/// Hardware-lighting table 1, command 1 (sent last on close).
pub const HW_MAGIC_1: [u8; 61] = [
    0x00, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x7F,
    0x7F, 0x7F, 0x7F, 0x7F, 0x09, 0x20, 0x07, 0x00, 0x0B, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0xFF,
    0xFF, 0xFF, 0xFF, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
];
/// Hardware-lighting table 2, command 2.
pub const HW_MAGIC_2: [u8; 61] = [
    0x0A, 0x01, 0x04, 0x07, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x00, 0x01, 0x02, 0x03, 0x04,
    0x01, 0x0A, 0x07, 0x04, 0x0B, 0x0A, 0x09, 0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01, 0x00,
    0x01, 0x0A, 0x07, 0x04, 0x01, 0x0A, 0x09, 0x08, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
];
/// Hardware-lighting table 3, command 3.
pub const HW_MAGIC_3: [u8; 61] = [
    0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01, 0x00, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C,
    0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C,
    0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
];
/// Hardware-lighting table 4, command 4 (a BGR colour report).
pub const HW_MAGIC_4: [u8; 61] = [
    0x00, 0x00, 0xFF, 0x00, 0x4A, 0xFF, 0x00, 0x94, 0xFF, 0x00, 0xDF, 0xFF, 0x00, 0xFF, 0xAA, 0x00,
    0xFF, 0x15, 0x7F, 0x7F, 0x00, 0xFA, 0x00, 0x06, 0xDB, 0x00, 0x32, 0xD7, 0x00, 0x58, 0xF6, 0x00,
    0x76, 0x94, 0x00, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// CRC-8, polynomial `0x07`, init 0, no reflection, no final XOR (the "PEC" of both
/// upstream drivers).
pub fn crc8(data: &[u8]) -> u8 {
    data.iter().fold(0u8, |mut crc, &byte| {
        crc ^= byte;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
        }
        crc
    })
}

/// Whether a report with this command and data would be a cooling or status command (or a
/// command outside the six lighting ones).
fn is_cooling(command: u8, data: &[u8]) -> bool {
    command == FEATURE_COOLING
        || command > CMD_SET_LIGHTING_3
        || (command == FEATURE_COOLING2 && data.first() == Some(&SUB_SET_COOLING))
}

/// One supported cooler.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    pub pid: u16,
    pub name: &'static str,
    /// RGB fans liquidctl counts (0 on Pro XT and Elite).
    pub fans: u8,
    /// LEDs per RGB fan.
    pub fan_leds: u8,
}

impl Row {
    /// LEDs of the fans together.
    pub fn fan_led_count(&self) -> usize {
        usize::from(self.fans) * usize::from(self.fan_leds)
    }

    /// LEDs in a frame: the pump head, then the fans.
    pub fn led_count(&self) -> usize {
        PUMP_LEDS + self.fan_led_count()
    }

    fn zones(&self) -> Result<Vec<Zone>> {
        let mut zones = vec![Zone::linear("Pump", PUMP_LEDS, None)?];
        if self.fan_led_count() > 0 {
            zones.push(Zone::linear("Fans", self.fan_led_count(), None)?);
        }
        Ok(zones)
    }
}

const fn row(pid: u16, name: &'static str, fans: u8, fan_leds: u8) -> Row {
    Row {
        pid,
        name,
        fans,
        fan_leds,
    }
}

/// Every cooler OpenRGB's Hydro Platinum detector registers. Fan LED counts are
/// liquidctl's; `0c2d` (not in liquidctl) is taken as a Pro XT.
pub static DEVICES: &[Row] = &[
    row(0x0C18, "Hydro H100i Platinum", 2, 4),
    row(0x0C19, "Hydro H100i Platinum SE", 2, 16),
    row(0x0C17, "Hydro H115i Platinum", 2, 4),
    row(0x0C29, "Hydro H60i Pro XT", 0, 0),
    row(0x0C20, "Hydro H100i Pro XT", 0, 0),
    row(0x0C2D, "Hydro H100i Pro XT v2", 0, 0),
    row(0x0C21, "Hydro H115i Pro XT", 0, 0),
    row(0x0C22, "Hydro H150i Pro XT", 0, 0),
    row(0x0C35, "iCUE H100i Elite RGB", 0, 0),
    row(0x0C36, "iCUE H115i Elite RGB", 0, 0),
    row(0x0C37, "iCUE H150i Elite RGB", 0, 0),
    row(0x0C40, "iCUE H100i Elite RGB (White)", 0, 0),
    row(0x0C41, "iCUE H150i Elite RGB (White)", 0, 0),
];

/// The row for a PID.
pub fn device_row(pid: u16) -> Option<&'static Row> {
    DEVICES.iter().find(|r| r.pid == pid)
}

/// Sequence number the next opened cooler starts after, so that re-opening a cooler in the
/// same process does not restart at 1 (liquidctl keeps it across runs because constant
/// sequence numbers can hang the cooler).
static LAST_SEQUENCE: AtomicU8 = AtomicU8::new(0);

/// Protocol state of one opened cooler.
#[derive(Debug)]
pub struct Session {
    /// Last sequence number used (1..=31, 0 before the first report).
    pub sequence: u8,
    pub firmware: Option<[u8; 3]>,
    pub led_count: usize,
}

impl Session {
    /// A session whose first report uses the sequence number after `last`.
    pub fn new(last: u8, led_count: usize) -> Self {
        Self {
            sequence: last % 32,
            firmware: None,
            led_count,
        }
    }

    fn next_sequence(&mut self) -> u8 {
        self.sequence = if self.sequence < 31 {
            self.sequence + 1
        } else {
            1
        };
        self.sequence
    }

    /// Build one report: prefix, sequence and command, `data` from byte 3, CRC at 64.
    /// Refuses the cooling and status commands.
    pub fn packet(&mut self, command: u8, data: &[u8]) -> Result<Vec<u8>> {
        if is_cooling(command, data) || data.len() > REPORT_LEN - 4 {
            return Err(Error::internal(format!(
                "corsair_hydro_platinum refuses report command {command:#05b}"
            )));
        }
        let mut buf = vec![0u8; REPORT_LEN];
        buf[1] = PREFIX;
        buf[2] = (self.next_sequence() << 3) | command;
        buf[3..3 + data.len()].copy_from_slice(data);
        buf[REPORT_LEN - 1] = crc8(&buf[2..REPORT_LEN - 1]);
        Ok(buf)
    }

    /// Send one report; with `read`, wait for the reply and keep the first firmware
    /// version seen.
    fn send(&mut self, t: &mut dyn Transport, command: u8, data: &[u8], read: bool) -> Result<()> {
        let buf = self.packet(command, data)?;
        t.write(&buf)?;
        if read {
            let mut reply = [0u8; REPORT_LEN - 1];
            let n = t.read_timeout(&mut reply, READ_TIMEOUT)?;
            if n > 3 {
                if crc8(&reply[1..n]) != 0 {
                    tracing::debug!(
                        bus = "hid",
                        driver = DRIVER,
                        "Hydro Platinum reply checksum does not match"
                    );
                }
                if self.firmware.is_none() {
                    self.firmware = Some([reply[2] >> 4, reply[2] & 0x0F, reply[3]]);
                }
            }
        }
        std::thread::sleep(REPORT_DELAY);
        Ok(())
    }

    /// Send the lighting set-up tables.
    pub fn open(&mut self, t: &mut dyn Transport) -> Result<()> {
        let _guard = traffic_lock();
        self.send(t, CMD_MAGIC_1, &MAGIC_1, true)?;
        self.send(t, CMD_MAGIC_2, &MAGIC_2, true)?;
        self.send(t, CMD_MAGIC_3, &MAGIC_3, true)?;
        Ok(())
    }

    /// The colour reports for one frame: (command, BGR data) pairs.
    pub fn color_reports(colors: &[Rgb]) -> Vec<(u8, Vec<u8>)> {
        let commands = [CMD_SET_LIGHTING_1, CMD_SET_LIGHTING_2, CMD_SET_LIGHTING_3];
        let colors = &colors[..colors.len().min(MAX_LEDS)];
        let mut out: Vec<(u8, Vec<u8>)> = colors
            .chunks(LEDS_PER_REPORT)
            .zip(commands)
            .map(|(chunk, cmd)| (cmd, chunk.iter().flat_map(|c| [c.b, c.g, c.r]).collect()))
            .collect();
        if out.is_empty() {
            out.push((CMD_SET_LIGHTING_1, Vec::new()));
        }
        out
    }

    /// Send one frame of colours (pump LEDs first, then the fans).
    pub fn write_colors(&mut self, t: &mut dyn Transport, colors: &[Rgb]) -> Result<()> {
        let reports = Self::color_reports(colors);
        let _guard = traffic_lock();
        for (cmd, data) in reports {
            self.send(t, cmd, &data, false)?;
        }
        Ok(())
    }

    /// Hand lighting back to the cooler: hardware tables 2, 3, 4, 1.
    pub fn close(&mut self, t: &mut dyn Transport) -> Result<()> {
        let _guard = traffic_lock();
        let result = [
            (CMD_MAGIC_2, &HW_MAGIC_2),
            (CMD_MAGIC_3, &HW_MAGIC_3),
            (CMD_SET_LIGHTING_1, &HW_MAGIC_4),
            (CMD_MAGIC_1, &HW_MAGIC_1),
        ]
        .into_iter()
        .try_for_each(|(cmd, table)| self.send(t, cmd, table, true));
        LAST_SEQUENCE.store(self.sequence, Ordering::Relaxed);
        result
    }
}

/// The Hydro Platinum detector.
pub static DETECTOR: HydroPlatinumDetector = HydroPlatinumDetector;

/// Claims table VID:PIDs (any interface; upstream opens the device's only HID collection).
pub struct HydroPlatinumDetector;

/// The HID collection the driver opens: the first one of `h`.
pub fn lighting_interface(h: &HidCandidate) -> Option<&HidInterface> {
    h.interfaces.first()
}

impl Detector for HydroPlatinumDetector {
    fn name(&self) -> &'static str {
        DRIVER
    }

    fn stability(&self) -> Stability {
        Stability::Experimental
    }

    fn matches(&self, c: &Candidate) -> bool {
        hid(c).is_some_and(|h| {
            h.vid == VID && device_row(h.pid).is_some() && lighting_interface(h).is_some()
        })
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        hid(c).map(|h| h.id.clone())
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h =
            hid(c).ok_or_else(|| Error::internal("corsair_hydro_platinum: not a HID candidate"))?;
        open_hid(h)
    }
}

#[cfg(windows)]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    let iface = lighting_interface(h).ok_or_else(|| {
        unsupported(
            format!("{} has no HID collection", h.id),
            "expected the cooler's HID interface",
        )
    })?;
    let transport = super::open_transport(iface, &format!("Hydro Platinum interface of {}", h.id))?;
    Ok(Box::new(HydroPlatinumDevice::open(transport, h)?))
}

#[cfg(not(windows))]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    Err(unsupported(
        format!("HID devices are not supported on this OS ({})", h.id),
        "Corsair Hydro Platinum coolers are only supported on Windows",
    ))
}

/// An opened Hydro Platinum, Pro XT or Elite RGB cooler.
pub struct HydroPlatinumDevice {
    info: DeviceInfo,
    transport: Box<dyn Transport>,
    session: Session,
    closed: bool,
}

impl HydroPlatinumDevice {
    /// Run the open sequence on `transport`, continuing the process-wide sequence number.
    pub fn open(transport: Box<dyn Transport>, h: &HidCandidate) -> Result<Self> {
        Self::open_after(transport, h, LAST_SEQUENCE.load(Ordering::Relaxed))
    }

    /// Run the open sequence with the first report using the sequence number after `last`.
    pub fn open_after(
        mut transport: Box<dyn Transport>,
        h: &HidCandidate,
        last: u8,
    ) -> Result<Self> {
        let row = device_row(h.pid).ok_or_else(|| {
            unsupported(
                format!("{} is not in the Hydro Platinum table", h.id),
                "this Corsair device is not supported by corsair_hydro_platinum",
            )
        })?;
        let mut session = Session::new(last, row.led_count());
        if let Err(e) = session.open(transport.as_mut()) {
            // Some set-up tables may have gone out: hand the lighting back before failing.
            let _ = session.close(transport.as_mut());
            return Err(with_device(&h.id, &e));
        }
        let info = DeviceInfo {
            id: h.id.clone(),
            kind: DeviceKind::Cooler,
            vendor: "Corsair".into(),
            name: format!("Corsair {}", row.name),
            location: format!("HID: {}", h.location),
            serial: h.serial.clone(),
            zones: row.zones()?,
            modes: vec![ModeInfo::new("Direct", ModeParams::default())],
            caps: direct_caps(),
            min_frame_interval: MIN_FRAME_INTERVAL,
            keepalive_interval: None,
            model: None,
            firmware_version: session
                .firmware
                .map(|[major, minor, patch]| format!("{major}.{minor}.{patch}")),
            properties: Vec::new(),
        };
        info.validate()?;
        tracing::info!(
            device_id = %h.id,
            bus = "hid",
            driver = DRIVER,
            leds = row.led_count(),
            "Corsair Hydro Platinum opened (lighting only)"
        );
        Ok(Self {
            info,
            transport,
            session,
            closed: false,
        })
    }

    fn check_open(&self) -> Result<()> {
        if self.closed {
            return Err(Error::device_io(format!(
                "device '{}' is closed",
                self.info.id
            )));
        }
        Ok(())
    }
}

impl Device for HydroPlatinumDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        self.check_open()?;
        let mode = self.info.modes.get(index).ok_or_else(|| {
            Error::not_found(format!(
                "mode index {index} not found on device '{}'",
                self.info.id
            ))
        })?;
        mode.params.validate(settings)
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        self.check_open()?;
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params(
                "Corsair Hydro Platinum coolers take RGB frames",
            ));
        };
        self.session.write_colors(self.transport.as_mut(), colors)
    }

    fn close(&mut self) -> Result<()> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        let result = self.session.close(self.transport.as_mut());
        if let Err(error) = &result {
            tracing::warn!(
                device_id = %self.info.id,
                bus = "hid",
                driver = DRIVER,
                %error,
                "could not switch the cooler back to hardware lighting"
            );
        }
        tracing::info!(
            device_id = %self.info.id,
            bus = "hid",
            driver = DRIVER,
            "Corsair Hydro Platinum released to hardware lighting"
        );
        result
    }
}

impl Drop for HydroPlatinumDevice {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::corsair::test_util::{Shared, candidate, hid as hid_of, report};

    /// A 64-byte reply (no report id); firmware 1.1.15 in bytes 2..4.
    fn reply() -> Vec<u8> {
        let mut r = report(64, 0, &[0xFF, 0x08, 0x11, 0x0F]);
        r[63] = crc8(&r[1..63]);
        r
    }

    /// The report the cooler should receive: sequence `seq`, `command`, `data`.
    fn golden(seq: u8, command: u8, data: &[u8]) -> Vec<u8> {
        let mut r = report(REPORT_LEN, 1, &[PREFIX, (seq << 3) | command]);
        r[3..3 + data.len()].copy_from_slice(data);
        r[64] = crc8(&r[2..64]);
        r
    }

    fn open(pid: u16, last: u8) -> (HydroPlatinumDevice, Shared) {
        let c = candidate(VID, pid, &[(0, 0xFF00, 0x01)]);
        assert!(DETECTOR.matches(&c));
        let t = Shared::new(vec![reply(), reply(), reply()]);
        let dev =
            HydroPlatinumDevice::open_after(Box::new(t.clone()), hid_of(&c), last).expect("open");
        (dev, t)
    }

    #[test]
    fn crc8_matches_the_upstream_table() {
        // Entries 1, 2, 0x80 and 0xFF of OpenRGB's CRC_TABLE.
        assert_eq!(crc8(&[0x01]), 0x07);
        assert_eq!(crc8(&[0x02]), 0x0E);
        assert_eq!(crc8(&[0x80]), 0x89);
        assert_eq!(crc8(&[0xFF]), 0xF3);
        // CRC-8 check value for "123456789".
        assert_eq!(crc8(b"123456789"), 0xF4);
    }

    #[test]
    fn table_and_matching() {
        assert_eq!(DEVICES.len(), 13);
        let mut pids: Vec<u16> = DEVICES.iter().map(|r| r.pid).collect();
        pids.sort_unstable();
        pids.dedup();
        assert_eq!(pids.len(), 13, "PIDs are unique");
        for r in DEVICES {
            assert!(r.led_count() <= MAX_LEDS, "{}", r.name);
            r.zones().expect("zones");
        }
        assert_eq!(device_row(0x0C18).map(Row::led_count), Some(24));
        assert_eq!(device_row(0x0C19).map(Row::led_count), Some(48));
        assert_eq!(device_row(0x0C37).map(Row::led_count), Some(16));
        // Commander Core, iCUE LINK hub, an H100i PRO RGB (USB bulk, no transport).
        for pid in [0x0C1C, 0x0C3F, 0x0C15] {
            assert!(!DETECTOR.matches(&candidate(VID, pid, &[(0, 0xFF00, 1)])));
        }
        assert!(!DETECTOR.matches(&candidate(0x046D, 0x0C18, &[(0, 0xFF00, 1)])));
        assert!(!DETECTOR.matches(&candidate(VID, 0x0C18, &[])));
        assert_eq!(DETECTOR.stability(), Stability::Experimental);
    }

    #[test]
    fn cooling_and_status_commands_are_refused() {
        let mut s = Session::new(0, 16);
        assert!(s.packet(FEATURE_COOLING, &[SUB_SET_COOLING]).is_err());
        assert!(s.packet(FEATURE_COOLING, &[SUB_GET_STATUS]).is_err());
        assert!(s.packet(FEATURE_COOLING2, &[SUB_SET_COOLING]).is_err());
        assert!(s.packet(0b111, &[]).is_err());
        assert_eq!(s.sequence, 0, "refused reports use no sequence number");
        assert!(s.packet(CMD_MAGIC_3, &MAGIC_3).is_ok());
    }

    #[test]
    fn sequence_rolls_from_31_to_1() {
        let mut s = Session::new(30, 16);
        let seqs: Vec<u8> = (0..3)
            .map(|_| s.packet(CMD_SET_LIGHTING_1, &[]).expect("packet")[2] >> 3)
            .collect();
        assert_eq!(seqs, [31, 1, 2]);
    }

    /// H100i Platinum: 24 LEDs, so two colour reports per frame.
    #[test]
    fn platinum_open_frame_close() {
        let (mut dev, t) = open(0x0C18, 0);
        assert_eq!(
            t.take_writes(),
            vec![
                golden(1, CMD_MAGIC_1, &MAGIC_1),
                golden(2, CMD_MAGIC_2, &MAGIC_2),
                golden(3, CMD_MAGIC_3, &MAGIC_3),
            ]
        );
        assert_eq!(dev.info().kind, DeviceKind::Cooler);
        let names: Vec<&str> = dev.info().zones.iter().map(|z| z.name()).collect();
        assert_eq!(names, ["Pump", "Fans"]);
        assert_eq!(dev.info().led_count(), 24);
        assert_eq!(dev.info().firmware_version.as_deref(), Some("1.1.15"));
        assert_eq!(dev.info().keepalive_interval, None);

        let colors: Vec<Rgb> = (0..24u8)
            .map(|i| Rgb {
                r: i,
                g: 0x40,
                b: 0x80,
            })
            .collect();
        dev.write_frame(Frame::Rgb(&colors)).expect("frame");
        let bgr = |range: std::ops::Range<u8>| -> Vec<u8> {
            range.flat_map(|i| [0x80, 0x40, i]).collect()
        };
        assert_eq!(
            t.take_writes(),
            vec![
                golden(4, CMD_SET_LIGHTING_1, &bgr(0..20)),
                golden(5, CMD_SET_LIGHTING_2, &bgr(20..24)),
            ]
        );

        for _ in 0..4 {
            t.push_read(reply());
        }
        drop(dev);
        let writes = t.take_writes();
        assert_eq!(
            writes,
            vec![
                golden(6, CMD_MAGIC_2, &HW_MAGIC_2),
                golden(7, CMD_MAGIC_3, &HW_MAGIC_3),
                golden(8, CMD_SET_LIGHTING_1, &HW_MAGIC_4),
                golden(9, CMD_MAGIC_1, &HW_MAGIC_1),
            ],
            "close restores hardware lighting"
        );
        assert_eq!(t.remaining_reads(), 0);
    }

    /// Platinum SE: 48 LEDs in three reports; Elite: one report; no report is cooling.
    #[test]
    fn report_count_follows_led_count_and_never_cools() {
        let (mut se, t) = open(0x0C19, 29);
        let colors = vec![Rgb { r: 1, g: 2, b: 3 }; 48];
        se.write_frame(Frame::Rgb(&colors)).expect("frame");
        let writes = t.take_writes();
        assert_eq!(writes.len(), 3 + 3);
        let seqs: Vec<u8> = writes.iter().map(|w| w[2] >> 3).collect();
        assert_eq!(seqs, [30, 31, 1, 2, 3, 4], "rolling sequence");
        let cmds: Vec<u8> = writes[3..].iter().map(|w| w[2] & 0x07).collect();
        assert_eq!(cmds, [4, 5, 6]);
        assert_eq!(&writes[5][3..27], [3, 2, 1].repeat(8).as_slice());
        assert!(writes[5][27..64].iter().all(|&b| b == 0));
        for _ in 0..4 {
            t.push_read(reply());
        }
        drop(se);
        let mut all = writes;
        all.extend(t.take_writes());

        let (mut elite, t) = open(0x0C37, 0);
        elite
            .write_frame(Frame::Rgb(&[Rgb { r: 9, g: 9, b: 9 }; 16]))
            .expect("frame");
        let writes = t.take_writes();
        assert_eq!(writes.len(), 4, "three set-up tables and one colour report");
        all.extend(writes);
        for _ in 0..4 {
            t.push_read(reply());
        }
        drop(elite);
        all.extend(t.take_writes());

        for w in &all {
            assert_eq!(w.len(), REPORT_LEN);
            assert_eq!(w[1], PREFIX);
            assert_eq!(crc8(&w[2..64]), w[64]);
            assert!(!is_cooling(w[2] & 0x07, &w[3..64]), "{w:02x?}");
        }
    }

    #[test]
    fn failed_open_releases_the_cooler() {
        let c = candidate(VID, 0x0C20, &[(0, 0xFF00, 1)]);
        // The second set-up table gets no scripted reply: the transport fails.
        let t = Shared::new(vec![reply()]);
        assert!(HydroPlatinumDevice::open_after(Box::new(t.clone()), hid_of(&c), 0).is_err());
        let writes = t.take_writes();
        assert_eq!(
            writes.len(),
            3,
            "two set-up tables, then the first hardware table"
        );
        assert_eq!(writes[2], golden(3, CMD_MAGIC_2, &HW_MAGIC_2));
    }
}
