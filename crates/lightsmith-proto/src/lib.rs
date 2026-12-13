// SPDX-License-Identifier: GPL-3.0-or-later
//! IPC wire types, framing and the session layer (JSON-RPC 2.0 over a named pipe).
#![forbid(unsafe_code)]

pub mod bridge;
pub mod frame;
pub mod rpc;
pub mod session;
pub mod types;

/// Current IPC protocol version.
pub const PROTOCOL_VERSION: u32 = 1;

/// Maximum IPC frame payload size in bytes (1 MiB).
pub const MAX_FRAME: usize = 1 << 20;

pub use session::{RequestHandler, Session, SessionReply};
