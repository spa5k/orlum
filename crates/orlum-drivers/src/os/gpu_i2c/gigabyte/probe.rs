// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUController.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUController.h @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/RGBController_GigabyteRGBFusion2BlackwellGPU.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: Controllers/GigabyteRGBFusion2BlackwellGPUController/GigabyteRGBFusion2BlackwellGPUControllerDetect.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream: part of the OpenRGB project (no individual author line in these files).
//! Detection and the handshake.

use orlum_core::{Error, Result};

use super::*;
use crate::i2c::{I2cBus, ReadOnly};

/// Detection: one plain 4-byte read at [`ADDRESS`] through [`ReadOnly`], to see that something
/// acknowledges. Never writes. Returns the bytes read (their content is not interpreted).
pub fn detect(bus: &mut dyn I2cBus) -> Result<[u8; REPLY_LEN]> {
    let mut ro = ReadOnly(bus);
    let mut buf = [0u8; REPLY_LEN];
    ro.i2c_read(ADDRESS, &mut buf)?;
    Ok(buf)
}

/// The handshake packet: `10 01` followed by 62 zero bytes.
pub fn handshake_packet() -> [u8; PACKET_LEN] {
    let mut p = [0u8; PACKET_LEN];
    p[0] = REG_HANDSHAKE;
    p[1] = 0x01;
    p
}

/// Whether a handshake reply is one the protocol documents: `01 01 01 xx` (NVIDIA) or
/// `01 02 01 xx` (AMD).
pub fn reply_ok(reply: &[u8; REPLY_LEN]) -> bool {
    reply[0] == 0x01 && matches!(reply[1], 0x01 | 0x02) && reply[2] == 0x01
}

/// Hex bytes separated by spaces.
pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Error reason of a handshake reply that does not match.
pub const REASON_HANDSHAKE_REJECTED: &str = "handshake_rejected";

/// The handshake: one 64-byte write of [`handshake_packet`], then a 4-byte read, checked with
/// [`reply_ok`]. Sent only when the device is opened with the driver enabled. Changes no
/// lighting.
pub fn handshake(bus: &mut dyn I2cBus) -> Result<[u8; REPLY_LEN]> {
    bus.i2c_write(ADDRESS, &handshake_packet())?;
    let mut reply = [0u8; REPLY_LEN];
    bus.i2c_read(ADDRESS, &mut reply)?;
    if !reply_ok(&reply) {
        return Err(Error::device_io(format!(
            "the lighting controller at 0x{ADDRESS:02x} gave an unexpected handshake reply ({}); expected 01 01 01 xx or 01 02 01 xx",
            hex(&reply)
        ))
        .with_reason(REASON_HANDSHAKE_REJECTED));
    }
    Ok(reply)
}
