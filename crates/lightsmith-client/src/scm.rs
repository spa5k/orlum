// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Read-only queries of the `Lightsmith` Windows service. Needs no elevation: only
//! `SC_MANAGER_CONNECT`, `SERVICE_QUERY_STATUS` and `SERVICE_QUERY_CONFIG` are requested, which
//! interactive users hold by default.

use windows_service::service::{ServiceAccess, ServiceState as WsState};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

/// Name of the Windows service.
pub const SERVICE_NAME: &str = "Lightsmith";

const ERROR_SERVICE_DOES_NOT_EXIST: i32 = 1060;

/// Coarse state of the `Lightsmith` service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceState {
    NotInstalled,
    Stopped,
    StartPending,
    Running {
        pid: u32,
    },
    /// Any other state (stop pending, paused, ...) or the query failed.
    Other,
}

fn open(access: ServiceAccess) -> Result<windows_service::service::Service, ServiceState> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .map_err(|_| ServiceState::Other)?;
    manager
        .open_service(SERVICE_NAME, access)
        .map_err(|e| match e {
            windows_service::Error::Winapi(io)
                if io.raw_os_error() == Some(ERROR_SERVICE_DOES_NOT_EXIST) =>
            {
                ServiceState::NotInstalled
            }
            _ => ServiceState::Other,
        })
}

/// Query the service state. Failures map to `NotInstalled` (service absent) or `Other`.
pub fn query_service() -> ServiceState {
    let service = match open(ServiceAccess::QUERY_STATUS) {
        Ok(s) => s,
        Err(state) => return state,
    };
    let Ok(status) = service.query_status() else {
        return ServiceState::Other;
    };
    match status.current_state {
        WsState::Stopped => ServiceState::Stopped,
        WsState::StartPending => ServiceState::StartPending,
        WsState::Running => match status.process_id {
            Some(pid) if pid != 0 => ServiceState::Running { pid },
            _ => ServiceState::Other,
        },
        _ => ServiceState::Other,
    }
}

/// The account the service runs as (`QueryServiceConfigW` start name), e.g. `LocalSystem`.
pub fn service_account() -> Option<String> {
    let service = open(ServiceAccess::QUERY_CONFIG).ok()?;
    let config = service.query_config().ok()?;
    config
        .account_name
        .map(|name| name.to_string_lossy().into_owned())
}

/// Whether an SCM account name denotes LocalSystem.
pub fn is_local_system_account(account: &str) -> bool {
    account.eq_ignore_ascii_case("LocalSystem")
        || account.eq_ignore_ascii_case(r".\LocalSystem")
        || account.eq_ignore_ascii_case(r"NT AUTHORITY\SYSTEM")
}
