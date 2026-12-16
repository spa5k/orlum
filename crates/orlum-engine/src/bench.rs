// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Support for the criterion benches and the frame-path tests: device workers driven by
//! hand, writing to devices that only count frames. Not part of the engine's API.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use orlum_core::{
    Caps, DeviceId, DeviceInfo, DeviceKind, ModeSettings, OutputFormat, Result, Zone,
};
use orlum_drivers::{Device, Frame};

use crate::FrameSink;
use crate::worker::Worker;

/// A linear strip of `leds` LEDs taking direct frames in `format`. `serial` tells several
/// apart.
pub fn strip(serial: &str, leds: usize, format: OutputFormat) -> Result<DeviceInfo> {
    let id = DeviceId::new("virtual", 0, 0, serial)?;
    let mut caps = Caps::default();
    caps.direct = true;
    caps.per_led = true;
    caps.output_format = format;
    Ok(
        DeviceInfo::new(id, DeviceKind::LedStrip, "Orlum", "Bench strip", "bench")
            .with_zones(vec![Zone::linear("strip", leds, None)?])
            .with_caps(caps),
    )
}

/// A device that accepts every frame and only counts them.
pub(crate) struct NullDevice {
    info: DeviceInfo,
    writes: Arc<AtomicUsize>,
}

impl NullDevice {
    pub(crate) fn new(info: DeviceInfo) -> Self {
        Self {
            info,
            writes: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// The count of frames written, shared with the device.
    pub(crate) fn writes(&self) -> Arc<AtomicUsize> {
        Arc::clone(&self.writes)
    }
}

impl Device for NullDevice {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, _index: usize, _settings: &ModeSettings) -> Result<()> {
        Ok(())
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        debug_assert_eq!(frame.len(), self.info.led_count());
        self.writes.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    fn close(&mut self) -> Result<()> {
        Ok(())
    }
}

/// Device workers for `devices`, each with a [`FrameSink`], that write only when
/// [`WorkerSlots::drain`] runs them.
pub struct WorkerSlots {
    workers: Vec<Worker>,
    sinks: Vec<FrameSink>,
    infos: Vec<DeviceInfo>,
    writes: Vec<Arc<AtomicUsize>>,
}

impl WorkerSlots {
    /// One worker per device in `devices`, at `brightness` (`0.0..=1.0`).
    pub fn new(devices: Vec<DeviceInfo>, brightness: f32) -> Self {
        let mut workers = Vec::with_capacity(devices.len());
        let mut sinks = Vec::with_capacity(devices.len());
        let mut writes = Vec::with_capacity(devices.len());
        for info in &devices {
            let dev = NullDevice::new(info.clone());
            writes.push(dev.writes());
            let (w, shared) = Worker::detached(Box::new(dev));
            shared.set_brightness(brightness);
            sinks.push(shared.sink(shared.bump_epoch()));
            workers.push(w);
        }
        Self {
            workers,
            sinks,
            infos: devices,
            writes,
        }
    }

    /// The devices, in the order they were given.
    pub fn infos(&self) -> &[DeviceInfo] {
        &self.infos
    }

    /// The frame sink of each device, in the same order.
    pub fn sinks(&self) -> &[FrameSink] {
        &self.sinks
    }

    /// Frames written so far, over all devices.
    pub fn frames_written(&self) -> usize {
        self.writes.iter().map(|w| w.load(Ordering::Relaxed)).sum()
    }

    /// Run each worker once as its loop would: take the latest frame, apply brightness,
    /// encode and write it.
    pub fn drain(&mut self) {
        for w in &mut self.workers {
            w.take_frame();
            w.apply_current();
        }
    }
}
