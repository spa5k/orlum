// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! The IORegistry reads of the macOS HID bus (add-macos-app D9). Every IOKit call of the
//! crate lives here.
//!
//! Written from Apple's IOKit documentation (`IOKitLib.h`, `IOHIDKeys.h`). Nothing here opens
//! a device: properties are read from the registry entries only.

use core_foundation::base::{CFType, TCFType};
use core_foundation::data::CFData;
use core_foundation::number::CFNumber;
use core_foundation::string::CFString;
use io_kit_sys::keys::kIOServicePlane;
use io_kit_sys::types::{io_iterator_t, io_object_t};
use io_kit_sys::{
    IOIteratorNext, IOObjectRelease, IORegistryEntryCreateCFProperty,
    IORegistryEntryGetRegistryEntryID, IORegistryEntryIDMatching, IORegistryEntrySearchCFProperty,
    IOServiceGetMatchingService, IOServiceGetMatchingServices, IOServiceMatching,
    kIORegistryIterateParents, kIORegistryIterateRecursively,
};
use orlum_core::{Error, Result};

use super::enumerate_macos::{RegistryProps, ServiceKey};

/// `kIOMainPortDefault`: `MACH_PORT_NULL` selects the default main port.
const MAIN_PORT: u32 = 0;
/// `KERN_SUCCESS`.
const KERN_SUCCESS: i32 = 0;

/// An owned IOKit object reference, released on drop.
struct IoObject(io_object_t);

impl IoObject {
    /// Wrap a reference returned by IOKit; `None` for `IO_OBJECT_NULL`.
    fn new(raw: io_object_t) -> Option<Self> {
        (raw != 0).then_some(Self(raw))
    }
}

impl Drop for IoObject {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a non-null object reference this wrapper owns; it is released
        // exactly once, here.
        let _ = unsafe { IOObjectRelease(self.0) };
    }
}

/// The registry entry with id `entry_id` (the number in a `DevSrvsID:<id>` path).
fn service_by_id(entry_id: u64) -> Option<IoObject> {
    // SAFETY: plain call; returns a new matching dictionary or null.
    let matching = unsafe { IORegistryEntryIDMatching(entry_id) };
    if matching.is_null() {
        return None;
    }
    // SAFETY: `matching` is a valid dictionary; the call consumes our reference to it, so it
    // is not used again. The returned service (or 0) is owned by the caller.
    let raw = unsafe { IOServiceGetMatchingService(MAIN_PORT, matching.cast_const()) };
    IoObject::new(raw)
}

/// Property `key` of `entry` itself.
fn property(entry: &IoObject, key: &str) -> Option<CFType> {
    let key = CFString::new(key);
    // SAFETY: `entry.0` is a live registry entry and `key` a valid CFString for the call;
    // the result follows the create rule (owned, or null).
    let raw = unsafe {
        IORegistryEntryCreateCFProperty(entry.0, key.as_concrete_TypeRef(), std::ptr::null(), 0)
    };
    if raw.is_null() {
        return None;
    }
    // SAFETY: `raw` is a non-null CF object we own under the create rule.
    Some(unsafe { CFType::wrap_under_create_rule(raw) })
}

/// Property `key` of `entry`, else of its nearest ancestor in the IOService plane.
fn property_up(entry: &IoObject, key: &str) -> Option<CFType> {
    let key = CFString::new(key);
    // SAFETY: `entry.0` is a live registry entry, `kIOServicePlane` a static C string and
    // `key` a valid CFString; the result follows the create rule (owned, or null).
    let raw = unsafe {
        IORegistryEntrySearchCFProperty(
            entry.0,
            kIOServicePlane,
            key.as_concrete_TypeRef(),
            std::ptr::null(),
            kIORegistryIterateRecursively | kIORegistryIterateParents,
        )
    };
    if raw.is_null() {
        return None;
    }
    // SAFETY: `raw` is a non-null CF object we own under the create rule.
    Some(unsafe { CFType::wrap_under_create_rule(raw) })
}

fn as_u64(value: &CFType) -> Option<u64> {
    value
        .downcast::<CFNumber>()
        .and_then(|n| n.to_i64())
        .and_then(|n| u64::try_from(n).ok())
}

fn as_u16(value: &CFType) -> Option<u16> {
    as_u64(value).and_then(|n| u16::try_from(n).ok())
}

/// The location, transport and report descriptor of the HID service with id `entry_id`, or
/// `None` when it no longer exists.
pub(crate) fn registry_props(entry_id: u64) -> Option<RegistryProps> {
    let entry = service_by_id(entry_id)?;
    Some(RegistryProps {
        location_id: property_up(&entry, "LocationID")
            .as_ref()
            .and_then(as_u64)
            .and_then(|n| u32::try_from(n).ok()),
        transport: property(&entry, "Transport")
            .and_then(|v| v.downcast::<CFString>())
            .map(|s| s.to_string()),
        report_descriptor: property(&entry, "ReportDescriptor")
            .and_then(|v| v.downcast::<CFData>())
            .map(|d| d.bytes().to_vec()),
    })
}

/// Iterator over the services that an `IOServiceGetMatchingServices` call returned.
struct Services(IoObject);

impl Iterator for Services {
    type Item = IoObject;

    fn next(&mut self) -> Option<IoObject> {
        // SAFETY: `self.0` is a live iterator; each returned object is owned by the caller.
        IoObject::new(unsafe { IOIteratorNext(self.0.0) })
    }
}

/// Every `IOHIDDevice` service as `(path, vid, pid)`, read from the registry alone. Cheap
/// enough to call every two seconds (hotplug polling).
pub(crate) fn list_hid_services() -> Result<Vec<ServiceKey>> {
    // SAFETY: the class name is a NUL-terminated static string; returns a new dictionary
    // or null.
    let matching = unsafe { IOServiceMatching(c"IOHIDDevice".as_ptr()) };
    if matching.is_null() {
        return Err(Error::internal("IOServiceMatching(IOHIDDevice) failed"));
    }
    let mut iter: io_iterator_t = 0;
    // SAFETY: `matching` is a valid dictionary whose reference the call consumes; `iter` is a
    // valid out pointer.
    let ret =
        unsafe { IOServiceGetMatchingServices(MAIN_PORT, matching.cast_const(), &raw mut iter) };
    if ret != KERN_SUCCESS {
        return Err(Error::device_io(format!(
            "listing IOHIDDevice services failed (kern_return {ret:#x})"
        )));
    }
    let Some(iter) = IoObject::new(iter) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for service in Services(iter) {
        let mut id = 0u64;
        // SAFETY: `service.0` is a live registry entry and `id` a valid out pointer.
        if unsafe { IORegistryEntryGetRegistryEntryID(service.0, &raw mut id) } != KERN_SUCCESS {
            continue;
        }
        out.push(ServiceKey {
            path: format!("DevSrvsID:{id}"),
            vid: property(&service, "VendorID")
                .as_ref()
                .and_then(as_u16)
                .unwrap_or(0),
            pid: property(&service, "ProductID")
                .as_ref()
                .and_then(as_u16)
                .unwrap_or(0),
        });
    }
    Ok(out)
}
