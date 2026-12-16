// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
// Ported from OpenRGB: i2c_smbus/Windows/i2c_smbus_nvapi.cpp @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Ported from OpenRGB: i2c_smbus/Windows/i2c_smbus_nvapi.h @ fbe93df29f3362c0b9b787700989ee6106deb1b6 (upstream GPL-2.0-or-later)
// Upstream author: Adam Honse (CalcProgrammer1), 21 Feb 2020. Part of the OpenRGB project.
//! Plain I2C on a GPU's port 1 through `NvAPI_I2CWriteEx` / `NvAPI_I2CReadEx`, as an
//! [`I2cBus`]. Protocol notes: docs/protocols/gigabyte.md §1, docs/protocols/gpu-lighting.md.
//!
//! Both functions are resolved by id with the rest of NVAPI (`super::NvApi::load`); a driver
//! that lacks either has no I2C and the GPU stays as it is. Every transfer is a raw block on
//! port 1 (`is_ddc_port = 0`, `port_id = 1`, `is_port_id_set = 1`), with no register address
//! (`i2c_reg_address = NULL`, `reg_addr_size = 0`), the 8-bit address `addr << 1` and the
//! default speed (`i2c_speed = 0xFFFF`, `i2c_speed_khz = 0`). Only the plain write and read are
//! implemented; the SMBus calls stay `unsupported`.
//!
//! `NV_I2C_INFO_V3` field order and types are facts taken from OpenRGB's bundled
//! `dependencies/NVFC/nvapi.h` (no licence tag; layout only, no code) and agree with NVIDIA's
//! public NVAPI SDK. Without `#pragma pack` the 64-bit layout is 64 bytes, so the version word
//! is `(3 << 16) | 64 = 0x00030040` (checked below and in the tests).

use std::mem::{offset_of, size_of};
use std::sync::Arc;

use orlum_core::{Error, Result};

use super::ffi::{NVAPI_OK, NvPhysicalGpuHandle, NvStatus, make_nvapi_version};
use super::{GpuHandle, NvApi, nvapi_err};
use crate::i2c::{I2cBus, check_addr};

/// `NvAPI_I2CWriteEx` QueryInterface id.
pub(in crate::os) const ID_I2C_WRITE_EX: u32 = 0x283a_c65a;
/// `NvAPI_I2CReadEx` QueryInterface id.
pub(in crate::os) const ID_I2C_READ_EX: u32 = 0x4d7b_0709;

/// GPU I2C port the board partners' lighting controllers sit on.
pub(in crate::os) const GPU_PORT: u8 = 1;
/// `i2c_speed` value meaning "use the default" (the older speed field).
const I2C_SPEED_DEFAULT: u32 = 0xFFFF;
/// `NVAPI_I2C_SPEED_DEFAULT`.
const I2C_SPEED_KHZ_DEFAULT: u32 = 0;
/// Longest transfer Orlum issues (one Blackwell packet is 64 bytes).
const MAX_TRANSFER: usize = 256;

/// `NV_I2C_INFO_V3` for 64-bit Windows.
#[repr(C)]
pub(in crate::os) struct NvI2cInfoV3 {
    pub version: u32,
    pub display_mask: u32,
    pub is_ddc_port: u8,
    pub i2c_dev_address: u8,
    pub i2c_reg_address: *mut u8,
    pub reg_addr_size: u32,
    pub data: *mut u8,
    pub size: u32,
    pub i2c_speed: u32,
    /// `NV_I2C_SPEED` (4-byte enum).
    pub i2c_speed_khz: u32,
    pub port_id: u8,
    pub is_port_id_set: u32,
}

/// `NV_STRUCT_VERSION(NV_I2C_INFO_V3, 3)`.
pub(in crate::os) const NV_I2C_INFO_VER3: u32 = make_nvapi_version(size_of::<NvI2cInfoV3>(), 3);

#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<NvI2cInfoV3>() == 64);
    assert!(offset_of!(NvI2cInfoV3, display_mask) == 4);
    assert!(offset_of!(NvI2cInfoV3, is_ddc_port) == 8);
    assert!(offset_of!(NvI2cInfoV3, i2c_dev_address) == 9);
    assert!(offset_of!(NvI2cInfoV3, i2c_reg_address) == 16);
    assert!(offset_of!(NvI2cInfoV3, reg_addr_size) == 24);
    assert!(offset_of!(NvI2cInfoV3, data) == 32);
    assert!(offset_of!(NvI2cInfoV3, size) == 40);
    assert!(offset_of!(NvI2cInfoV3, i2c_speed) == 44);
    assert!(offset_of!(NvI2cInfoV3, i2c_speed_khz) == 48);
    assert!(offset_of!(NvI2cInfoV3, port_id) == 52);
    assert!(offset_of!(NvI2cInfoV3, is_port_id_set) == 56);
};

/// `NvAPI_I2CWriteEx` / `NvAPI_I2CReadEx`:
/// `NvAPI_Status (NvPhysicalGpuHandle, NV_I2C_INFO_V3 *, NvU32 *unknown)`.
pub(in crate::os) type FnI2cEx =
    unsafe extern "C" fn(NvPhysicalGpuHandle, *mut NvI2cInfoV3, *mut u32) -> NvStatus;

/// The request block for a raw transfer of `len` bytes at `data` to 7-bit address `addr` on
/// GPU port 1.
fn raw_info(addr: u8, data: *mut u8, len: usize) -> NvI2cInfoV3 {
    NvI2cInfoV3 {
        version: NV_I2C_INFO_VER3,
        display_mask: 0,
        is_ddc_port: 0,
        i2c_dev_address: addr << 1,
        i2c_reg_address: std::ptr::null_mut(),
        reg_addr_size: 0,
        data,
        size: len as u32,
        i2c_speed: I2C_SPEED_DEFAULT,
        i2c_speed_khz: I2C_SPEED_KHZ_DEFAULT,
        port_id: GPU_PORT,
        is_port_id_set: 1,
    }
}

impl NvApi {
    /// Whether the driver offers both I2C functions.
    pub(in crate::os) fn has_i2c(&self) -> bool {
        self.i2c_write.is_some() && self.i2c_read.is_some()
    }

    fn check_len(addr: u8, len: usize) -> Result<()> {
        check_addr(addr)?;
        if len == 0 || len > MAX_TRANSFER {
            return Err(Error::internal(format!(
                "NVAPI I2C transfer of {len} bytes refused (1..={MAX_TRANSFER})"
            )));
        }
        Ok(())
    }

    /// One raw I2C write on GPU port 1.
    fn i2c_write_raw(&self, gpu: GpuHandle, addr: u8, data: &[u8]) -> Result<()> {
        let f = self
            .i2c_write
            .ok_or_else(|| Error::unsupported("NvAPI_I2CWriteEx is missing"))?;
        Self::check_len(addr, data.len())?;
        // NVAPI takes a mutable data pointer; give it a private copy.
        let mut buf = data.to_vec();
        let mut info = raw_info(addr, buf.as_mut_ptr(), buf.len());
        let mut unknown: u32 = 0;
        let _g = self.lock();
        // SAFETY: `gpu` came from NvAPI_EnumPhysicalGPUs; `info` is a versioned
        // NV_I2C_INFO_V3 whose data pointer covers `size` bytes of `buf`, which outlives the
        // call; the register pointer is null with size 0; `unknown` is a valid out pointer.
        let rc = unsafe { f(gpu.0, &raw mut info, &raw mut unknown) };
        if rc != NVAPI_OK {
            return Err(nvapi_err("NvAPI_I2CWriteEx", rc).with_reason(orlum_core::reason::NACK));
        }
        Ok(())
    }

    /// One raw I2C read on GPU port 1 that fills `buf`.
    fn i2c_read_raw(&self, gpu: GpuHandle, addr: u8, buf: &mut [u8]) -> Result<()> {
        let f = self
            .i2c_read
            .ok_or_else(|| Error::unsupported("NvAPI_I2CReadEx is missing"))?;
        Self::check_len(addr, buf.len())?;
        let mut info = raw_info(addr, buf.as_mut_ptr(), buf.len());
        let mut unknown: u32 = 0;
        let _g = self.lock();
        // SAFETY: as for the write; the data pointer covers `buf.len()` writable bytes of the
        // caller's buffer, which outlives the call, and `size` says so.
        let rc = unsafe { f(gpu.0, &raw mut info, &raw mut unknown) };
        if rc != NVAPI_OK {
            return Err(nvapi_err("NvAPI_I2CReadEx", rc).with_reason(orlum_core::reason::NACK));
        }
        if info.size as usize != buf.len() {
            return Err(Error::device_io(format!(
                "NvAPI_I2CReadEx returned {} of {} bytes",
                info.size,
                buf.len()
            )));
        }
        Ok(())
    }
}

/// Port 1 of one NVIDIA GPU as an [`I2cBus`] (plain write and read only).
pub(in crate::os) struct NvapiI2c {
    api: Arc<NvApi>,
    gpu: GpuHandle,
    /// NVAPI enumeration index, for logs.
    gpu_index: usize,
}

impl NvapiI2c {
    pub(in crate::os) fn new(api: Arc<NvApi>, gpu: GpuHandle, gpu_index: usize) -> Self {
        Self {
            api,
            gpu,
            gpu_index,
        }
    }
}

impl I2cBus for NvapiI2c {
    fn label(&self) -> String {
        format!("NVAPI gpu{} port {GPU_PORT}", self.gpu_index)
    }

    fn i2c_write(&mut self, addr: u8, data: &[u8]) -> Result<()> {
        self.api.i2c_write_raw(self.gpu, addr, data)
    }

    fn i2c_read(&mut self, addr: u8, buf: &mut [u8]) -> Result<()> {
        self.api.i2c_read_raw(self.gpu, addr, buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i2c_info_layout_and_version() {
        assert_eq!(size_of::<NvI2cInfoV3>(), 64);
        assert_eq!(NV_I2C_INFO_VER3, 0x0003_0040);
        let offsets = [
            offset_of!(NvI2cInfoV3, version),
            offset_of!(NvI2cInfoV3, display_mask),
            offset_of!(NvI2cInfoV3, is_ddc_port),
            offset_of!(NvI2cInfoV3, i2c_dev_address),
            offset_of!(NvI2cInfoV3, i2c_reg_address),
            offset_of!(NvI2cInfoV3, reg_addr_size),
            offset_of!(NvI2cInfoV3, data),
            offset_of!(NvI2cInfoV3, size),
            offset_of!(NvI2cInfoV3, i2c_speed),
            offset_of!(NvI2cInfoV3, i2c_speed_khz),
            offset_of!(NvI2cInfoV3, port_id),
            offset_of!(NvI2cInfoV3, is_port_id_set),
        ];
        assert_eq!(offsets, [0, 4, 8, 9, 16, 24, 32, 40, 44, 48, 52, 56]);
    }

    #[test]
    fn raw_transfer_block() {
        let mut buf = [0u8; 64];
        let info = raw_info(0x75, buf.as_mut_ptr(), buf.len());
        assert_eq!(info.version, NV_I2C_INFO_VER3);
        assert_eq!(info.i2c_dev_address, 0xea); // 0x75 << 1
        assert_eq!(
            (info.is_ddc_port, info.port_id, info.is_port_id_set),
            (0, 1, 1)
        );
        assert!(info.i2c_reg_address.is_null());
        assert_eq!(info.reg_addr_size, 0);
        assert_eq!(info.size, 64);
        assert_eq!((info.i2c_speed, info.i2c_speed_khz), (0xFFFF, 0));
        assert_eq!(info.display_mask, 0);
        assert!(NvApi::check_len(0x75, 64).is_ok());
        assert!(NvApi::check_len(0x75, 0).is_err());
        assert!(NvApi::check_len(0x75, MAX_TRANSFER + 1).is_err());
        assert!(NvApi::check_len(0x7f, 4).is_err());
    }

    #[test]
    fn ids_match_the_notes() {
        assert_eq!(ID_I2C_WRITE_EX, 0x283A_C65A);
        assert_eq!(ID_I2C_READ_EX, 0x4D7B_0709);
    }
}
