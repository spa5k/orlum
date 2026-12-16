// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The daemon side of a bridge device: a proxy [`Device`] that hands frames to an
//! [`SdkLink`] (the engine's bridge hub), the `sdk` candidate and the bridge detectors
//! (design D3).

use std::fmt;
use std::sync::Arc;

use orlum_core::{DeviceId, DeviceInfo, Error, ModeSettings, Result, Rgb};

use super::device::SdkDevice;
use crate::{Candidate, Detector, Device, Frame, Stability, check_frame_len};

/// What a proxy device talks to: the daemon's bridge hub. Every method returns at once; none
/// waits for the host.
pub trait SdkLink: Send + Sync {
    /// The device's current description when it can take frames now (host attached, bridge
    /// `ok`, device published). Otherwise `device_io` with reason `offline` and a hint.
    fn open(&self, id: &DeviceId) -> Result<DeviceInfo>;

    /// Queue one frame for the host: one colour per LED in zone order. Fails with
    /// `device_io`, reason `offline`, when the device cannot take frames now.
    fn submit(&self, id: &DeviceId, colors: &[Rgb]) -> Result<()>;

    /// The proxy was closed: queue a `release` so the vendor application takes over again.
    fn release(&self, id: &DeviceId);
}

/// One device offered by the bridge host, as the `sdk` bus enumerates it.
#[derive(Clone)]
pub struct SdkCandidate {
    pub device: SdkDevice,
    pub link: Arc<dyn SdkLink>,
}

impl fmt::Debug for SdkCandidate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SdkCandidate")
            .field("id", self.device.id())
            .field("bridge", &self.device.bridge.name)
            .field("key", &self.device.key)
            .finish_non_exhaustive()
    }
}

impl SdkCandidate {
    /// Human-readable location of the candidate.
    pub fn label(&self) -> String {
        format!("sdk:{}/{}", self.device.bridge.name, self.device.key)
    }
}

/// A bridge device as the engine's worker sees it: Direct only, RGB, per LED.
pub struct SdkProxy {
    info: DeviceInfo,
    link: Arc<dyn SdkLink>,
    released: bool,
}

impl SdkProxy {
    pub fn new(info: DeviceInfo, link: Arc<dyn SdkLink>) -> Self {
        Self {
            info,
            link,
            released: false,
        }
    }
}

impl Device for SdkProxy {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn set_mode(&mut self, _index: usize, _settings: &ModeSettings) -> Result<()> {
        Err(Error::unsupported(format!(
            "device '{}' has no hardware modes; it is driven through a vendor SDK",
            self.info.id
        )))
    }

    fn write_frame(&mut self, frame: Frame<'_>) -> Result<()> {
        check_frame_len(&self.info, &frame)?;
        match frame {
            Frame::Rgb(colors) => self.link.submit(&self.info.id, colors),
            Frame::Rgbw(_) => Err(Error::invalid_params("bridge devices take RGB frames only")),
        }
    }

    fn close(&mut self) -> Result<()> {
        if !self.released {
            self.released = true;
            self.link.release(&self.info.id);
        }
        Ok(())
    }
}

impl Drop for SdkProxy {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

/// The detector of one bridge driver (`sdk_<bridge>`), always experimental.
pub struct SdkDetector {
    bridge: &'static str,
    driver: &'static str,
}

impl Detector for SdkDetector {
    fn name(&self) -> &'static str {
        self.driver
    }

    fn stability(&self) -> Stability {
        Stability::Experimental
    }

    /// The bridge hub decides at start which bridges the host loads.
    fn needs_restart(&self) -> bool {
        true
    }

    fn matches(&self, c: &Candidate) -> bool {
        matches!(c, Candidate::Sdk(s) if s.device.bridge.name == self.bridge)
    }

    fn identify(&self, c: &Candidate) -> Option<DeviceId> {
        match c {
            Candidate::Sdk(s) => Some(s.device.id().clone()),
            #[allow(unreachable_patterns)]
            _ => None,
        }
    }

    fn open(&self, c: &Candidate) -> Result<Box<dyn Device>> {
        let Candidate::Sdk(s) = c else {
            return Err(Error::internal("not an sdk candidate"));
        };
        let info = s.link.open(s.device.id())?;
        Ok(Box::new(SdkProxy::new(info, Arc::clone(&s.link))))
    }

    fn offline_info(&self, c: &Candidate) -> Option<DeviceInfo> {
        match c {
            Candidate::Sdk(s) => Some(s.device.info.clone()),
            #[allow(unreachable_patterns)]
            _ => None,
        }
    }
}

macro_rules! detector {
    ($ident:ident, $bridge:literal) => {
        static $ident: SdkDetector = SdkDetector {
            bridge: $bridge,
            driver: concat!("sdk_", $bridge),
        };
    };
}

detector!(ICUE, "icue");
detector!(CHROMA, "chroma");
detector!(LOGITECH, "logitech");
detector!(GAMESENSE, "gamesense");
detector!(AURA, "aura");
detector!(MYSTICLIGHT, "mysticlight");
detector!(LOOPBACK, "loopback");

/// Detector table of the `sdk` bus: one detector per bridge driver.
pub static DETECTORS: &[&dyn Detector] = &[
    &ICUE,
    &CHROMA,
    &LOGITECH,
    &GAMESENSE,
    &AURA,
    &MYSTICLIGHT,
    &LOOPBACK,
];

/// The error of a device that cannot take frames now.
pub fn offline_error(id: &DeviceId, hint: impl Into<String>) -> Error {
    Error::device_io(format!("bridge device '{id}' is not reachable right now"))
        .with_reason(orlum_core::reason::OFFLINE)
        .with_hint(hint)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use orlum_core::DeviceStatus;
    use orlum_proto::bridge::{
        BridgeAttachParams, BridgeDevice, BridgeHostInfo, BridgeOffer, BridgeState, BridgeZone,
    };

    use super::*;
    use crate::classify_open_error;
    use crate::sdk::device::validate_attach;

    #[derive(Default)]
    struct FakeLink {
        down: AtomicBool,
        frames: Mutex<Vec<Vec<Rgb>>>,
        released: Mutex<Vec<DeviceId>>,
        info: Mutex<Option<DeviceInfo>>,
    }

    impl SdkLink for FakeLink {
        fn open(&self, id: &DeviceId) -> Result<DeviceInfo> {
            if self.down.load(Ordering::SeqCst) {
                return Err(offline_error(id, "run `orlum bridge run`"));
            }
            Ok(self.info.lock().expect("lock").clone().expect("info"))
        }
        fn submit(&self, id: &DeviceId, colors: &[Rgb]) -> Result<()> {
            if self.down.load(Ordering::SeqCst) {
                return Err(offline_error(id, "run `orlum bridge run`"));
            }
            self.frames.lock().expect("lock").push(colors.to_vec());
            Ok(())
        }
        fn release(&self, id: &DeviceId) {
            self.released.lock().expect("lock").push(id.clone());
        }
    }

    fn candidate(link: Arc<FakeLink>) -> Candidate {
        let params = BridgeAttachParams {
            protocol: 1,
            host: BridgeHostInfo::default(),
            bridges: vec![BridgeOffer {
                name: "loopback".into(),
                state: BridgeState::Ok,
                message: None,
                hint: None,
                devices: vec![BridgeDevice {
                    key: "strip".into(),
                    name: "Strip".into(),
                    vendor: String::new(),
                    kind: "led_strip".into(),
                    model: None,
                    usb: None,
                    serial: None,
                    min_frame_interval_ms: None,
                    zones: vec![BridgeZone::Linear {
                        name: "Strip".into(),
                        leds: 3,
                    }],
                }],
            }],
            caller: None,
        };
        let device = validate_attach(&params, &|_| true, true)
            .expect("valid")
            .remove(0)
            .devices
            .remove(0);
        *link.info.lock().expect("lock") = Some(device.info.clone());
        Candidate::Sdk(SdkCandidate { device, link })
    }

    #[test]
    fn proxy_write_reaches_the_link_and_fails_offline_when_it_is_down() {
        let link = Arc::new(FakeLink::default());
        let c = candidate(Arc::clone(&link));
        assert!(LOOPBACK.matches(&c) && !ICUE.matches(&c));
        assert_eq!(LOOPBACK.stability(), Stability::Experimental);
        let id = LOOPBACK.identify(&c).expect("id");
        assert_eq!(
            LOOPBACK.offline_info(&c).map(|i| i.led_count()),
            Some(3),
            "offline devices keep their zones"
        );
        let mut dev = LOOPBACK.open(&c).expect("open");
        let red = [Rgb::new(255, 0, 0); 3];
        dev.write_frame(Frame::Rgb(&red)).expect("write");
        assert_eq!(*link.frames.lock().expect("lock"), vec![red.to_vec()]);
        assert!(
            dev.write_frame(Frame::Rgb(&red[..2])).is_err(),
            "length is checked"
        );
        assert!(dev.set_mode(0, &ModeSettings::default()).is_err());

        link.down.store(true, Ordering::SeqCst);
        let e = dev.write_frame(Frame::Rgb(&red)).expect_err("offline");
        assert_eq!(e.code(), orlum_core::ErrorCode::DeviceIo);
        assert_eq!(classify_open_error(&e), Some(DeviceStatus::Offline));
        assert!(e.hint().is_some_and(|h| h.contains("orlum bridge run")));
        let e = LOOPBACK.open(&c).err().expect("open fails offline");
        assert_eq!(classify_open_error(&e), Some(DeviceStatus::Offline));

        dev.close().expect("close");
        drop(dev);
        assert_eq!(
            *link.released.lock().expect("lock"),
            vec![id],
            "released once"
        );
    }
}
