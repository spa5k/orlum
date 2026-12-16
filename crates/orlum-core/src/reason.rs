// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 The Orlum contributors

//! `error.data.reason` values: the stable, snake_case tags clients branch on.
//!
//! A reason refines an [`ErrorCode`](crate::ErrorCode); the comment on each constant names
//! the code it comes with. The values are wire contract: never change one. Use these
//! constants with [`Error::with_reason`](crate::Error::with_reason) and when matching
//! [`Error::reason`](crate::Error::reason), never a string literal (ast-grep rule
//! `no-literal-reason`).
//!
//! The first group is listed in `openspec/config.yaml`; the rest are used on the wire but not
//! listed there yet.

// --- Listed in openspec/config.yaml -------------------------------------------------------

/// `permission_denied`: the pipe server is neither LocalSystem nor the client's own user.
pub const UNTRUSTED_SERVER: &str = "untrusted_server";
/// `invalid_params`: the property cannot be written.
pub const READ_ONLY: &str = "read_only";
/// `invalid_params`: a value is outside the allowed range, step or options (a property value,
/// a zone LED count).
pub const OUT_OF_RANGE: &str = "out_of_range";
/// `not_found`: no matched device has the property.
pub const UNKNOWN_PROPERTY: &str = "unknown_property";
/// `permission_denied`: the call needs an elevated member of Administrators.
pub const NOT_ELEVATED: &str = "not_elevated";
/// `invalid_params`: a consent flag (`--yes`, `--read-reports`, `--accept-risk`, ...) is missing.
pub const CONSENT_REQUIRED: &str = "consent_required";
/// `invalid_params`: report submission without an approved bundle.
pub const NOT_REVIEWED: &str = "not_reviewed";
/// `unsupported`: USBPcap is not installed.
pub const USBPCAP_NOT_INSTALLED: &str = "usbpcap_not_installed";
/// The open error of a device that only a switched-off driver claims.
pub const EXPERIMENTAL_DISABLED: &str = "experimental_disabled";
/// `unsupported`: PawnIO is not installed, cannot be loaded, or the process lacks the rights
/// it needs (Administrator / the Orlum service).
pub const PAWNIO_MISSING: &str = "pawnio_missing";
/// `unsupported`: PawnIO is installed but the SMBus module files were not found.
pub const PAWNIO_MODULES_MISSING: &str = "pawnio_modules_missing";
/// `unsupported`: a PawnIO module file whose SHA-256 is not one of the pinned builds.
pub const PAWNIO_MODULE_UNVERIFIED: &str = "pawnio_module_unverified";
/// `unsupported`: the controller's read-back signature does not (or no longer) match.
pub const SIGNATURE_MISMATCH: &str = "signature_mismatch";
/// `unsupported`: an unknown controller id, model code or config table.
pub const UNKNOWN_CONTROLLER: &str = "unknown_controller";
/// `ownership_conflict`: a known lighting or SMBus tool is running, so nothing is written.
pub const SMBUS_TOOL_RUNNING: &str = "smbus_tool_running";
/// `internal`: a write to a protected SMBus address (SPD, SPD page select / write protect,
/// DDR5 module ranges) was refused.
pub const PROTECTED_ADDRESS: &str = "protected_address";
/// `internal`: a write was attempted during detection (through `i2c::ReadOnly`).
pub const READ_ONLY_BUS: &str = "read_only_bus";
/// `permission_denied`: the Hue bridge's link button was not pressed (bridge error 101).
/// Each `hue.pair` call is one attempt; retry about once per second.
pub const LINK_BUTTON_NOT_PRESSED: &str = "link_button_not_pressed";
/// `not_found`: no Hue bridge was found, or the bridge named by id is not known.
pub const NO_BRIDGE: &str = "no_bridge";
/// `invalid_params`: `hue.pair` named no bridge and several unpaired ones were found.
pub const AMBIGUOUS_BRIDGE: &str = "ambiguous_bridge";
/// `unsupported`: `bridge.config` or `bridge.attach` with a protocol other than 1.
pub const BRIDGE_PROTOCOL: &str = "bridge_protocol";
/// `invalid_params`: `bridge.poll` from a connection that is not the attached host.
pub const BRIDGE_NOT_ATTACHED: &str = "bridge_not_attached";
/// `already_exists`: another bridge host is attached.
pub const BRIDGE_HOST_ATTACHED: &str = "bridge_host_attached";
/// `permission_denied`: in service mode only a client in the active console session may
/// attach a bridge host.
pub const BRIDGE_NOT_CONSOLE_SESSION: &str = "bridge_not_console_session";
/// `invalid_params`: `bridge.attach` or `bridge.poll` from a client whose kind is not `bridge`.
pub const BRIDGE_CLIENT_KIND: &str = "bridge_client_kind";

// --- Used on the wire, not listed in openspec/config.yaml yet ------------------------------

/// `unsupported` (or `internal`): the device, driver or operation is not supported here.
pub const UNSUPPORTED: &str = "unsupported";
/// `device_io`: the device is not available (not open, unplugged, host gone).
pub const OFFLINE: &str = "offline";
/// `not_found` / `device_io`: the vendor app a bridge or SDK needs is not installed.
pub const APP_MISSING: &str = "app_missing";
/// `device_io`: the vendor app a bridge or SDK needs is installed but not running.
pub const APP_NOT_RUNNING: &str = "app_not_running";
/// `permission_denied` / `device_io`: the vendor app has its SDK switched off.
pub const SDK_DISABLED: &str = "sdk_disabled";
/// `unsupported`: the vendor SDK is older than the bridge needs.
pub const SDK_VERSION: &str = "sdk_version";
/// `permission_denied`: the OS refused access to the device or pipe.
pub const ACCESS_DENIED: &str = "access_denied";
/// `permission_denied`: the operation needs an elevated process.
pub const ELEVATION_REQUIRED: &str = "elevation_required";
/// `device_io`: the device or stream ended in the middle of a reply.
pub const UNEXPECTED_EOF: &str = "unexpected_eof";
/// `device_io`: the device answered with a negative acknowledgement.
pub const NACK: &str = "nack";
/// `device_io`: the device or service is busy; retry shortly.
pub const BUSY: &str = "busy";
/// `daemon_unavailable`: the daemon did not answer in time.
pub const TIMEOUT: &str = "timeout";
/// `device_io`: nothing answered a local HTTP endpoint (refused, reset or timed out).
pub const UNREACHABLE: &str = "unreachable";
/// `device_io`: a per-connection or per-device queue is full.
pub const QUEUE_FULL: &str = "queue_full";
/// `invalid_params`: a JSON-RPC request that is not valid.
pub const INVALID_REQUEST: &str = "invalid_request";
/// `invalid_params`: a JSON-RPC payload that is not valid JSON.
pub const PARSE_ERROR: &str = "parse_error";
/// `unsupported`: the JSON-RPC method does not exist.
pub const METHOD_NOT_FOUND: &str = "method_not_found";
/// `invalid_params`: a call before the `daemon.hello` handshake.
pub const HANDSHAKE_REQUIRED: &str = "handshake_required";
/// `unsupported`: the peer speaks another IPC protocol version.
pub const PROTOCOL_VERSION: &str = "protocol_version";
/// `invalid_params`: a frame larger than the framing limit.
pub const FRAME_TOO_LARGE: &str = "frame_too_large";
/// `invalid_params`: an empty frame.
pub const EMPTY_FRAME: &str = "empty_frame";
/// `internal`: the pipe server has as many clients as it accepts.
pub const TOO_MANY_CLIENTS: &str = "too_many_clients";
/// `permission_denied`: another process already owns the pipe name.
pub const PIPE_NAME_TAKEN: &str = "pipe_name_taken";
/// `invalid_params`: a local endpoint that is not on the loopback interface.
pub const NOT_LOOPBACK: &str = "not_loopback";
/// `permission_denied`: a file's signature could not be verified.
pub const SIGNATURE: &str = "signature";
/// `invalid_params`: a vendor library path that is not an absolute `.dll` path.
pub const LIBRARY_PATH: &str = "library_path";
/// `device_io`: the vendor library file could not be opened.
pub const LIBRARY_OPEN: &str = "library_open";
/// `device_io`: the vendor library could not be loaded.
pub const LIBRARY_LOAD: &str = "library_load";
/// `device_io`: iCUE did not grant control of its devices.
pub const ICUE_NO_CONTROL: &str = "icue_no_control";
/// `invalid_params`: a `bridge.attach` over the per-bridge or per-attach limits.
pub const BRIDGE_LIMITS: &str = "bridge_limits";
/// `unsupported`: the daemon is too old for this bridge host.
pub const BRIDGE_DAEMON_TOO_OLD: &str = "bridge_daemon_too_old";
/// `unsupported`: the keyboard's identify query failed or did not echo.
pub const IDENTIFY_FAILED: &str = "identify_failed";
/// A GPU lighting controller's handshake reply did not match.
pub const HANDSHAKE_REJECTED: &str = "handshake_rejected";
/// An SMBus address outside the driver's allow-list.
pub const ADDRESS_NOT_ALLOWED: &str = "address_not_allowed";
/// `unsupported`: this OS has no SMBus backend.
pub const NO_SMBUS_BACKEND: &str = "no_smbus_backend";
/// A "Micron" string marks a Crucial module (another family's silicon).
pub const MICRON_FENCED: &str = "micron_fenced";
/// The controllers at the shared SMBus address were moved to their own addresses.
pub const REMAPPED: &str = "remapped";
