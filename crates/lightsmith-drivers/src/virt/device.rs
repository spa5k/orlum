// SPDX-License-Identifier: GPL-3.0-or-later
//! Live virtual device implementation.

use std::time::{Duration, Instant};

use lightsmith_core::{DeviceInfo, Error, ModeSettings, Result};

use crate::{Device, Frame, check_frame_len};

use super::config::VirtualFault;
use super::recording::{DeviceRecorder, RecordedEvent, RecordedFrame};

/// In-memory virtual [`Device`] supporting zones, modes, latency simulation,
/// fault injection, and thread-safe event recording.
pub struct VirtualDevice {
    info: DeviceInfo,
    write_latency: Duration,
    fault: Option<VirtualFault>,
    recorder: DeviceRecorder,
}

impl VirtualDevice {
    pub(crate) fn new(
        info: DeviceInfo,
        write_latency_ms: u64,
        fault: Option<VirtualFault>,
        recorder: DeviceRecorder,
    ) -> Self {
        Self {
            info,
            write_latency: Duration::from_millis(write_latency_ms),
            fault,
            recorder,
        }
    }

    fn simulate_latency(&self) {
        if !self.write_latency.is_zero() {
            std::thread::sleep(self.write_latency);
        }
    }

    fn should_fail_write(&self) -> bool {
        let Some(fault) = self.fault else {
            return false;
        };
        match fault {
            VirtualFault::OpenFails => false,
            VirtualFault::WriteFails => true,
            VirtualFault::WriteFailsAfter(limit) => {
                let attempt = self.recorder.next_write_attempt();
                attempt >= limit
            }
            VirtualFault::WriteFailsNext(count) => {
                let attempt = self.recorder.next_write_attempt();
                attempt < count
            }
        }
    }
}

impl Device for VirtualDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, index: usize, settings: &ModeSettings) -> Result<()> {
        let mode = self.info.modes.get(index).ok_or_else(|| {
            Error::not_found(format!(
                "mode index {index} not found on device '{}'",
                self.info.id
            ))
        })?;

        mode.params.validate(settings)?;
        let mode_name = mode.name.clone();

        self.simulate_latency();
        self.recorder.push(RecordedEvent::ModeChange {
            at: Instant::now(),
            mode_index: index,
            mode_name,
            settings: settings.clone(),
        });

        tracing::trace!(
            device_id = %self.info.id,
            bus = "virtual",
            driver = "virtual",
            mode_index = index,
            "virtual device mode set"
        );
        Ok(())
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        if !self.info.caps.direct {
            return Err(Error::unsupported(format!(
                "device '{}' does not support direct frame writes",
                self.info.id
            )));
        }

        check_frame_len(&self.info, &frame)?;
        self.simulate_latency();

        if self.should_fail_write() {
            let err = Error::device_io(format!(
                "injected write failure on virtual device '{}'",
                self.info.id
            ));
            self.recorder.push(RecordedEvent::Error {
                at: Instant::now(),
                operation: "write_frame",
                code: err.code(),
                message: err.message().to_owned(),
            });
            return Err(err);
        }

        let recorded_frame = match frame {
            Frame::Rgb(slice) => RecordedFrame::Rgb(slice.to_vec()),
            Frame::Rgbw(slice) => RecordedFrame::Rgbw(slice.to_vec()),
        };

        self.recorder.push(RecordedEvent::Frame {
            at: Instant::now(),
            frame: recorded_frame,
        });
        Ok(())
    }

    fn resize_zone(&mut self, zone: &str, len: usize) -> Result<()> {
        if !self.info.caps.resizable_zones {
            return Err(Error::unsupported(format!(
                "device '{}' does not support zone resizing",
                self.info.id
            )));
        }

        let device_id = self.info.id.clone();
        let target = self
            .info
            .zones
            .iter_mut()
            .find(|z| z.name() == zone)
            .ok_or_else(|| {
                Error::not_found(format!("zone '{zone}' not found on device '{device_id}'"))
            })?;

        target.resize(len)?;
        self.simulate_latency();

        self.recorder.push(RecordedEvent::Resize {
            at: Instant::now(),
            zone: zone.to_owned(),
            len,
        });

        tracing::debug!(
            device_id = %self.info.id,
            bus = "virtual",
            driver = "virtual",
            zone,
            len,
            "virtual zone resized"
        );
        Ok(())
    }

    fn save_to_flash(&mut self) -> Result<()> {
        if !self.info.caps.save_to_flash {
            return Err(Error::unsupported(format!(
                "device '{}' does not support saving to flash",
                self.info.id
            )));
        }

        self.simulate_latency();
        self.recorder
            .push(RecordedEvent::SaveToFlash { at: Instant::now() });

        tracing::debug!(
            device_id = %self.info.id,
            bus = "virtual",
            driver = "virtual",
            "virtual device saved to flash"
        );
        Ok(())
    }

    fn close(&mut self) -> Result<()> {
        self.recorder
            .push(RecordedEvent::Close { at: Instant::now() });

        tracing::debug!(
            device_id = %self.info.id,
            bus = "virtual",
            driver = "virtual",
            "virtual device closed"
        );
        Ok(())
    }
}
