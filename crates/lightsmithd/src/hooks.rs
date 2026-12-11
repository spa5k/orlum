// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Install/uninstall hooks run by `lightsmithd install` and `uninstall`. Later changes register
//! here (mvp-03: the inbound "Lightsmith (mDNS)" firewall rule).

use lightsmith_core::Result;

/// One elevated install step owned by another capability.
#[derive(Debug, Clone, Copy)]
pub struct InstallHook {
    pub name: &'static str,
    pub install: fn() -> Result<()>,
    pub uninstall: fn() -> Result<()>,
}

/// Registered hooks, run in order on install and in reverse on uninstall.
pub fn hooks() -> Vec<InstallHook> {
    #[cfg(windows)]
    {
        vec![InstallHook {
            name: "mdns-firewall",
            install: lightsmith_drivers::net::firewall::install,
            uninstall: lightsmith_drivers::net::firewall::uninstall,
        }]
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}
