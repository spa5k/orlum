// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from OpenRGB: Controllers/CorsairCommanderCoreController/CorsairCommanderCoreController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/CorsairCommanderCoreController/CorsairCommanderCoreControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream copyright: Jeff P.; Nikola Jurkovic (jurkovic.nikola), 2025; part of the OpenRGB project.
// Reply layout of the LED count endpoint also checked against liquidctl
// docs/developer/protocol/commander_core.md (GPL-3.0-or-later, Copyright ParkerMc and contributors).
// Copyright (C) 2026 Lightsmith contributors
//! `corsair_commander_core`: Commander Core, Commander Core XT and Commander ST.
//! Experimental.
//!
//! Reports are `frame_len` bytes (report id 0 included) on the vendor collection of USB
//! interface 0, usage page `0xFF42` usage 1: `[1] = 0x08`, command at 2..4, data from 4.
//! Every command is answered by one input report whose byte 0 is 0.
//!
//! - open: firmware `02 13` (the original Commander Core with firmware 1.x uses 1025-byte
//!   reports), software mode `01 03 00 02`, then the connected LEDs: open endpoint
//!   `0D 00` + `20 00`, read `08 00` (data type `0F 00`, channel count, then per channel a
//!   mode word, 2 = connected, and an LED count word), close endpoint `05 01`.
//! - frame: open endpoint `0D 00` + `22 00`, write `06 00` (length + 2 LE, two zero bytes,
//!   data type `12 00`, colours) and `07 00` for the rest, close endpoint `05 01`. The
//!   colours of the populated channels go back to back in channel order, RGB.
//! - close: hardware mode `01 03 00 01`, also when the device is dropped.
//!
//! Upstream OpenRGB forces every port into "QL fan" mode (endpoint `1E`) at open so that each
//! port has a fixed 34-LED slot. That endpoint is the port configuration iCUE writes; this
//! driver never writes it and packs colours by the counts the device reports instead (the
//! way OpenLinkHub lays them out). No fan, pump or configuration endpoint is ever written.

use std::time::Duration;

use lightsmith_core::{
    DeviceId, DeviceInfo, DeviceKind, Error, ModeInfo, ModeParams, ModeSettings, Result, Rgb, Zone,
};

use super::{VID, direct_caps, find_interface, hid, traffic_lock, unsupported, with_device};
use crate::hid::{HidCandidate, HidInterface};
use crate::transport::Transport;
use crate::{Candidate, Detector, Device, Frame, Stability, check_frame_len};

/// Driver name.
pub const DRIVER: &str = "corsair_commander_core";
/// USB interface of the vendor collection.
pub const INTERFACE: i32 = 0;
/// Vendor usage page.
pub const USAGE_PAGE: u16 = 0xFF42;
/// Vendor usage.
pub const USAGE: u16 = 0x0001;

/// Software (host) lighting.
pub const CMD_SOFTWARE_MODE: [u8; 4] = [0x01, 0x03, 0x00, 0x02];
/// Hardware (onboard) lighting.
pub const CMD_HARDWARE_MODE: [u8; 4] = [0x01, 0x03, 0x00, 0x01];
/// Firmware version.
pub const CMD_FIRMWARE: [u8; 2] = [0x02, 0x13];
/// Open an endpoint (followed by the endpoint word).
pub const CMD_OPEN_ENDPOINT: [u8; 2] = [0x0D, 0x00];
/// Close the open endpoint.
pub const CMD_CLOSE_ENDPOINT: [u8; 2] = [0x05, 0x01];
/// First write packet.
pub const CMD_WRITE: [u8; 2] = [0x06, 0x00];
/// Following write packets.
pub const CMD_WRITE_MORE: [u8; 2] = [0x07, 0x00];
/// Read the open endpoint.
pub const CMD_READ: [u8; 2] = [0x08, 0x00];

/// Connected-LEDs endpoint and its data type.
pub const ENDPOINT_LED_COUNT: [u8; 2] = [0x20, 0x00];
pub const DATA_TYPE_LED_COUNT: [u8; 2] = [0x0F, 0x00];
/// Colour endpoint and its data type.
pub const ENDPOINT_COLORS: [u8; 2] = [0x22, 0x00];
pub const DATA_TYPE_COLORS: [u8; 2] = [0x12, 0x00];

/// Channel mode word of a connected channel.
const CHANNEL_CONNECTED: u16 = 0x0002;
/// Largest LED count accepted for one channel (the Core XT external header).
const MAX_CHANNEL_LEDS: u16 = 204;
/// Report size of the original Commander Core with firmware 1.x.
const FRAME_LEN_V1: usize = 1025;
const REPLY_TIMEOUT: Duration = Duration::from_millis(500);
/// Unrelated input reports skipped before a reply.
const MAX_SKIPPED: usize = 8;

/// At most 30 frames per second (upstream throttles at 33 ms).
pub const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(33);
/// Upstream re-sends colours after 10 s; the hub falls back to its own effect otherwise.
pub const KEEPALIVE: Duration = Duration::from_secs(5);

/// One supported controller.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    pub pid: u16,
    pub name: &'static str,
    /// Report size including the report id byte (firmware 2.x and later).
    pub frame_len: u16,
    /// Channel 0 is the AIO pump head (Core, ST); on the Core XT it is the external RGB
    /// header.
    pub pump: bool,
}

/// Every controller OpenRGB's Commander Core detector registers.
pub static DEVICES: &[Row] = &[
    Row {
        pid: 0x0C1C,
        name: "Commander Core",
        frame_len: 97,
        pump: true,
    },
    Row {
        pid: 0x0C1D,
        name: "Commander Core",
        frame_len: 97,
        pump: true,
    },
    Row {
        pid: 0x0C3C,
        name: "Commander Core",
        frame_len: 97,
        pump: true,
    },
    Row {
        pid: 0x0C3D,
        name: "Commander Core",
        frame_len: 97,
        pump: true,
    },
    Row {
        pid: 0x0C3E,
        name: "Commander Core",
        frame_len: 97,
        pump: true,
    },
    Row {
        pid: 0x0C32,
        name: "Commander ST",
        frame_len: 65,
        pump: true,
    },
    Row {
        pid: 0x0C2A,
        name: "Commander Core XT",
        frame_len: 385,
        pump: false,
    },
];

/// The row for a PID.
pub fn device_row(pid: u16) -> Option<&'static Row> {
    DEVICES.iter().find(|r| r.pid == pid)
}

/// One populated channel: index on the hub and LED count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Channel {
    pub index: usize,
    pub leds: u16,
}

impl Channel {
    /// Zone name of this channel.
    pub fn name(&self, pump: bool) -> String {
        match (self.index, pump) {
            (0, true) => "Pump".to_owned(),
            (0, false) => "RGB Header".to_owned(),
            (i, _) => format!("Port {i}"),
        }
    }
}

/// Parse the reply to a read of the connected-LEDs endpoint (the whole input report,
/// starting with byte 0 = 0). Disconnected and empty channels are left out.
pub fn parse_led_counts(reply: &[u8]) -> Result<Vec<Channel>> {
    let bad = |what: &str| Error::device_io(format!("unexpected LED count reply: {what}"));
    if reply.len() < 6 || reply[3..5] != DATA_TYPE_LED_COUNT {
        return Err(bad("wrong data type"));
    }
    let count = usize::from(reply[5]);
    let mut channels = Vec::new();
    for index in 0..count {
        let at = 6 + index * 4;
        let Some(rec) = reply.get(at..at + 4) else {
            return Err(bad("truncated"));
        };
        let mode = u16::from_le_bytes([rec[0], rec[1]]);
        let leds = u16::from_le_bytes([rec[2], rec[3]]);
        if mode != CHANNEL_CONNECTED || leds == 0 {
            continue;
        }
        if leds > MAX_CHANNEL_LEDS {
            tracing::debug!(
                bus = "hid",
                driver = DRIVER,
                channel = index,
                leds,
                "implausible LED count, channel left out"
            );
            continue;
        }
        channels.push(Channel { index, leds });
    }
    Ok(channels)
}

/// Colour data for the colour endpoint: RGB triplets back to back.
pub fn encode_colors(colors: &[Rgb]) -> Vec<u8> {
    colors.iter().flat_map(|c| [c.r, c.g, c.b]).collect()
}

/// Protocol state of one opened controller.
#[derive(Debug)]
pub struct Session {
    pub frame_len: usize,
    pub firmware: [u8; 3],
    pub channels: Vec<Channel>,
}

impl Session {
    /// Run the open sequence: firmware, software mode, connected LEDs.
    pub fn open(t: &mut dyn Transport, row: &Row) -> Result<Self> {
        let _guard = traffic_lock();
        let mut session = Self {
            frame_len: usize::from(row.frame_len),
            firmware: [0; 3],
            channels: Vec::new(),
        };
        let reply = session.command(t, &CMD_FIRMWARE, &[])?;
        session.firmware = [reply[3], reply[4], reply[5]];
        if row.pid == 0x0C1C && session.firmware[0] == 1 {
            session.frame_len = FRAME_LEN_V1;
        }
        session.command(t, &CMD_SOFTWARE_MODE, &[])?;
        session.command(t, &CMD_OPEN_ENDPOINT, &ENDPOINT_LED_COUNT)?;
        let reply = session.command(t, &CMD_READ, &[]);
        session.command(t, &CMD_CLOSE_ENDPOINT, &[])?;
        session.channels = parse_led_counts(&reply?)?;
        Ok(session)
    }

    /// Send `command` + `data` and wait for the reply (byte 0 = 0).
    fn command(&self, t: &mut dyn Transport, command: &[u8], data: &[u8]) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; self.frame_len];
        buf[1] = 0x08;
        buf[2..2 + command.len()].copy_from_slice(command);
        let at = 2 + command.len();
        buf[at..at + data.len()].copy_from_slice(data);
        t.write(&buf)?;
        for _ in 0..MAX_SKIPPED {
            let mut reply = vec![0u8; self.frame_len];
            let n = t.read_timeout(&mut reply, REPLY_TIMEOUT)?;
            if n == 0 {
                break;
            }
            if reply[0] == 0x00 {
                reply.truncate(n.max(6));
                return Ok(reply);
            }
        }
        Err(Error::device_io(format!(
            "no reply to Commander Core command {:02x} {:02x}",
            command[0], command[1]
        )))
    }

    /// Write packets for `data` on the open endpoint: (command, packet data) pairs.
    pub fn write_packets(&self, data_type: [u8; 2], data: &[u8]) -> Result<Vec<Vec<u8>>> {
        let len = u16::try_from(data.len() + 2)
            .map_err(|_| Error::invalid_params("Commander Core payload too long"))?;
        let mut packets = Vec::new();
        let first_room = self.frame_len - 10;
        let n = data.len().min(first_room);
        let mut first = vec![0u8; 6 + n];
        first[0..2].copy_from_slice(&len.to_le_bytes());
        first[4..6].copy_from_slice(&data_type);
        first[6..].copy_from_slice(&data[..n]);
        packets.push(first);
        for chunk in data[n..].chunks(self.frame_len - 4) {
            packets.push(chunk.to_vec());
        }
        Ok(packets)
    }

    /// Send one frame of colours for the populated channels, in channel order.
    pub fn write_colors(&self, t: &mut dyn Transport, colors: &[Rgb]) -> Result<()> {
        let data = encode_colors(colors);
        let packets = self.write_packets(DATA_TYPE_COLORS, &data)?;
        let _guard = traffic_lock();
        self.command(t, &CMD_OPEN_ENDPOINT, &ENDPOINT_COLORS)?;
        for (i, p) in packets.iter().enumerate() {
            let cmd = if i == 0 { CMD_WRITE } else { CMD_WRITE_MORE };
            self.command(t, &cmd, p)?;
        }
        self.command(t, &CMD_CLOSE_ENDPOINT, &[])?;
        Ok(())
    }

    /// Hand lighting back to the hub.
    pub fn close(&self, t: &mut dyn Transport) -> Result<()> {
        let _guard = traffic_lock();
        self.command(t, &CMD_HARDWARE_MODE, &[])?;
        Ok(())
    }
}

/// The Commander Core detector.
pub static DETECTOR: CommanderCoreDetector = CommanderCoreDetector;

/// Claims table VID:PIDs on interface 0, usage page `0xFF42` usage 1.
pub struct CommanderCoreDetector;

/// The vendor collection of `h`, if any.
pub fn vendor_interface(h: &HidCandidate) -> Option<&HidInterface> {
    find_interface(h, INTERFACE, USAGE_PAGE, Some(USAGE))
}

impl Detector for CommanderCoreDetector {
    fn name(&self) -> &'static str {
        DRIVER
    }

    fn stability(&self) -> Stability {
        Stability::Experimental
    }

    fn matches(&self, c: &Candidate) -> bool {
        hid(c).is_some_and(|h| {
            h.vid == VID && device_row(h.pid).is_some() && vendor_interface(h).is_some()
        })
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        hid(c).map(|h| h.id.clone())
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let h =
            hid(c).ok_or_else(|| Error::internal("corsair_commander_core: not a HID candidate"))?;
        open_hid(h)
    }
}

#[cfg(windows)]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    let iface = vendor_interface(h).ok_or_else(|| {
        unsupported(
            format!("{} has no Commander Core vendor collection", h.id),
            "expected HID interface 0, usage page 0xFF42 usage 1",
        )
    })?;
    let transport = super::open_transport(iface, &format!("Commander Core interface of {}", h.id))?;
    Ok(Box::new(CommanderCoreDevice::open(transport, h)?))
}

#[cfg(not(windows))]
fn open_hid(h: &HidCandidate) -> Result<Box<dyn Device>> {
    Err(unsupported(
        format!("HID devices are not supported on this OS ({})", h.id),
        "Corsair Commander Core is only supported on Windows",
    ))
}

/// An opened Commander Core, Core XT or ST.
pub struct CommanderCoreDevice {
    info: DeviceInfo,
    transport: Box<dyn Transport>,
    session: Session,
    closed: bool,
}

impl CommanderCoreDevice {
    /// Run the open sequence on `transport` and build the device.
    pub fn open(mut transport: Box<dyn Transport>, h: &HidCandidate) -> Result<Self> {
        let row = device_row(h.pid).ok_or_else(|| {
            unsupported(
                format!("{} is not in the Commander Core table", h.id),
                "this Corsair device is not supported by corsair_commander_core",
            )
        })?;
        let opened = Session::open(transport.as_mut(), row)
            .and_then(|session| {
                let zones = session
                    .channels
                    .iter()
                    .map(|c| Zone::linear(c.name(row.pump), usize::from(c.leds), None))
                    .collect::<Result<Vec<_>>>()?;
                Ok((session, zones))
            })
            .map_err(|e| with_device(&h.id, &e));
        let (session, zones) = match opened {
            Ok(v) => v,
            Err(e) => {
                // Software mode may already be on: hand the hub back before failing.
                let probe = Session {
                    frame_len: usize::from(row.frame_len),
                    firmware: [0; 3],
                    channels: Vec::new(),
                };
                let _ = probe.close(transport.as_mut());
                return Err(e);
            }
        };
        let [major, minor, patch] = session.firmware;
        let info = DeviceInfo {
            id: h.id.clone(),
            kind: DeviceKind::FanHub,
            vendor: "Corsair".into(),
            name: format!("Corsair {}", row.name),
            location: format!("HID: {}", h.location),
            serial: h.serial.clone(),
            zones,
            modes: vec![ModeInfo::new("Direct", ModeParams::default())],
            caps: direct_caps(),
            min_frame_interval: MIN_FRAME_INTERVAL,
            keepalive_interval: Some(KEEPALIVE),
            model: None,
            firmware_version: Some(format!("{major}.{minor}.{patch}")),
            properties: Vec::new(),
        };
        info.validate()?;
        tracing::info!(
            device_id = %h.id,
            bus = "hid",
            driver = DRIVER,
            channels = session.channels.len(),
            "Corsair Commander Core opened in software mode"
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

impl Device for CommanderCoreDevice {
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
                "Corsair Commander Core devices take RGB frames",
            ));
        };
        if colors.is_empty() {
            return Ok(());
        }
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
                "could not switch the hub back to hardware lighting"
            );
        }
        tracing::info!(
            device_id = %self.info.id,
            bus = "hid",
            driver = DRIVER,
            "Corsair Commander Core released to hardware mode"
        );
        result
    }
}

impl Drop for CommanderCoreDevice {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::corsair::test_util::{Shared, candidate, hid as hid_of, report};

    /// A 96-byte reply (no report id) echoing `cmd` with `data` from byte 3.
    fn reply(cmd: u8, data: &[u8]) -> Vec<u8> {
        let mut r = report(96, 3, data);
        r[1] = cmd;
        r
    }

    fn out(bytes: &[u8]) -> Vec<u8> {
        report(97, 0, bytes)
    }

    fn led_reply() -> Vec<u8> {
        reply(
            0x08,
            &[
                0x0F, 0x00, 7, // data type, 7 channels
                0x02, 0x00, 29, 0x00, // pump: connected, 29
                0x02, 0x00, 34, 0x00, // port 1: 34 (QL)
                0x03, 0x00, 0x00, 0x00, // port 2: disconnected
                0x02, 0x00, 8, 0x00, // port 3: 8
                0x03, 0x00, 0x00, 0x00, //
                0x02, 0x00, 0x00, 0x00, // port 5: "connected" with no LEDs
                0x03, 0x00, 0x00, 0x00,
            ],
        )
    }

    fn open() -> (CommanderCoreDevice, Shared) {
        let c = candidate(VID, 0x0C1C, &[(0, USAGE_PAGE, USAGE), (0, 0xFF42, 0x02)]);
        assert!(DETECTOR.matches(&c));
        let t = Shared::new(vec![
            reply(0x02, &[2, 10, 5]),
            reply(0x01, &[]),
            reply(0x0D, &[]),
            led_reply(),
            reply(0x05, &[]),
        ]);
        let dev = CommanderCoreDevice::open(Box::new(t.clone()), hid_of(&c)).expect("open");
        (dev, t)
    }

    #[test]
    fn unknown_device_is_not_claimed() {
        let iface = [(0, USAGE_PAGE, USAGE)];
        // Lighting Node PRO (a protocol pack), iCUE LINK hub, a Bragi keyboard.
        for pid in [0x0C0B, 0x0C3F, 0x1BFD, 0x0C33] {
            assert!(!DETECTOR.matches(&candidate(VID, pid, &iface)), "{pid:04x}");
        }
        assert!(!DETECTOR.matches(&candidate(VID, 0x0C1C, &[(1, USAGE_PAGE, USAGE)])));
        assert!(!DETECTOR.matches(&candidate(VID, 0x0C1C, &[(0, USAGE_PAGE, 0x02)])));
        assert_eq!(DEVICES.len(), 7);
        assert_eq!(DETECTOR.stability(), Stability::Experimental);
    }

    #[test]
    fn open_reads_ports_and_frame_is_chunked() {
        let (mut dev, t) = open();
        assert_eq!(
            t.take_writes(),
            vec![
                out(&[0x00, 0x08, 0x02, 0x13]),
                out(&[0x00, 0x08, 0x01, 0x03, 0x00, 0x02]),
                out(&[0x00, 0x08, 0x0D, 0x00, 0x20, 0x00]),
                out(&[0x00, 0x08, 0x08, 0x00]),
                out(&[0x00, 0x08, 0x05, 0x01]),
            ]
        );
        let names: Vec<&str> = dev.info().zones.iter().map(|z| z.name()).collect();
        assert_eq!(
            names,
            ["Pump", "Port 1", "Port 3"],
            "empty ports have no zone"
        );
        assert_eq!(dev.info().led_count(), 29 + 34 + 8);
        assert_eq!(dev.info().firmware_version.as_deref(), Some("2.10.5"));

        // 71 LEDs = 213 colour bytes, length word 215: 87 + 93 + 33 bytes.
        for cmd in [0x0D, 0x06, 0x07, 0x07, 0x05] {
            t.push_read(reply(cmd, &[]));
        }
        let colors: Vec<Rgb> = (0..71u8)
            .map(|i| Rgb {
                r: i,
                g: 0x40,
                b: 0x80,
            })
            .collect();
        dev.write_frame(Frame::Rgb(&colors)).expect("frame");
        let data: Vec<u8> = (0..71u8).flat_map(|i| [i, 0x40, 0x80]).collect();
        let mut first = vec![0x00, 0x08, 0x06, 0x00, 0xD7, 0x00, 0x00, 0x00, 0x12, 0x00];
        first.extend_from_slice(&data[0..87]);
        let mut second = vec![0x00, 0x08, 0x07, 0x00];
        second.extend_from_slice(&data[87..180]);
        let mut third = vec![0x00, 0x08, 0x07, 0x00];
        third.extend_from_slice(&data[180..213]);
        assert_eq!(
            t.take_writes(),
            vec![
                out(&[0x00, 0x08, 0x0D, 0x00, 0x22, 0x00]),
                out(&first),
                out(&second),
                out(&third),
                out(&[0x00, 0x08, 0x05, 0x01]),
            ]
        );

        t.push_read(reply(0x01, &[]));
        drop(dev);
        assert_eq!(
            t.take_writes(),
            vec![out(&[0x00, 0x08, 0x01, 0x03, 0x00, 0x01])],
            "the last report sets hardware mode"
        );
        assert_eq!(t.remaining_reads(), 0);
    }

    #[test]
    fn unrelated_input_reports_are_skipped() {
        let c = candidate(VID, 0x0C32, &[(0, USAGE_PAGE, USAGE)]);
        let mut stray = report(64, 0, &[0x01, 0x02]);
        stray[0] = 0x01;
        let mut leds = report(64, 1, &[0x08, 0x00, 0x0F, 0x00, 1, 0x02, 0x00, 24, 0x00]);
        leds[0] = 0x00;
        let t = Shared::new(vec![
            stray,
            report(64, 1, &[0x02, 0x00, 1, 2, 3]),
            report(64, 1, &[0x01]),
            report(64, 1, &[0x0D]),
            leds,
            report(64, 1, &[0x05]),
        ]);
        let dev = CommanderCoreDevice::open(Box::new(t.clone()), hid_of(&c)).expect("open");
        assert_eq!(dev.info().zones.len(), 1);
        assert_eq!(dev.info().zones[0].leds().len(), 24);
        assert_eq!(
            t.take_writes()[0].len(),
            65,
            "Commander ST uses 65-byte reports"
        );
        t.push_read(report(64, 1, &[0x01]));
    }

    #[test]
    fn wrong_led_reply_fails_open_and_releases_the_hub() {
        let c = candidate(VID, 0x0C2A, &[(0, USAGE_PAGE, USAGE)]);
        let t = Shared::new(vec![
            report(384, 1, &[0x02, 0x00, 1, 0, 0]),
            report(384, 1, &[0x01]),
            report(384, 1, &[0x0D]),
            report(384, 1, &[0x08, 0x00, 0x10, 0x00]),
            report(384, 1, &[0x05]),
            report(384, 1, &[0x01]),
        ]);
        assert!(CommanderCoreDevice::open(Box::new(t.clone()), hid_of(&c)).is_err());
        let writes = t.take_writes();
        assert_eq!(writes.len(), 6);
        assert_eq!(
            writes.last(),
            Some(&report(385, 0, &[0x00, 0x08, 0x01, 0x03, 0x00, 0x01]))
        );
    }
}
