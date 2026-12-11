// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Windows service host (`lightsmithd service`, started by the SCM) using `windows-service`.

use std::ffi::OsString;
use std::os::windows::io::AsRawHandle;
use std::sync::Arc;
use std::time::Duration;

use lightsmith_core::{Error, Result};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Power::RegisterPowerSettingNotification;
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_SERVICE_HANDLE;
use windows_service::service::{
    DisplayState, PowerBroadcastSetting, PowerEventParam, ServiceControl, ServiceControlAccept,
    ServiceExitCode, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{
    self, ServiceControlHandlerResult, ServiceStatusHandle,
};
use windows_service::{define_windows_service, service_dispatcher};

use crate::daemon::{Daemon, DaemonMode, DaemonOptions, HostEvent, host_events};
use crate::power::DisplayTracker;

/// Registered service name.
pub const SERVICE_NAME: &str = "Lightsmith";

/// `ERROR_FAILED_SERVICE_CONTROLLER_CONNECT`: the process was not started by the SCM.
const ERROR_FAILED_SERVICE_CONTROLLER_CONNECT: i32 = 1063;

define_windows_service!(ffi_service_main, service_entry);

/// `lightsmithd service`: hand the process to the service dispatcher. Returns when the service
/// has stopped. Run from a console, it fails with `usage` (exit 2).
pub fn dispatch() -> Result<()> {
    match service_dispatcher::start(SERVICE_NAME, ffi_service_main) {
        Ok(()) => Ok(()),
        Err(windows_service::Error::Winapi(e))
            if e.raw_os_error() == Some(ERROR_FAILED_SERVICE_CONTROLLER_CONNECT) =>
        {
            Err(Error::usage(
                "`lightsmithd service` is the service entry point and must be started by the Service Control Manager",
            )
            .with_hint(
                "use `lightsmithd run` to run the daemon in this console, or `lightsmithd start` (elevated) to start the installed service",
            ))
        }
        Err(e) => Err(Error::internal(format!("cannot start the service dispatcher: {e}"))),
    }
}

fn service_entry(_args: Vec<OsString>) {
    if let Err(e) = run_service() {
        tracing::error!("service host failed: {}", e.message());
    }
}

fn status(state: ServiceState, exit: ServiceExitCode, wait_hint: Duration) -> ServiceStatus {
    let controls_accepted = if state == ServiceState::Running {
        ServiceControlAccept::STOP
            | ServiceControlAccept::SHUTDOWN
            | ServiceControlAccept::POWER_EVENT
            | ServiceControlAccept::SESSION_CHANGE
    } else {
        ServiceControlAccept::empty()
    };
    ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted,
        exit_code: exit,
        checkpoint: 0,
        wait_hint,
        process_id: None,
    }
}

fn report(handle: &ServiceStatusHandle, s: ServiceStatus) {
    if let Err(e) = handle.set_service_status(s) {
        tracing::warn!(error = %e, "SetServiceStatus failed");
    }
}

/// Map an SCM control to a host event (`None`: handled without an event or not implemented).
fn map_control(control: ServiceControl, display: &DisplayTracker) -> Option<HostEvent> {
    match control {
        ServiceControl::Stop => Some(HostEvent::Stop),
        ServiceControl::Shutdown => Some(HostEvent::Shutdown),
        ServiceControl::PowerEvent(p) => match p {
            PowerEventParam::Suspend => Some(HostEvent::Suspend),
            PowerEventParam::ResumeAutomatic | PowerEventParam::ResumeSuspend => {
                Some(HostEvent::Resume)
            }
            PowerEventParam::PowerSettingChange(PowerBroadcastSetting::ConsoleDisplayState(
                state,
            )) => {
                let raw = match state {
                    DisplayState::Off => 0,
                    DisplayState::On => 1,
                    DisplayState::Dimmed => 2,
                };
                display.update(raw).then_some(HostEvent::DisplayOn)
            }
            _ => None,
        },
        ServiceControl::SessionChange(p) => Some(HostEvent::SessionChange {
            session_id: p.notification.session_id,
            reason: p.reason as u32,
        }),
        _ => None,
    }
}

fn run_service() -> Result<()> {
    let (tx, rx) = host_events();
    let display = Arc::new(DisplayTracker::new());
    let handler = move |control: ServiceControl| -> ServiceControlHandlerResult {
        match control {
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            ServiceControl::Stop
            | ServiceControl::Shutdown
            | ServiceControl::PowerEvent(_)
            | ServiceControl::SessionChange(_) => {
                if let Some(ev) = map_control(control, &display) {
                    let _ = tx.send(ev);
                }
                ServiceControlHandlerResult::NoError
            }
            _ => ServiceControlHandlerResult::NotImplemented,
        }
    };
    let handle = service_control_handler::register(SERVICE_NAME, handler).map_err(|e| {
        Error::internal(format!("cannot register the service control handler: {e}"))
    })?;
    report(
        &handle,
        status(
            ServiceState::StartPending,
            ServiceExitCode::Win32(0),
            Duration::from_secs(10),
        ),
    );

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            report(
                &handle,
                status(
                    ServiceState::Stopped,
                    ServiceExitCode::ServiceSpecific(1),
                    Duration::ZERO,
                ),
            );
            return Err(Error::internal(format!(
                "cannot start the async runtime: {e}"
            )));
        }
    };

    let started = runtime.block_on(Daemon::start(DaemonOptions::new(DaemonMode::Service)));
    let daemon = match started {
        Ok(d) => d,
        Err(e) => {
            report(
                &handle,
                status(
                    ServiceState::Stopped,
                    ServiceExitCode::ServiceSpecific(e.exit_code() as u32),
                    Duration::ZERO,
                ),
            );
            runtime.shutdown_timeout(Duration::from_millis(500));
            return Err(e);
        }
    };
    report(
        &handle,
        status(
            ServiceState::Running,
            ServiceExitCode::Win32(0),
            Duration::ZERO,
        ),
    );

    // Modern Standby: console display on/off arrives as SERVICE_CONTROL_POWEREVENT.
    // SAFETY: the status handle is valid for the lifetime of the service; the GUID is a static.
    if let Err(e) = unsafe {
        RegisterPowerSettingNotification(
            HANDLE(handle.as_raw_handle()),
            &GUID_CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_SERVICE_HANDLE,
        )
    } {
        tracing::warn!(error = %e, "display-state notifications unavailable");
    }

    runtime.block_on(daemon.run(rx, || {
        report(
            &handle,
            status(
                ServiceState::StopPending,
                ServiceExitCode::Win32(0),
                Duration::from_secs(5),
            ),
        );
    }));
    runtime.shutdown_timeout(Duration::from_millis(500));
    report(
        &handle,
        status(
            ServiceState::Stopped,
            ServiceExitCode::Win32(0),
            Duration::ZERO,
        ),
    );
    Ok(())
}
