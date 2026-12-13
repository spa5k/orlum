// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboard185Controller/MSIMotherboard185Controller.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/MSIMotherboardController/MSIMotherboard162Controller/RGBController_MSIMotherboard162.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream authors: T-bond (03 Apr 2020) and Adam Honse (06 Mar 2021). Part of the OpenRGB project.
//! The live legacy Mystic Light device (112/162/185 variants).
//!
//! Write safety: the only report ever sent is the `0x52` report, built from the copy read
//! from the controller with only the static-colour bytes of the driven records changed (see
//! [`super::protocol`]), the save byte forced to 0, and the report id and length checked right
//! before sending. Nothing is sent on open or close. The 185 variant re-reads the report and
//! sends it back unchanged before the new one, as upstream does ("Windows Mystic Light sends
//! two consecutive reports"). The firmware-version query (an output report `01 b0 cc..`) is
//! only sent for boards whose upstream row has a minimum firmware version.

use std::time::Duration;

use lightsmith_core::{
    Caps, DeviceId, DeviceInfo, DeviceKind, Error, ModeInfo, ModeParams, ModeSettings,
    OutputFormat, Result, Zone,
};

use super::DRIVER;
use super::boards::{self, BoardRow};
use super::protocol::{Board, Layout, REPORT_ID, Report};
use crate::transport::Transport;
use crate::{Device, Frame, check_frame_len};

/// Feature reports are slow control transfers; the 185 variant sends three per frame.
const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(100);
/// Length of the firmware-version request and answer.
pub const FW_REPORT_LEN: usize = 64;
const FW_TIMEOUT: Duration = Duration::from_millis(1000);

/// Static description handed to [`open`].
pub struct DeviceMeta {
    pub id: DeviceId,
    pub name: String,
    pub location: String,
    pub serial: Option<String>,
    pub model: Option<String>,
}

/// The firmware (APROM) version request upstream sends: `01 b0` then `cc` up to 64 bytes.
pub fn firmware_request() -> Vec<u8> {
    let mut req = vec![0xCC; FW_REPORT_LEN];
    req[0] = 0x01;
    req[1] = 0xB0;
    req
}

fn read_firmware(transport: &mut dyn Transport) -> Result<u8> {
    transport.write(&firmware_request())?;
    let mut buf = vec![0u8; FW_REPORT_LEN];
    let n = transport.read_timeout(&mut buf, FW_TIMEOUT)?;
    if n < 3 {
        return Err(Error::device_io(format!(
            "MSI Mystic Light firmware answer has {n} bytes"
        )));
    }
    Ok(buf[2])
}

fn read_report(transport: &mut dyn Transport, layout: Layout) -> Result<Report> {
    let mut buf = vec![0u8; layout.report_len() + 1];
    buf[0] = REPORT_ID;
    let n = transport.get_feature_report(&mut buf).map_err(|e| {
        e.with_hint(
            "reading the Mystic Light 0x52 report failed; another program (MSI Center, OpenRGB, SignalRGB) may be using the controller",
        )
    })?;
    Report::parse(layout, &buf[..n.min(buf.len())])
}

/// Open the controller on `transport`, which the caller found to speak `layout`; `board_id`
/// picks the board row. Reads the firmware version (only when the board row has a minimum)
/// and the `0x52` report; writes nothing else.
pub fn open(
    meta: DeviceMeta,
    mut transport: Box<dyn Transport>,
    layout: Layout,
    board_id: u16,
) -> Result<LegacyDevice> {
    let row: BoardRow = boards::board_row(layout, board_id);
    let mut firmware = None;
    if row.min_firmware > 0 {
        let version = read_firmware(transport.as_mut())?;
        if version < row.min_firmware {
            return Err(Error::unsupported(format!(
                "{}: Mystic Light firmware {}.{} is below the minimum {}.{} for board 0x{board_id:04x}",
                meta.id,
                version >> 4,
                version & 0x0F,
                row.min_firmware >> 4,
                row.min_firmware & 0x0F
            ))
            .with_reason("unsupported")
            .with_hint("update the board's Mystic Light firmware (MSI Center) first; nothing was written to it"));
        }
        firmware = Some(format!("{}.{}", version >> 4, version & 0x0F));
    }
    let shadow = read_report(transport.as_mut(), layout)?;
    LegacyDevice::new(
        meta,
        transport,
        boards::board(layout, row),
        shadow,
        firmware,
    )
}

/// An opened legacy controller.
pub struct LegacyDevice {
    info: DeviceInfo,
    transport: Box<dyn Transport>,
    board: Board,
    /// Last report read from (or written to) the controller, save byte 0.
    shadow: Report,
    closed: bool,
}

impl LegacyDevice {
    fn new(
        meta: DeviceMeta,
        transport: Box<dyn Transport>,
        board: Board,
        shadow: Report,
        firmware_version: Option<String>,
    ) -> Result<Self> {
        let zones = board
            .areas
            .iter()
            .map(|a| match board.zone_len(*a) {
                1 => Zone::single(a.name()),
                n => Zone::linear(a.name(), n, None),
            })
            .collect::<Result<Vec<_>>>()?;
        let mut caps = Caps::default();
        caps.direct = true;
        caps.per_led = true;
        caps.resizable_zones = false;
        caps.hardware_modes = false;
        caps.hardware_brightness = false;
        caps.save_to_flash = false;
        caps.output_format = OutputFormat::Rgb;
        let info = DeviceInfo {
            id: meta.id,
            kind: DeviceKind::Motherboard,
            vendor: "MSI".into(),
            name: meta.name,
            location: meta.location,
            serial: meta.serial,
            zones,
            modes: vec![ModeInfo::new("Direct", ModeParams::default())],
            caps,
            min_frame_interval: MIN_FRAME_INTERVAL,
            keepalive_interval: None,
            model: meta.model,
            firmware_version,
            properties: Vec::new(),
        };
        info.validate()?;
        Ok(Self {
            info,
            transport,
            board,
            shadow,
            closed: false,
        })
    }

    /// The board layout being driven.
    pub fn board(&self) -> &Board {
        &self.board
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

impl Device for LegacyDevice {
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
        // Only "Direct" exists; colours go out with the next frame.
        mode.params.validate(settings)
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        self.check_open()?;
        check_frame_len(&self.info, &frame)?;
        let Frame::Rgb(colors) = frame else {
            return Err(Error::invalid_params(
                "MSI Mystic Light devices take RGB frames",
            ));
        };
        let next = self.shadow.with_colors(&self.board, colors)?;
        if next == self.shadow {
            return Ok(());
        }
        let buf = next.to_write()?;
        if self.board.layout == Layout::L185 {
            let current = read_report(self.transport.as_mut(), Layout::L185)?;
            self.transport.send_feature_report(&current.to_write()?)?;
        }
        self.transport.send_feature_report(&buf)?;
        self.shadow = next;
        Ok(())
    }

    fn save_to_flash(&mut self) -> Result<()> {
        Err(Error::unsupported(format!(
            "device '{}' never saves to flash: Lightsmith only changes volatile lighting state on MSI Mystic Light",
            self.info.id
        )))
    }

    fn close(&mut self) -> Result<()> {
        // Nothing is sent: the controller keeps the last volatile state until a power cycle
        // and the save byte was never set.
        if !self.closed {
            self.closed = true;
            tracing::info!(
                device_id = %self.info.id,
                bus = "hid",
                driver = DRIVER,
                "MSI Mystic Light (legacy) released"
            );
        }
        Ok(())
    }
}
