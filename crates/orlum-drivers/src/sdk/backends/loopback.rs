// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The loopback backend (`sdk_loopback`): two fixed devices whose frames are kept in memory
//! and appended to the file named by `ORLUM_BRIDGE_LOOPBACK`, one line per write
//! (`<key> <hex colours>`) or release (`<key> release`). For tests and for checking the
//! bridge path end to end on a machine without a vendor application. The host creates it
//! only under `ORLUM_INSTANCE`.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::PathBuf;

use orlum_core::{Error, Result, Rgb};
use orlum_proto::bridge::{BridgeDevice, BridgeZone, colors_to_hex};

use crate::sdk::backend::{BackendOptions, SdkBackend};

/// Key of the linear loopback device.
pub const STRIP_KEY: &str = "strip";
/// LEDs of the linear loopback device.
pub const STRIP_LEDS: u32 = 8;
/// Key of the matrix loopback device (2 rows, 4 columns).
pub const GRID_KEY: &str = "grid";

pub(super) fn make(opts: &BackendOptions) -> Box<dyn SdkBackend> {
    Box::new(Loopback {
        file: opts.loopback_file.clone(),
        connected: false,
        frames: BTreeMap::new(),
    })
}

struct Loopback {
    file: Option<PathBuf>,
    connected: bool,
    frames: BTreeMap<String, Vec<Rgb>>,
}

impl Loopback {
    fn append(&self, line: &str) -> Result<()> {
        let Some(path) = &self.file else {
            return Ok(());
        };
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| {
                Error::device_io(format!("cannot open {}", path.display())).with_source(e)
            })?;
        writeln!(f, "{line}").map_err(|e| {
            Error::device_io(format!("cannot write {}", path.display())).with_source(e)
        })
    }

    fn device(key: &str) -> Option<BridgeDevice> {
        let (name, kind, zone) = match key {
            STRIP_KEY => (
                "Loopback Strip",
                "led_strip",
                BridgeZone::Linear {
                    name: "Strip".into(),
                    leds: STRIP_LEDS,
                },
            ),
            GRID_KEY => (
                "Loopback Grid",
                "light",
                BridgeZone::Matrix {
                    name: "Grid".into(),
                    rows: 2,
                    cols: 4,
                },
            ),
            _ => return None,
        };
        Some(BridgeDevice {
            key: key.to_owned(),
            name: name.to_owned(),
            vendor: "Orlum".to_owned(),
            kind: kind.to_owned(),
            model: None,
            usb: None,
            serial: None,
            min_frame_interval_ms: None,
            zones: vec![zone],
        })
    }
}

impl SdkBackend for Loopback {
    fn name(&self) -> &'static str {
        "loopback"
    }

    fn connect(&mut self) -> Result<()> {
        self.connected = true;
        Ok(())
    }

    fn devices(&mut self) -> Result<Vec<BridgeDevice>> {
        Ok([STRIP_KEY, GRID_KEY]
            .iter()
            .filter_map(|k| Self::device(k))
            .collect())
    }

    fn write(&mut self, key: &str, colors: &[Rgb]) -> Result<()> {
        let Some(dev) = Self::device(key) else {
            return Err(Error::not_found(format!("no loopback device '{key}'")));
        };
        if !self.connected {
            return Err(Error::device_io("the loopback bridge is not connected"));
        }
        if colors.len() as u64 != dev.led_count() {
            return Err(Error::invalid_params(format!(
                "loopback device '{key}' takes {} colours, got {}",
                dev.led_count(),
                colors.len()
            )));
        }
        self.frames.insert(key.to_owned(), colors.to_vec());
        self.append(&format!("{key} {}", colors_to_hex(colors)))
    }

    fn release(&mut self, key: &str) -> Result<()> {
        if self.frames.remove(key).is_some() {
            self.append(&format!("{key} release"))?;
        }
        Ok(())
    }

    fn disconnect(&mut self) {
        let keys: Vec<String> = self.frames.keys().cloned().collect();
        for k in keys {
            let _ = self.release(&k);
        }
        self.connected = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_and_releases_reach_the_file() {
        let dir = std::env::temp_dir().join(format!("ls-loopback-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let file = dir.join("frames.txt");
        let _ = std::fs::remove_file(&file);
        let mut b = make(&BackendOptions {
            loopback_file: Some(file.clone()),
            ..BackendOptions::default()
        });
        b.connect().expect("connect");
        let devices = b.devices().expect("devices");
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[1].led_count(), 8);
        let red = vec![Rgb::new(255, 0, 0); STRIP_LEDS as usize];
        b.write(STRIP_KEY, &red).expect("write");
        assert!(b.write(STRIP_KEY, &red[..2]).is_err());
        assert!(b.write("nope", &red).is_err());
        b.flush().expect("flush");
        b.disconnect();
        let text = std::fs::read_to_string(&file).expect("read");
        assert_eq!(
            text,
            format!("strip {}\nstrip release\n", "ff0000".repeat(8))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
