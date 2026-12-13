// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The last identity each HID device opened with, kept in `<data_root>\devices.toml`.
//!
//! A wireless peripheral that is asleep behind its receiver cannot be opened, so right after
//! a restart the engine would only know the receiver. Remembering kind, vendor, name and
//! model lets it publish "Aula F75" (and the right picture) until the device answers again.
//! The file is a cache: it is never required, and a missing or broken one is ignored.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use orlum_core::{DeviceId, DeviceInfo, DeviceKind};
use serde::{Deserialize, Serialize};

use crate::events::lock;
use crate::persist::atomic_write;

/// File name under the data root.
pub(crate) const FILE_NAME: &str = "devices.toml";
const SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Identity {
    kind: DeviceKind,
    vendor: String,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    schema: u32,
    #[serde(default)]
    devices: BTreeMap<String, Identity>,
}

/// The identity cache. Read on first use, written when an identity changes.
pub(crate) struct Identities {
    path: PathBuf,
    devices: OnceLock<Mutex<BTreeMap<String, Identity>>>,
}

impl Identities {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            devices: OnceLock::new(),
        }
    }

    fn devices(&self) -> &Mutex<BTreeMap<String, Identity>> {
        self.devices.get_or_init(|| {
            let loaded = std::fs::read_to_string(&self.path)
                .ok()
                .and_then(|text| match toml::from_str::<File>(&text) {
                    Ok(file) if file.schema == SCHEMA => Some(file.devices),
                    Ok(_) => None,
                    Err(error) => {
                        tracing::warn!(path = %self.path.display(), %error, "ignoring unreadable device identity cache");
                        None
                    }
                })
                .unwrap_or_default();
            Mutex::new(loaded)
        })
    }

    /// Record what `info` (of an opened device) says it is.
    pub(crate) fn remember(&self, info: &DeviceInfo) {
        let identity = Identity {
            kind: info.kind,
            vendor: info.vendor.clone(),
            name: info.name.clone(),
            model: info.model.clone(),
        };
        let mut devices = lock(self.devices());
        let key = info.id.to_string();
        if devices.get(&key) == Some(&identity) {
            return;
        }
        devices.insert(key, identity);
        let file = File {
            schema: SCHEMA,
            devices: devices.clone(),
        };
        let written = toml::to_string(&file)
            .map_err(|e| e.to_string())
            .and_then(|text| {
                atomic_write(&self.path, text.as_bytes()).map_err(|e| e.message().to_owned())
            });
        if let Err(error) = written {
            tracing::warn!(path = %self.path.display(), error, "could not save the device identity cache");
        }
    }

    /// Give the description of a device that has not opened the identity it had last time.
    pub(crate) fn restore(&self, id: &DeviceId, info: &mut DeviceInfo) {
        let Some(known) = lock(self.devices()).get(&id.to_string()).cloned() else {
            return;
        };
        info.kind = known.kind;
        info.vendor = known.vendor;
        info.name = known.name;
        info.model = known.model;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use orlum_core::Caps;

    use super::*;

    fn info(id: &DeviceId, kind: DeviceKind, name: &str, model: Option<&str>) -> DeviceInfo {
        DeviceInfo {
            id: id.clone(),
            kind,
            vendor: "Aula".to_owned(),
            name: name.to_owned(),
            location: "port-1".to_owned(),
            serial: None,
            zones: Vec::new(),
            modes: Vec::new(),
            caps: Caps::default(),
            min_frame_interval: Duration::from_millis(16),
            keepalive_interval: None,
            model: model.map(str::to_owned),
            firmware_version: None,
            properties: Vec::new(),
        }
    }

    #[test]
    fn a_remembered_identity_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("orlum-identity-{}", fastrand::u64(..)));
        let path = dir.join(FILE_NAME);
        let id = DeviceId::new("hid", 0x3554, 0xfa09, "test").expect("id");

        Identities::new(path.clone()).remember(&info(
            &id,
            DeviceKind::Keyboard,
            "Aula F75",
            Some("0xcd"),
        ));

        let mut offline = info(&id, DeviceKind::Keyboard, "2.4G Wireless Keyboard", None);
        Identities::new(path.clone()).restore(&id, &mut offline);
        assert_eq!(offline.name, "Aula F75");
        assert_eq!(offline.model.as_deref(), Some("0xcd"));

        // A device never seen, and a broken file, change nothing.
        let other = DeviceId::new("hid", 1, 2, "other").expect("id");
        let mut unknown = info(&other, DeviceKind::Other, "Unknown device", None);
        Identities::new(path.clone()).restore(&other, &mut unknown);
        assert_eq!(unknown.name, "Unknown device");
        std::fs::write(&path, "not toml [").expect("write");
        let mut broken = info(&id, DeviceKind::Keyboard, "2.4G Wireless Keyboard", None);
        Identities::new(path).restore(&id, &mut broken);
        assert_eq!(broken.name, "2.4G Wireless Keyboard");
        let _ = std::fs::remove_dir_all(dir);
    }
}
