// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Settings that only Windows can honour (add-macos-app D12). Off Windows they do not stop the
//! daemon: each one that is switched on becomes a `daemon.status` warning naming the feature.

use orlum_proto::types::Warning;

use super::EngineConfig;
use super::field::{WithHint, warning};

/// Warning code for a setting this operating system cannot honour.
pub(crate) const UNSUPPORTED_ON_THIS_SYSTEM: &str = "config_unsupported_on_this_system";

/// Push one warning per Windows-only feature that `cfg` switches on.
pub(super) fn windows_only(cfg: &EngineConfig, warnings: &mut Vec<Warning>) {
    if cfg.smbus.enabled {
        warnings.push(
            warning(
                UNSUPPORTED_ON_THIS_SYSTEM,
                "SMBus is not available on this system: `[smbus] enabled = true` is ignored"
                    .to_owned(),
            )
            .with_hint(
                "SMBus (DRAM and motherboard) lighting works only on Windows, through PawnIO.",
            ),
        );
    }
    if cfg.sensors.enabled == Some(true) {
        warnings.push(
            warning(
                UNSUPPORTED_ON_THIS_SYSTEM,
                "the `os` sensor bus is not available on this system: `[sensors] enabled = true` is ignored"
                    .to_owned(),
            )
            .with_hint("Host and GPU sensors are read only on Windows."),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::load_str;
    use super::UNSUPPORTED_ON_THIS_SYSTEM;

    #[test]
    fn smbus_and_sensors_become_warnings() {
        let (cfg, warnings) = load_str("[smbus]\nenabled = true\n[sensors]\nenabled = true\n");
        assert!(cfg.smbus.enabled);
        let ours: Vec<_> = warnings
            .iter()
            .filter(|w| w.code == UNSUPPORTED_ON_THIS_SYSTEM)
            .collect();
        assert_eq!(ours.len(), 2, "{warnings:?}");
        assert!(ours.iter().any(|w| w.message.contains("SMBus")));
    }

    #[test]
    fn defaults_warn_nothing() {
        let (_, warnings) = load_str("");
        assert!(warnings.is_empty(), "{warnings:?}");
    }
}
