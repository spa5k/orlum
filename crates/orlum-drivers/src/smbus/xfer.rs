// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Argument layout of the PawnIO SMBus modules' `ioctl_smbus_xfer` and `ioctl_identity`
//! (portable, so it is unit-tested everywhere; only the call itself is Windows-only).
//!
//! Verified against the module sources `SmbusPIIX4.p` and `SmbusI801.p` (PawnIO.Modules,
//! LGPL-2.1-or-later; read for the interface facts only, nothing copied):
//!
//! - `ioctl_smbus_xfer` input: `[0]` 7-bit address, `[1]` read (1) / write (0), `[2]` command,
//!   `[3]` protocol (`I2C_SMBUS_*` size code), `[4..9]` data. Byte, byte-data and word-data
//!   writes take the value in `[4]` (a send-byte takes its value in the command field, as in
//!   Linux). Block writes take the `i2c_smbus_data` block byte-packed little-endian from
//!   `[4]`: length byte, then the data. Input count 4..=9.
//! - Output: `[0]` the byte/word for simple reads. Block reads differ per module
//!   ([`BlockLayout`]): `SmbusPIIX4` packs length and data byte-wise from byte 0 of `[0]`
//!   (`pack_bytes_le(out_data, out, 33)`); `SmbusI801` puts the length in the whole cell
//!   `[0]` and packs the data from byte 8, i.e. from `[1]` (`out[0] = out_data[0]`,
//!   `pack_bytes_le(out_data, out, 32, 1, 8)`: source offset in cells, destination offset in
//!   bytes, per `include/util.inc`). Output count 0..=5. Verified against PawnIO.Modules
//!   release 0.2.12 (`SmbusI801.p` blob `500ad7e`, `SmbusPIIX4.p` blob `2e0e794`).
//! - `ioctl_identity` output: `[0]` controller name (ASCII, little-endian packed), `[1]` I/O
//!   base, `[2]` PCI vendor | device << 16 | subsystem vendor << 32 | subsystem device << 48.

use orlum_core::{Error, Result};

use crate::i2c::SMBUS_BLOCK_MAX;

/// `I2C_SMBUS_READ`.
pub(crate) const READ: u64 = 1;
/// `I2C_SMBUS_WRITE`.
pub(crate) const WRITE: u64 = 0;
/// `I2C_SMBUS_BYTE` (receive / send byte).
pub(crate) const PROTO_BYTE: u64 = 1;
/// `I2C_SMBUS_BYTE_DATA`.
pub(crate) const PROTO_BYTE_DATA: u64 = 2;
/// `I2C_SMBUS_WORD_DATA`.
pub(crate) const PROTO_WORD_DATA: u64 = 3;
/// `I2C_SMBUS_BLOCK_DATA`.
pub(crate) const PROTO_BLOCK_DATA: u64 = 5;

/// Number of input cells passed to `ioctl_smbus_xfer` (always the full 9).
pub(crate) const XFER_IN: usize = 9;
/// Number of output cells requested from `ioctl_smbus_xfer` (always the full 5).
pub(crate) const XFER_OUT: usize = 5;

/// One SMBus transaction, before packing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Xfer<'a> {
    ReadByte,
    ReadByteData(u8),
    ReadWordData(u8),
    ReadBlockData(u8),
    WriteByte(u8),
    WriteByteData(u8, u8),
    WriteWordData(u8, u16),
    WriteBlockData(u8, &'a [u8]),
}

impl Xfer<'_> {
    pub(crate) fn is_write(&self) -> bool {
        matches!(
            self,
            Self::WriteByte(_)
                | Self::WriteByteData(..)
                | Self::WriteWordData(..)
                | Self::WriteBlockData(..)
        )
    }
}

/// Pack `x` for address `addr` into the module's input cells.
pub(crate) fn pack(addr: u8, x: &Xfer<'_>) -> Result<[u64; XFER_IN]> {
    let mut input = [0u64; XFER_IN];
    input[0] = u64::from(addr & 0x7F);
    let (rw, command, proto) = match *x {
        Xfer::ReadByte => (READ, 0, PROTO_BYTE),
        Xfer::ReadByteData(c) => (READ, c, PROTO_BYTE_DATA),
        Xfer::ReadWordData(c) => (READ, c, PROTO_WORD_DATA),
        Xfer::ReadBlockData(c) => (READ, c, PROTO_BLOCK_DATA),
        Xfer::WriteByte(v) => (WRITE, v, PROTO_BYTE),
        Xfer::WriteByteData(c, v) => {
            input[4] = u64::from(v);
            (WRITE, c, PROTO_BYTE_DATA)
        }
        Xfer::WriteWordData(c, v) => {
            input[4] = u64::from(v);
            (WRITE, c, PROTO_WORD_DATA)
        }
        Xfer::WriteBlockData(c, data) => {
            if data.is_empty() || data.len() > SMBUS_BLOCK_MAX {
                return Err(Error::internal(format!(
                    "SMBus block write of {} bytes (1..=32 allowed)",
                    data.len()
                )));
            }
            let mut bytes = [0u8; (XFER_IN - 4) * 8];
            bytes[0] = data.len() as u8;
            bytes[1..=data.len()].copy_from_slice(data);
            for (i, cell) in bytes.as_chunks::<8>().0.iter().enumerate() {
                input[4 + i] = u64::from_le_bytes(*cell);
            }
            (WRITE, c, PROTO_BLOCK_DATA)
        }
    };
    input[1] = rw;
    input[2] = u64::from(command);
    input[3] = proto;
    Ok(input)
}

/// How a module returns the data of a block read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(windows),
    expect(
        unreachable_pub,
        reason = "public through the Windows-only PawnIO backend"
    )
)]
pub enum BlockLayout {
    /// `SmbusPIIX4`: length byte, then the data, byte-packed from byte 0 of `out[0]`.
    Piix4,
    /// `SmbusI801`: length in the whole cell `out[0]`, data byte-packed from `out[1]`.
    I801,
}

/// Data bytes of a block read from the output cells, decoded per module layout.
pub(crate) fn unpack_block(layout: BlockLayout, out: &[u64; XFER_OUT]) -> Result<Vec<u8>> {
    let bytes: Vec<u8> = out.iter().flat_map(|c| c.to_le_bytes()).collect();
    let (len, data) = match layout {
        BlockLayout::Piix4 => (u64::from(bytes[0]), &bytes[1..]),
        BlockLayout::I801 => (out[0], &bytes[8..]),
    };
    if len > SMBUS_BLOCK_MAX as u64 {
        return Err(Error::device_io(format!(
            "SMBus block read reported {len} bytes (at most 32)"
        )));
    }
    Ok(data[..len as usize].to_vec())
}

/// Decoded `ioctl_identity` output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Identity {
    pub name: String,
    pub io_base: u64,
    pub pci_vendor: u16,
    pub pci_device: u16,
    pub pci_subsys_vendor: u16,
    pub pci_subsys_device: u16,
}

/// Decode `ioctl_identity`'s three output cells.
pub(crate) fn unpack_identity(out: &[u64; 3]) -> Identity {
    let name: String = out[0]
        .to_le_bytes()
        .iter()
        .take_while(|b| **b != 0)
        .map(|b| {
            if b.is_ascii_graphic() {
                *b as char
            } else {
                '?'
            }
        })
        .collect();
    let ids = out[2];
    Identity {
        name,
        io_base: out[1],
        pci_vendor: (ids & 0xFFFF) as u16,
        pci_device: ((ids >> 16) & 0xFFFF) as u16,
        pci_subsys_vendor: ((ids >> 32) & 0xFFFF) as u16,
        pci_subsys_device: ((ids >> 48) & 0xFFFF) as u16,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_transactions() {
        assert_eq!(
            pack(0x77, &Xfer::ReadByteData(0xA0)).unwrap(),
            [0x77, 1, 0xA0, 2, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            pack(0x60, &Xfer::WriteByteData(0x08, 0x53)).unwrap(),
            [0x60, 0, 0x08, 2, 0x53, 0, 0, 0, 0]
        );
        assert_eq!(
            pack(0x77, &Xfer::WriteWordData(0x00, 0x0010)).unwrap(),
            [0x77, 0, 0x00, 3, 0x0010, 0, 0, 0, 0]
        );
        // Send byte: the value travels in the command field.
        assert_eq!(
            pack(0x40, &Xfer::WriteByte(0x5A)).unwrap(),
            [0x40, 0, 0x5A, 1, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            pack(0x50, &Xfer::ReadByte).unwrap(),
            [0x50, 1, 0, 1, 0, 0, 0, 0, 0]
        );
    }

    #[test]
    fn block_write_is_byte_packed_with_length_first() {
        let p = pack(0x77, &Xfer::WriteBlockData(0x03, &[0x11, 0x22, 0x33])).unwrap();
        assert_eq!(&p[..4], &[0x77, 0, 0x03, 5]);
        assert_eq!(p[4], 0x3322_1103);
        assert_eq!(&p[5..], &[0, 0, 0, 0]);
        let full: Vec<u8> = (1..=32).collect();
        let p = pack(0x77, &Xfer::WriteBlockData(0x03, &full)).unwrap();
        assert_eq!(p[4].to_le_bytes(), [32, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(p[8].to_le_bytes(), [32, 0, 0, 0, 0, 0, 0, 0]);
        assert!(pack(0x77, &Xfer::WriteBlockData(0x03, &[0; 33])).is_err());
        assert!(pack(0x77, &Xfer::WriteBlockData(0x03, &[])).is_err());
    }

    #[test]
    fn piix4_block_read_golden() {
        // pack_bytes_le(out_data, out, 33): byte 0 = length, then the data.
        let mut out = [0u64; XFER_OUT];
        out[0] = u64::from_le_bytes([3, 0xAA, 0xBB, 0xCC, 0, 0, 0, 0]);
        assert_eq!(
            unpack_block(BlockLayout::Piix4, &out).unwrap(),
            vec![0xAA, 0xBB, 0xCC]
        );
        let full: Vec<u8> = (1..=32).collect();
        let mut bytes = vec![32u8];
        bytes.extend(&full);
        bytes.resize(40, 0);
        let out: [u64; XFER_OUT] = std::array::from_fn(|i| {
            u64::from_le_bytes(bytes[i * 8..i * 8 + 8].try_into().unwrap())
        });
        assert_eq!(unpack_block(BlockLayout::Piix4, &out).unwrap(), full);
        let mut out = [0u64; XFER_OUT];
        out[0] = 40;
        assert!(unpack_block(BlockLayout::Piix4, &out).is_err());
    }

    #[test]
    fn i801_block_read_golden() {
        // out[0] = length (whole cell); pack_bytes_le(out_data, out, 32, 1, 8): data from
        // byte 8, i.e. out[1].
        let mut out = [0u64; XFER_OUT];
        out[0] = 3;
        out[1] = u64::from_le_bytes([0xAA, 0xBB, 0xCC, 0, 0, 0, 0, 0]);
        assert_eq!(
            unpack_block(BlockLayout::I801, &out).unwrap(),
            vec![0xAA, 0xBB, 0xCC]
        );
        // The PIIX4 decoder would read this as length 3 with data 00 00 00: the layouts differ.
        assert_eq!(
            unpack_block(BlockLayout::Piix4, &out).unwrap(),
            vec![0, 0, 0]
        );
        let full: Vec<u8> = (1..=32).collect();
        let mut out = [0u64; XFER_OUT];
        out[0] = 32;
        for i in 0..4 {
            out[1 + i] = u64::from_le_bytes(full[i * 8..i * 8 + 8].try_into().unwrap());
        }
        assert_eq!(unpack_block(BlockLayout::I801, &out).unwrap(), full);
        out[0] = 33;
        assert!(unpack_block(BlockLayout::I801, &out).is_err());
    }

    #[test]
    fn identity_decode() {
        let id = unpack_identity(&[
            u64::from_le_bytes(*b"PIIX4\0\0\0"),
            0x0B00,
            0x1043_8877_790B_1022,
        ]);
        assert_eq!(id.name, "PIIX4");
        assert_eq!(id.io_base, 0x0B00);
        assert_eq!((id.pci_vendor, id.pci_device), (0x1022, 0x790B));
        assert_eq!(
            (id.pci_subsys_vendor, id.pci_subsys_device),
            (0x8877, 0x1043)
        );
    }
}
