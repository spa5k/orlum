// SPDX-License-Identifier: GPL-3.0-or-later
//! Live virtual device implementation.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use orlum_core::{DeviceInfo, Error, ModeSettings, ParamValue, Result, fnv1a_64};

use crate::{Device, Frame, check_frame_len};

use super::config::{VirtualFault, VirtualKind};
use super::props;
use super::recording::{DeviceRecorder, RecordedEvent, RecordedFrame};

/// In-memory virtual [`Device`] supporting zones, modes, latency simulation,
/// fault injection, and thread-safe event recording.
pub struct VirtualDevice {
    info: DeviceInfo,
    write_latency: Duration,
    fault: Option<VirtualFault>,
    recorder: DeviceRecorder,
    kind: VirtualKind,
    /// Values of non-volatile properties, held in memory.
    values: BTreeMap<String, ParamValue>,
    opened: Instant,
    salt: u64,
    experimental: bool,
}

impl VirtualDevice {
    pub(crate) fn new(
        info: DeviceInfo,
        kind: VirtualKind,
        write_latency_ms: u64,
        fault: Option<VirtualFault>,
        recorder: DeviceRecorder,
    ) -> Self {
        let buttons = info
            .properties
            .iter()
            .filter(|p| orlum_core::property::ids::is_button_action(&p.id))
            .count();
        let (_, values) = props::specs_for(kind, u32::try_from(buttons).unwrap_or(0));
        let salt = fnv1a_64(info.id.to_string().as_bytes());
        Self {
            info,
            write_latency: Duration::from_millis(write_latency_ms),
            fault,
            recorder,
            kind,
            values,
            opened: Instant::now(),
            salt,
            experimental: false,
        }
    }

    /// Publish the device as one whose driver is untested.
    #[must_use]
    pub(crate) fn with_experimental(mut self, yes: bool) -> Self {
        self.experimental = yes;
        self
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
    fn experimental(&self) -> bool {
        self.experimental
    }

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

    fn read_properties(&mut self, ids: &[&str]) -> Result<Vec<(String, ParamValue)>> {
        let mut out = Vec::with_capacity(ids.len());
        for &id in ids {
            let value = self
                .values
                .get(id)
                .cloned()
                .or_else(|| props::synthetic(self.kind, id, self.opened, self.salt));
            if let Some(v) = value {
                out.push((id.to_owned(), v));
            }
        }
        Ok(out)
    }

    fn write_properties(&mut self, values: &[(String, ParamValue)]) -> Result<()> {
        if self.info.properties.is_empty() {
            return Err(Error::unsupported(format!(
                "device '{}' has no writable properties",
                self.info.id
            )));
        }
        self.simulate_latency();
        for (id, v) in values {
            self.values.insert(id.clone(), v.clone());
        }
        self.recorder.push(RecordedEvent::PropertyWrite {
            at: Instant::now(),
            ids: values.iter().map(|(id, _)| id.clone()).collect(),
        });
        tracing::debug!(
            device_id = %self.info.id,
            bus = "virtual",
            driver = "virtual",
            count = values.len(),
            "virtual properties written"
        );
        Ok(())
    }

    fn property_poll_interval(&self) -> Option<Duration> {
        props::poll_interval_for(self.kind)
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
