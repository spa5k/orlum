// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (c) 2026 Orlum contributors
//! Windows Firewall rule management for inbound mDNS (`Orlum (mDNS)`).

use orlum_core::{Error, Result};
use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK, VARIANT_TRUE};
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, NET_FW_ACTION_ALLOW, NET_FW_IP_PROTOCOL_UDP, NET_FW_PROFILE2_DOMAIN,
    NET_FW_PROFILE2_PRIVATE, NET_FW_RULE_DIR_IN, NetFwPolicy2, NetFwRule,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::BSTR;

/// Display name of the inbound mDNS Windows Firewall rule.
pub const RULE_NAME: &str = "Orlum (mDNS)";

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init() -> Result<Self> {
        // SAFETY: Standard COM initialization on the current thread.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr == S_OK || hr == S_FALSE {
            Ok(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self {
                should_uninit: false,
            })
        } else {
            Err(Error::internal(format!(
                "CoInitializeEx failed with HRESULT 0x{:08x}",
                hr.0 as u32
            )))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: Matches the successful `CoInitializeEx` call on this thread.
            unsafe {
                CoUninitialize();
            }
        }
    }
}

fn service_exe_path() -> String {
    let program_files =
        std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_owned());
    format!(r"{program_files}\Orlum\orlumd.exe")
}

/// Idempotently install the inbound "Orlum (mDNS)" Windows Firewall rule.
///
/// Scope: `%ProgramFiles%\Orlum\orlumd.exe`, UDP local port 5353,
/// remote scope `LocalSubnet`, private and domain profiles.
pub fn install() -> Result<()> {
    let _com = ComGuard::init()?;

    // SAFETY: COM is initialized on this thread; `NetFwPolicy2` and `NetFwRule` are standard
    // Windows Firewall COM classes.
    unsafe {
        let policy: INetFwPolicy2 = CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| Error::internal("failed to create INetFwPolicy2").with_source(e))?;
        let rules = policy
            .Rules()
            .map_err(|e| Error::internal("failed to get firewall rules").with_source(e))?;

        let name = BSTR::from(RULE_NAME);
        // Remove any stale rule with the same name so install is idempotent.
        let _ = rules.Remove(&name);

        let rule: INetFwRule = CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| Error::internal("failed to create INetFwRule").with_source(e))?;

        let app = BSTR::from(service_exe_path());
        let ports = BSTR::from("5353");
        let remote = BSTR::from("LocalSubnet");

        rule.SetName(&name)
            .map_err(|e| Error::internal("SetName failed").with_source(e))?;
        rule.SetApplicationName(&app)
            .map_err(|e| Error::internal("SetApplicationName failed").with_source(e))?;
        rule.SetProtocol(NET_FW_IP_PROTOCOL_UDP.0)
            .map_err(|e| Error::internal("SetProtocol failed").with_source(e))?;
        rule.SetLocalPorts(&ports)
            .map_err(|e| Error::internal("SetLocalPorts failed").with_source(e))?;
        rule.SetRemoteAddresses(&remote)
            .map_err(|e| Error::internal("SetRemoteAddresses failed").with_source(e))?;
        rule.SetDirection(NET_FW_RULE_DIR_IN)
            .map_err(|e| Error::internal("SetDirection failed").with_source(e))?;
        rule.SetAction(NET_FW_ACTION_ALLOW)
            .map_err(|e| Error::internal("SetAction failed").with_source(e))?;
        rule.SetProfiles(NET_FW_PROFILE2_PRIVATE.0 | NET_FW_PROFILE2_DOMAIN.0)
            .map_err(|e| Error::internal("SetProfiles failed").with_source(e))?;
        rule.SetEnabled(VARIANT_TRUE)
            .map_err(|e| Error::internal("SetEnabled failed").with_source(e))?;

        rules
            .Add(&rule)
            .map_err(|e| Error::permission_denied("failed to add firewall rule").with_source(e))?;
    }

    Ok(())
}

/// Idempotently remove the inbound "Orlum (mDNS)" Windows Firewall rule.
pub fn uninstall() -> Result<()> {
    remove_rule(RULE_NAME)
}

/// Idempotently remove the Windows Firewall rule named `rule_name`.
pub fn remove_rule(rule_name: &str) -> Result<()> {
    let _com = ComGuard::init()?;

    // SAFETY: COM is initialized on this thread; `NetFwPolicy2` is a standard Windows Firewall
    // COM class.
    unsafe {
        let policy: INetFwPolicy2 = CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| Error::internal("failed to create INetFwPolicy2").with_source(e))?;
        let rules = policy
            .Rules()
            .map_err(|e| Error::internal("failed to get firewall rules").with_source(e))?;

        let name = BSTR::from(rule_name);
        // `INetFwRules::Remove` is a no-op if the rule does not exist, or returns an error
        // if access is denied.
        if let Err(e) = rules.Remove(&name) {
            tracing::debug!(error = %e, "INetFwRules::Remove returned error (may not exist)");
        }
    }

    Ok(())
}
