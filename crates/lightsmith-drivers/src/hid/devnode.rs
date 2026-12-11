// SPDX-License-Identifier: GPL-3.0-or-later
//! CfgMgr32 devnode lookups used to merge HID interfaces and derive stable ids (design D2).

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Device_IDW, CM_Get_Device_Interface_PropertyW, CM_Get_Parent,
    CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CONFIGRET, CR_BUFFER_SMALL, CR_SUCCESS,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_ContainerId, DEVPKEY_Device_InstanceId, DEVPKEY_Device_LocationPaths,
    DEVPROPTYPE,
};
use windows::Win32::Foundation::DEVPROPKEY;
use windows::core::PCWSTR;

/// Devnode handle (`DEVINST`).
pub(crate) type DevInst = u32;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Two-call property read: size query, then fetch. `get` receives (buffer, size in/out).
fn read_property(mut get: impl FnMut(Option<*mut u8>, &mut u32) -> CONFIGRET) -> Option<Vec<u8>> {
    let mut size = 0u32;
    let ret = get(None, &mut size);
    if ret != CR_BUFFER_SMALL && ret != CR_SUCCESS {
        return None;
    }
    if size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    let ret = get(Some(buf.as_mut_ptr()), &mut size);
    if ret != CR_SUCCESS {
        return None;
    }
    buf.truncate(size as usize);
    Some(buf)
}

fn devnode_property(dn: DevInst, key: &DEVPROPKEY) -> Option<Vec<u8>> {
    let mut ty = DEVPROPTYPE::default();
    read_property(|buf, size| {
        // SAFETY: `key`, `ty` and `size` are valid for the call; `buf` is either None (size
        // query) or a writable buffer of exactly `*size` bytes owned by `read_property`.
        unsafe { CM_Get_DevNode_PropertyW(dn, key, &mut ty, buf, size, 0) }
    })
}

/// Decode a UTF-16LE byte buffer into strings split at NULs (REG_MULTI_SZ / single string).
fn utf16_strings(bytes: &[u8]) -> Vec<String> {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    units
        .split(|&u| u == 0)
        .filter(|s| !s.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// Device instance id of the devnode behind a HID interface path.
pub(crate) fn interface_instance_id(path: &str) -> Option<String> {
    let path_w = wide(path);
    let mut ty = DEVPROPTYPE::default();
    let bytes = read_property(|buf, size| {
        // SAFETY: `path_w` is a NUL-terminated UTF-16 string alive for the call; the other
        // pointers are valid locals and `buf` (if any) has `*size` writable bytes.
        unsafe {
            CM_Get_Device_Interface_PropertyW(
                PCWSTR(path_w.as_ptr()),
                &DEVPKEY_Device_InstanceId,
                &mut ty,
                buf,
                size,
                0,
            )
        }
    })?;
    utf16_strings(&bytes).into_iter().next()
}

/// Locate a present devnode by instance id.
pub(crate) fn locate(instance_id: &str) -> Option<DevInst> {
    let id_w = wide(instance_id);
    let mut dn: DevInst = 0;
    // SAFETY: `dn` is a valid out pointer and `id_w` a NUL-terminated UTF-16 string.
    let ret =
        unsafe { CM_Locate_DevNodeW(&mut dn, PCWSTR(id_w.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) };
    (ret == CR_SUCCESS).then_some(dn)
}

/// Root devnode of the device tree.
pub(crate) fn root() -> Option<DevInst> {
    let mut dn: DevInst = 0;
    // SAFETY: `dn` is a valid out pointer; a null id locates the root devnode.
    let ret = unsafe { CM_Locate_DevNodeW(&mut dn, PCWSTR::null(), CM_LOCATE_DEVNODE_NORMAL) };
    (ret == CR_SUCCESS).then_some(dn)
}

pub(crate) fn parent(dn: DevInst) -> Option<DevInst> {
    let mut p: DevInst = 0;
    // SAFETY: `p` is a valid out pointer.
    let ret = unsafe { CM_Get_Parent(&mut p, dn, 0) };
    (ret == CR_SUCCESS).then_some(p)
}

pub(crate) fn device_id(dn: DevInst) -> Option<String> {
    let mut buf = [0u16; 512];
    // SAFETY: `buf` is a writable UTF-16 buffer; the binding passes its length.
    let ret = unsafe { CM_Get_Device_IDW(dn, &mut buf, 0) };
    if ret != CR_SUCCESS {
        return None;
    }
    let len = buf.iter().position(|&u| u == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

/// Container id as a lowercase hyphenated GUID (no braces).
pub(crate) fn container_id(dn: DevInst) -> Option<String> {
    let b = devnode_property(dn, &DEVPKEY_Device_ContainerId)?;
    if b.len() != 16 {
        return None;
    }
    let d1 = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let d2 = u16::from_le_bytes([b[4], b[5]]);
    let d3 = u16::from_le_bytes([b[6], b[7]]);
    Some(format!(
        "{d1:08x}-{d2:04x}-{d3:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    ))
}

/// `DEVPKEY_Device_LocationPaths` (port chain strings).
pub(crate) fn location_paths(dn: DevInst) -> Vec<String> {
    devnode_property(dn, &DEVPKEY_Device_LocationPaths)
        .map(|b| utf16_strings(&b))
        .unwrap_or_default()
}

/// Physical device of a HID devnode: the first ancestor `USB\VID_…` node without an `&MI_`
/// segment; else (Bluetooth, I²C, …) the HID devnode's direct parent.
pub(crate) fn physical_device(hid_dn: DevInst) -> Option<(DevInst, String)> {
    let mut current = hid_dn;
    for _ in 0..8 {
        let Some(p) = parent(current) else { break };
        let Some(id) = device_id(p) else { break };
        let upper = id.to_ascii_uppercase();
        if upper.starts_with("USB\\VID_") && !upper.contains("&MI_") {
            return Some((p, id));
        }
        if upper.starts_with("USB\\ROOT_HUB")
            || upper.starts_with("PCI\\")
            || upper == "HTREE\\ROOT\\0"
        {
            break;
        }
        current = p;
    }
    let p = parent(hid_dn)?;
    Some((p, device_id(p)?))
}
