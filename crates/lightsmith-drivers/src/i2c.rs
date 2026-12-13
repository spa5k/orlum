// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! I2C / SMBus access shared by every driver that talks to a register-file lighting
//! controller: motherboard SMBus hosts (through PawnIO), and the I2C masters of graphics
//! cards (NVAPI, AMD ADLX). Change `add-smbus-gpu-hue-devices`, design D1.
//!
//! Safety model (docs/PLAN.md §5 "SMBus safety rules"):
//!
//! - There is deliberately **no SMBus quick-write** and no bus scan helper. A driver names
//!   every address it touches.
//! - Detection code receives the bus wrapped in [`ReadOnly`], so a write during detection is
//!   an `internal` error that never reaches the hardware, by construction.
//! - A compound operation (a register-pointer write and its data, a remap step, a bounded
//!   vendor transaction) runs inside [`grouped`]: a backend that shares the bus with other
//!   programs (PawnIO's system-wide SMBus mutex) keeps exclusive access for the whole group,
//!   so no foreign transaction lands between its parts.
//! - [`FakeI2c`] is the test double. It records every operation in order, and the
//!   boundaries of every group.

use std::collections::BTreeMap;

use lightsmith_core::{Error, Result};

/// Largest SMBus block (`I2C_SMBUS_BLOCK_MAX`).
pub const SMBUS_BLOCK_MAX: usize = 32;

/// First and last 7-bit address a driver may name. `0x00`-`0x07` and `0x78`-`0x7f` are
/// reserved by the I2C specification.
pub const ADDR_MIN: u8 = 0x08;
/// See [`ADDR_MIN`].
pub const ADDR_MAX: u8 = 0x77;

/// Reject reserved 7-bit addresses before anything is sent.
pub fn check_addr(addr: u8) -> Result<()> {
    if (ADDR_MIN..=ADDR_MAX).contains(&addr) {
        Ok(())
    } else {
        Err(Error::internal(format!(
            "I2C address 0x{addr:02x} is reserved and is never used"
        )))
    }
}

/// One I2C or SMBus segment. Addresses are 7-bit. Every method is one bus transaction.
///
/// A backend implements what its hardware can do and leaves the rest at the default, which
/// fails with `unsupported`. SMBus hosts implement the byte, word and block calls; GPU I2C
/// masters implement [`I2cBus::i2c_write`] and [`I2cBus::i2c_read`] and usually map the
/// byte calls onto them.
pub trait I2cBus: Send {
    /// Short description for logs and hints, e.g. `PIIX4 port 0` or `NVAPI gpu0 port 1`.
    fn label(&self) -> String;

    /// SMBus "receive byte": read one byte without a command code.
    fn read_byte(&mut self, addr: u8) -> Result<u8> {
        Err(unsupported(self, addr, "receive byte"))
    }

    /// SMBus "read byte data": read the byte at `command`.
    fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8> {
        let _ = command;
        Err(unsupported(self, addr, "read byte data"))
    }

    /// SMBus "read word data": read the little-endian word at `command`.
    fn read_word_data(&mut self, addr: u8, command: u8) -> Result<u16> {
        let _ = command;
        Err(unsupported(self, addr, "read word data"))
    }

    /// SMBus "read block data": the device reports the length. Returns the bytes read
    /// (at most [`SMBUS_BLOCK_MAX`]).
    fn read_block_data(&mut self, addr: u8, command: u8) -> Result<Vec<u8>> {
        let _ = command;
        Err(unsupported(self, addr, "read block data"))
    }

    /// SMBus "send byte": write one byte without a command code.
    fn write_byte(&mut self, addr: u8, value: u8) -> Result<()> {
        let _ = value;
        Err(unsupported(self, addr, "send byte"))
    }

    /// SMBus "write byte data".
    fn write_byte_data(&mut self, addr: u8, command: u8, value: u8) -> Result<()> {
        let _ = (command, value);
        Err(unsupported(self, addr, "write byte data"))
    }

    /// SMBus "write word data" (little-endian on the wire).
    fn write_word_data(&mut self, addr: u8, command: u8, value: u16) -> Result<()> {
        let _ = (command, value);
        Err(unsupported(self, addr, "write word data"))
    }

    /// SMBus "write block data" (length byte, then at most [`SMBUS_BLOCK_MAX`] bytes).
    fn write_block_data(&mut self, addr: u8, command: u8, data: &[u8]) -> Result<()> {
        let _ = (command, data);
        Err(unsupported(self, addr, "write block data"))
    }

    /// Plain I2C write of `data` (no command code, no length byte).
    fn i2c_write(&mut self, addr: u8, data: &[u8]) -> Result<()> {
        let _ = data;
        Err(unsupported(self, addr, "raw I2C write"))
    }

    /// Plain I2C read that fills `buf` (no command code).
    fn i2c_read(&mut self, addr: u8, buf: &mut [u8]) -> Result<()> {
        let _ = buf;
        Err(unsupported(self, addr, "raw I2C read"))
    }

    /// Start a compound operation: until the matching [`I2cBus::end_group`], the backend
    /// keeps exclusive access to the physical bus (for PawnIO: the system-wide SMBus mutex
    /// and the PIIX4 port selection), so no other program's transaction is interleaved.
    /// Groups nest; only the outermost pair takes and releases the bus. Use [`grouped`]
    /// rather than calling this directly. Backends without other users keep the default.
    fn begin_group(&mut self) -> Result<()> {
        Ok(())
    }

    /// End the compound operation started by [`I2cBus::begin_group`].
    fn end_group(&mut self) {}
}

/// Ends a group when dropped, also while unwinding from a panic.
struct GroupGuard<'a> {
    bus: &'a mut dyn I2cBus,
}

impl Drop for GroupGuard<'_> {
    fn drop(&mut self) {
        self.bus.end_group();
    }
}

/// Run `f` as one compound operation on `bus` ([`I2cBus::begin_group`]). The group ends
/// when `f` returns or panics. If the bus cannot be taken, `f` does not run.
pub fn grouped<T>(bus: &mut dyn I2cBus, f: impl FnOnce(&mut dyn I2cBus) -> Result<T>) -> Result<T> {
    bus.begin_group()?;
    let guard = GroupGuard { bus };
    f(&mut *guard.bus)
}

fn unsupported<B: I2cBus + ?Sized>(bus: &B, addr: u8, what: &str) -> Error {
    Error::unsupported(format!(
        "{} cannot do a {what} (address 0x{addr:02x})",
        bus.label()
    ))
}

impl<B: I2cBus + ?Sized> I2cBus for Box<B> {
    fn label(&self) -> String {
        (**self).label()
    }
    fn read_byte(&mut self, addr: u8) -> Result<u8> {
        (**self).read_byte(addr)
    }
    fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8> {
        (**self).read_byte_data(addr, command)
    }
    fn read_word_data(&mut self, addr: u8, command: u8) -> Result<u16> {
        (**self).read_word_data(addr, command)
    }
    fn read_block_data(&mut self, addr: u8, command: u8) -> Result<Vec<u8>> {
        (**self).read_block_data(addr, command)
    }
    fn write_byte(&mut self, addr: u8, value: u8) -> Result<()> {
        (**self).write_byte(addr, value)
    }
    fn write_byte_data(&mut self, addr: u8, command: u8, value: u8) -> Result<()> {
        (**self).write_byte_data(addr, command, value)
    }
    fn write_word_data(&mut self, addr: u8, command: u8, value: u16) -> Result<()> {
        (**self).write_word_data(addr, command, value)
    }
    fn write_block_data(&mut self, addr: u8, command: u8, data: &[u8]) -> Result<()> {
        (**self).write_block_data(addr, command, data)
    }
    fn i2c_write(&mut self, addr: u8, data: &[u8]) -> Result<()> {
        (**self).i2c_write(addr, data)
    }
    fn i2c_read(&mut self, addr: u8, buf: &mut [u8]) -> Result<()> {
        (**self).i2c_read(addr, buf)
    }
    fn begin_group(&mut self) -> Result<()> {
        (**self).begin_group()
    }
    fn end_group(&mut self) {
        (**self).end_group()
    }
}

/// Error reason of a write refused by [`ReadOnly`].
pub const REASON_READ_ONLY_BUS: &str = "read_only_bus";

/// A bus view that passes reads through and refuses every write before it is sent.
/// Detection and probe code gets the bus only through this wrapper.
pub struct ReadOnly<'a>(pub &'a mut dyn I2cBus);

impl ReadOnly<'_> {
    fn refuse(&self, addr: u8, what: &str) -> Error {
        Error::internal(format!(
            "refused a {what} to 0x{addr:02x} on {}: detection is read-only",
            self.0.label()
        ))
        .with_reason(REASON_READ_ONLY_BUS)
    }
}

impl I2cBus for ReadOnly<'_> {
    fn label(&self) -> String {
        self.0.label()
    }
    fn read_byte(&mut self, addr: u8) -> Result<u8> {
        self.0.read_byte(addr)
    }
    fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8> {
        self.0.read_byte_data(addr, command)
    }
    fn read_word_data(&mut self, addr: u8, command: u8) -> Result<u16> {
        self.0.read_word_data(addr, command)
    }
    fn read_block_data(&mut self, addr: u8, command: u8) -> Result<Vec<u8>> {
        self.0.read_block_data(addr, command)
    }
    fn write_byte(&mut self, addr: u8, _: u8) -> Result<()> {
        Err(self.refuse(addr, "send byte"))
    }
    fn write_byte_data(&mut self, addr: u8, _: u8, _: u8) -> Result<()> {
        Err(self.refuse(addr, "write byte data"))
    }
    fn write_word_data(&mut self, addr: u8, _: u8, _: u16) -> Result<()> {
        Err(self.refuse(addr, "write word data"))
    }
    fn write_block_data(&mut self, addr: u8, _: u8, _: &[u8]) -> Result<()> {
        Err(self.refuse(addr, "write block data"))
    }
    fn i2c_write(&mut self, addr: u8, _: &[u8]) -> Result<()> {
        Err(self.refuse(addr, "raw I2C write"))
    }
    fn i2c_read(&mut self, addr: u8, buf: &mut [u8]) -> Result<()> {
        self.0.i2c_read(addr, buf)
    }
    fn begin_group(&mut self) -> Result<()> {
        self.0.begin_group()
    }
    fn end_group(&mut self) {
        self.0.end_group()
    }
}

/// A pass-through bus view that records every transaction that reaches `inner`, so a tool
/// can show afterwards exactly what was sent (the SMBus probe prints "no writes were sent"
/// from this record). Wrap it in [`ReadOnly`] to refuse writes before they are recorded.
pub struct Recorder<'a> {
    inner: &'a mut dyn I2cBus,
    ops: Vec<I2cOp>,
}

impl<'a> Recorder<'a> {
    pub fn new(inner: &'a mut dyn I2cBus) -> Self {
        Self {
            inner,
            ops: Vec::new(),
        }
    }

    /// Every transaction passed to the bus, in order (whether or not it succeeded).
    pub fn ops(&self) -> &[I2cOp] {
        &self.ops
    }

    /// Only the transactions that change device state.
    pub fn writes(&self) -> Vec<I2cOp> {
        self.ops.iter().filter(|o| o.is_write()).cloned().collect()
    }
}

impl I2cBus for Recorder<'_> {
    fn label(&self) -> String {
        self.inner.label()
    }
    fn read_byte(&mut self, addr: u8) -> Result<u8> {
        self.ops.push(I2cOp::ReadByte { addr });
        self.inner.read_byte(addr)
    }
    fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8> {
        self.ops.push(I2cOp::ReadByteData { addr, command });
        self.inner.read_byte_data(addr, command)
    }
    fn read_word_data(&mut self, addr: u8, command: u8) -> Result<u16> {
        self.ops.push(I2cOp::ReadWordData { addr, command });
        self.inner.read_word_data(addr, command)
    }
    fn read_block_data(&mut self, addr: u8, command: u8) -> Result<Vec<u8>> {
        self.ops.push(I2cOp::ReadBlockData { addr, command });
        self.inner.read_block_data(addr, command)
    }
    fn write_byte(&mut self, addr: u8, value: u8) -> Result<()> {
        self.ops.push(I2cOp::WriteByte { addr, value });
        self.inner.write_byte(addr, value)
    }
    fn write_byte_data(&mut self, addr: u8, command: u8, value: u8) -> Result<()> {
        self.ops.push(I2cOp::WriteByteData {
            addr,
            command,
            value,
        });
        self.inner.write_byte_data(addr, command, value)
    }
    fn write_word_data(&mut self, addr: u8, command: u8, value: u16) -> Result<()> {
        self.ops.push(I2cOp::WriteWordData {
            addr,
            command,
            value,
        });
        self.inner.write_word_data(addr, command, value)
    }
    fn write_block_data(&mut self, addr: u8, command: u8, data: &[u8]) -> Result<()> {
        self.ops.push(I2cOp::WriteBlockData {
            addr,
            command,
            data: data.to_vec(),
        });
        self.inner.write_block_data(addr, command, data)
    }
    fn i2c_write(&mut self, addr: u8, data: &[u8]) -> Result<()> {
        self.ops.push(I2cOp::I2cWrite {
            addr,
            data: data.to_vec(),
        });
        self.inner.i2c_write(addr, data)
    }
    fn i2c_read(&mut self, addr: u8, buf: &mut [u8]) -> Result<()> {
        self.ops.push(I2cOp::I2cRead {
            addr,
            len: buf.len(),
        });
        self.inner.i2c_read(addr, buf)
    }
    fn begin_group(&mut self) -> Result<()> {
        self.inner.begin_group()
    }
    fn end_group(&mut self) {
        self.inner.end_group()
    }
}

/// One recorded bus transaction of [`FakeI2c`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum I2cOp {
    ReadByte {
        addr: u8,
    },
    ReadByteData {
        addr: u8,
        command: u8,
    },
    ReadWordData {
        addr: u8,
        command: u8,
    },
    ReadBlockData {
        addr: u8,
        command: u8,
    },
    WriteByte {
        addr: u8,
        value: u8,
    },
    WriteByteData {
        addr: u8,
        command: u8,
        value: u8,
    },
    WriteWordData {
        addr: u8,
        command: u8,
        value: u16,
    },
    WriteBlockData {
        addr: u8,
        command: u8,
        data: Vec<u8>,
    },
    I2cWrite {
        addr: u8,
        data: Vec<u8>,
    },
    I2cRead {
        addr: u8,
        len: usize,
    },
}

impl I2cOp {
    /// Whether the transaction changes device state.
    pub fn is_write(&self) -> bool {
        matches!(
            self,
            Self::WriteByte { .. }
                | Self::WriteByteData { .. }
                | Self::WriteWordData { .. }
                | Self::WriteBlockData { .. }
                | Self::I2cWrite { .. }
        )
    }
}

/// Reply hook of a [`FakeI2c`] device: gets each transaction addressed to it and returns
/// the bytes a read yields (ignored for writes). `None` means "no acknowledge".
pub type FakeHandler = Box<dyn FnMut(&I2cOp) -> Option<Vec<u8>> + Send>;

/// In-memory bus for tests: devices are handlers keyed by address, and every transaction is
/// recorded, together with the boundaries of every outermost [`grouped`] operation. An
/// address with no handler does not acknowledge (`device_io`).
#[derive(Default)]
pub struct FakeI2c {
    devices: BTreeMap<u8, FakeHandler>,
    ops: Vec<I2cOp>,
    /// Op index ranges of completed outermost groups.
    groups: Vec<std::ops::Range<usize>>,
    /// Nesting depth and start index of the open group.
    group_depth: usize,
    group_start: usize,
}

impl FakeI2c {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a device with a custom handler.
    pub fn with_device(mut self, addr: u8, handler: FakeHandler) -> Self {
        self.devices.insert(addr, handler);
        self
    }

    /// Add a plain 8-bit register file: byte-data reads return `regs[command]` (0 when
    /// unset) and byte-data writes store. Other transactions acknowledge and read zeros.
    pub fn with_registers(self, addr: u8, regs: impl IntoIterator<Item = (u8, u8)>) -> Self {
        let mut map: BTreeMap<u8, u8> = regs.into_iter().collect();
        self.with_device(
            addr,
            Box::new(move |op| match *op {
                I2cOp::ReadByteData { command, .. } => {
                    Some(vec![map.get(&command).copied().unwrap_or(0)])
                }
                I2cOp::WriteByteData { command, value, .. } => {
                    map.insert(command, value);
                    Some(Vec::new())
                }
                I2cOp::I2cRead { len, .. } => Some(vec![0; len]),
                _ => Some(vec![0; 2]),
            }),
        )
    }

    /// Every transaction so far, in order (including ones that were not acknowledged).
    pub fn ops(&self) -> &[I2cOp] {
        &self.ops
    }

    /// Only the transactions that change device state.
    pub fn writes(&self) -> Vec<I2cOp> {
        self.ops.iter().filter(|o| o.is_write()).cloned().collect()
    }

    /// Take the recorded transactions and forget the recorded groups.
    pub fn take_ops(&mut self) -> Vec<I2cOp> {
        self.groups.clear();
        self.group_start = 0;
        std::mem::take(&mut self.ops)
    }

    /// The transactions of every completed outermost group, in order.
    pub fn groups(&self) -> Vec<Vec<I2cOp>> {
        self.groups
            .iter()
            .map(|r| self.ops[r.clone()].to_vec())
            .collect()
    }

    /// Write transactions that were sent outside any group.
    pub fn ungrouped_writes(&self) -> Vec<I2cOp> {
        self.ops
            .iter()
            .enumerate()
            .filter(|(i, o)| {
                o.is_write()
                    && !self.groups.iter().any(|r| r.contains(i))
                    && !(self.group_depth > 0 && *i >= self.group_start)
            })
            .map(|(_, o)| o.clone())
            .collect()
    }

    fn run(&mut self, addr: u8, op: I2cOp) -> Result<Vec<u8>> {
        check_addr(addr)?;
        self.ops.push(op.clone());
        self.devices
            .get_mut(&addr)
            .and_then(|h| h(&op))
            .ok_or_else(|| {
                Error::device_io(format!("no acknowledge from 0x{addr:02x}")).with_reason("nack")
            })
    }
}

fn byte(reply: &[u8], i: usize) -> u8 {
    reply.get(i).copied().unwrap_or(0)
}

impl I2cBus for FakeI2c {
    fn label(&self) -> String {
        "fake I2C bus".to_owned()
    }
    fn read_byte(&mut self, addr: u8) -> Result<u8> {
        Ok(byte(&self.run(addr, I2cOp::ReadByte { addr })?, 0))
    }
    fn read_byte_data(&mut self, addr: u8, command: u8) -> Result<u8> {
        Ok(byte(
            &self.run(addr, I2cOp::ReadByteData { addr, command })?,
            0,
        ))
    }
    fn read_word_data(&mut self, addr: u8, command: u8) -> Result<u16> {
        let r = self.run(addr, I2cOp::ReadWordData { addr, command })?;
        Ok(u16::from_le_bytes([byte(&r, 0), byte(&r, 1)]))
    }
    fn read_block_data(&mut self, addr: u8, command: u8) -> Result<Vec<u8>> {
        let mut r = self.run(addr, I2cOp::ReadBlockData { addr, command })?;
        r.truncate(SMBUS_BLOCK_MAX);
        Ok(r)
    }
    fn write_byte(&mut self, addr: u8, value: u8) -> Result<()> {
        self.run(addr, I2cOp::WriteByte { addr, value }).map(drop)
    }
    fn write_byte_data(&mut self, addr: u8, command: u8, value: u8) -> Result<()> {
        self.run(
            addr,
            I2cOp::WriteByteData {
                addr,
                command,
                value,
            },
        )
        .map(drop)
    }
    fn write_word_data(&mut self, addr: u8, command: u8, value: u16) -> Result<()> {
        self.run(
            addr,
            I2cOp::WriteWordData {
                addr,
                command,
                value,
            },
        )
        .map(drop)
    }
    fn write_block_data(&mut self, addr: u8, command: u8, data: &[u8]) -> Result<()> {
        if data.len() > SMBUS_BLOCK_MAX {
            return Err(Error::internal("SMBus block longer than 32 bytes"));
        }
        self.run(
            addr,
            I2cOp::WriteBlockData {
                addr,
                command,
                data: data.to_vec(),
            },
        )
        .map(drop)
    }
    fn i2c_write(&mut self, addr: u8, data: &[u8]) -> Result<()> {
        self.run(
            addr,
            I2cOp::I2cWrite {
                addr,
                data: data.to_vec(),
            },
        )
        .map(drop)
    }
    fn i2c_read(&mut self, addr: u8, buf: &mut [u8]) -> Result<()> {
        let r = self.run(
            addr,
            I2cOp::I2cRead {
                addr,
                len: buf.len(),
            },
        )?;
        for (i, b) in buf.iter_mut().enumerate() {
            *b = byte(&r, i);
        }
        Ok(())
    }
    fn begin_group(&mut self) -> Result<()> {
        if self.group_depth == 0 {
            self.group_start = self.ops.len();
        }
        self.group_depth += 1;
        Ok(())
    }
    fn end_group(&mut self) {
        match self.group_depth {
            0 => {}
            1 => {
                self.group_depth = 0;
                self.groups.push(self.group_start..self.ops.len());
            }
            _ => self.group_depth -= 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_passes_reads_and_refuses_writes_before_the_bus() {
        let mut bus = FakeI2c::new().with_registers(0x58, [(0x01, 0x46)]);
        {
            let mut ro = ReadOnly(&mut bus);
            assert_eq!(ro.read_byte_data(0x58, 0x01).unwrap(), 0x46);
            for e in [
                ro.write_byte(0x58, 1).unwrap_err(),
                ro.write_byte_data(0x58, 1, 2).unwrap_err(),
                ro.write_word_data(0x58, 1, 2).unwrap_err(),
                ro.write_block_data(0x58, 1, &[2]).unwrap_err(),
                ro.i2c_write(0x58, &[1]).unwrap_err(),
            ] {
                assert_eq!(e.reason(), Some(REASON_READ_ONLY_BUS));
            }
        }
        assert!(bus.writes().is_empty());
        assert_eq!(
            bus.ops(),
            &[I2cOp::ReadByteData {
                addr: 0x58,
                command: 0x01
            }]
        );
    }

    #[test]
    fn groups_nest_and_end_on_error() {
        let mut bus = FakeI2c::new().with_registers(0x58, []);
        bus.write_byte_data(0x58, 0, 1).unwrap();
        grouped(&mut bus, |b| {
            b.write_byte_data(0x58, 1, 1)?;
            grouped(b, |b| b.read_byte_data(0x58, 1))?;
            b.write_byte_data(0x58, 2, 2)
        })
        .unwrap();
        let err: Result<()> = grouped(&mut bus, |b| {
            b.write_byte_data(0x58, 3, 3)?;
            b.write_byte_data(0x59, 3, 3)
        });
        assert!(err.is_err());
        let groups = bus.groups();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].len(), 3);
        assert_eq!(groups[1].len(), 2);
        assert_eq!(bus.ungrouped_writes().len(), 1);
    }

    #[test]
    fn absent_and_reserved_addresses() {
        let mut bus = FakeI2c::new();
        assert_eq!(
            bus.read_byte_data(0x58, 0).unwrap_err().reason(),
            Some("nack")
        );
        assert!(bus.read_byte_data(0x03, 0).is_err());
        assert!(bus.read_byte_data(0x78, 0).is_err());
        // Reserved addresses never reach the bus.
        assert_eq!(bus.ops().len(), 1);
    }
}
