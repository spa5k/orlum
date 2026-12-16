// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

use std::mem::{offset_of, size_of};

use orlum_core::ErrorCode;
use windows::core::w;

use super::api::*;
use super::tables::*;
use super::*;

const P: usize = size_of::<usize>();

#[test]
fn result_and_line_values_match_the_header() {
    assert_eq!(ADLX_TERMINATED, 7);
    assert_eq!(ADLX_ORPHAN_OBJECTS, 11);
    assert_eq!(ADLX_NOT_SUPPORTED, 12);
    assert_eq!(ADLX_RESET_NEEDED, 18);
    assert!(succeeded(ADLX_ALREADY_INITIALIZED) && !succeeded(ADLX_FAIL));
    assert_eq!(
        [
            I2C_LINE_OEM,
            I2C_LINE_OD_CONTROL,
            I2C_LINE_OEM2,
            I2C_LINE_OEM6
        ],
        [1, 2, 3, 7]
    );
    assert_eq!(ADLX_VERSION_USED, 0x0001_0000_0005_001e);
}

#[test]
fn interface_objects_are_one_vtable_pointer() {
    assert_eq!(size_of::<IADLXSystem>(), P);
    assert_eq!(size_of::<IADLXGPU>(), P);
    assert_eq!(size_of::<IADLXGPUList>(), P);
    assert_eq!(size_of::<IADLXI2C>(), P);
    assert_eq!(size_of::<IADLXPerformanceMonitoringServices>(), P);
    assert_eq!(size_of::<IADLXGPUMetrics>(), P);
    assert_eq!(size_of::<AdlxBool>(), 1);
    assert_eq!(size_of::<AdlxLong>(), 4);
}

/// Slot positions and counts from the C vtables in the SDK headers (ISystem.h,
/// II2C.h, IPerformanceMonitoring.h).
#[test]
fn vtable_slots_match_the_header() {
    assert_eq!(size_of::<IADLXSystemVtbl>(), 12 * P);
    assert_eq!(offset_of!(IADLXSystemVtbl, get_gpus), P);
    assert_eq!(offset_of!(IADLXSystemVtbl, query_interface), 2 * P);
    assert_eq!(
        offset_of!(IADLXSystemVtbl, get_performance_monitoring_services),
        9 * P
    );
    assert_eq!(offset_of!(IADLXSystemVtbl, get_i2c), 11 * P);

    assert_eq!(size_of::<IADLXGPUVtbl>(), 19 * P);
    assert_eq!(offset_of!(IADLXGPUVtbl, release), P);
    assert_eq!(offset_of!(IADLXGPUVtbl, vendor_id), 3 * P);
    assert_eq!(offset_of!(IADLXGPUVtbl, name), 7 * P);
    assert_eq!(offset_of!(IADLXGPUVtbl, pnp_string), 9 * P);
    assert_eq!(offset_of!(IADLXGPUVtbl, bios_info), 13 * P);
    assert_eq!(offset_of!(IADLXGPUVtbl, device_id), 14 * P);
    assert_eq!(offset_of!(IADLXGPUVtbl, revision_id), 15 * P);
    assert_eq!(offset_of!(IADLXGPUVtbl, sub_system_id), 16 * P);
    assert_eq!(offset_of!(IADLXGPUVtbl, sub_system_vendor_id), 17 * P);
    assert_eq!(offset_of!(IADLXGPUVtbl, unique_id), 18 * P);

    assert_eq!(size_of::<IADLXGPUListVtbl>(), 13 * P);
    assert_eq!(offset_of!(IADLXGPUListVtbl, release), P);
    assert_eq!(offset_of!(IADLXGPUListVtbl, size), 3 * P);
    assert_eq!(offset_of!(IADLXGPUListVtbl, at_gpu_list), 11 * P);

    assert_eq!(size_of::<IADLXI2CVtbl>(), 8 * P);
    assert_eq!(offset_of!(IADLXI2CVtbl, release), P);
    assert_eq!(offset_of!(IADLXI2CVtbl, version), 3 * P);
    assert_eq!(offset_of!(IADLXI2CVtbl, is_supported), 4 * P);
    assert_eq!(offset_of!(IADLXI2CVtbl, read), 5 * P);
    assert_eq!(offset_of!(IADLXI2CVtbl, repeated_start_read), 6 * P);
    assert_eq!(offset_of!(IADLXI2CVtbl, write), 7 * P);

    assert_eq!(size_of::<IADLXPerformanceMonitoringServicesVtbl>(), 23 * P);
    assert_eq!(
        offset_of!(IADLXPerformanceMonitoringServicesVtbl, release),
        P
    );
    assert_eq!(
        offset_of!(
            IADLXPerformanceMonitoringServicesVtbl,
            get_current_gpu_metrics
        ),
        18 * P
    );

    assert_eq!(size_of::<IADLXGPUMetricsVtbl>(), 14 * P);
    assert_eq!(offset_of!(IADLXGPUMetricsVtbl, release), P);
    assert_eq!(offset_of!(IADLXGPUMetricsVtbl, gpu_usage), 4 * P);
    assert_eq!(offset_of!(IADLXGPUMetricsVtbl, gpu_temperature), 7 * P);
    assert_eq!(offset_of!(IADLXGPUMetricsVtbl, gpu_fan_speed), 11 * P);
}

#[test]
fn id_parsing() {
    assert_eq!(parse_hex16("0x1002"), Some(0x1002));
    assert_eq!(parse_hex16(" 7550 "), Some(0x7550));
    assert_eq!(parse_hex16("E4891DA2"), None);
    assert_eq!(parse_hex16(""), None);
    let pnp = r"PCI\VEN_1002&DEV_7550&SUBSYS_E4891DA2&REV_C0\6&ABCDEF&0&00000019";
    assert_eq!(
        ids_from_hardware_id(pnp),
        (Some(0x1002), Some(0x7550), Some(0x1da2), Some(0xe489))
    );
    assert_eq!(
        hardware_id(pnp),
        r"PCI\VEN_1002&DEV_7550&SUBSYS_E4891DA2&REV_C0"
    );
    // Getters win; the hardware id fills gaps; vendor and device are required.
    let merged = merge_ids(
        [Some(0x1002), Some(0x7550), None, None],
        ids_from_hardware_id(pnp),
    )
    .unwrap();
    assert_eq!(
        (merged.subsystem_vendor, merged.subsystem_device),
        (0x1da2, 0xe489)
    );
    assert!(merge_ids([None; 4], (None, Some(1), None, None)).is_none());
}

#[test]
fn line_parsing() {
    assert_eq!(parse_line("oem"), Some(I2C_LINE_OEM));
    assert_eq!(parse_line("1"), Some(I2C_LINE_OEM));
    assert_eq!(parse_line("7"), Some(I2C_LINE_OEM6));
    assert_eq!(parse_line("0"), None);
    assert_eq!(parse_line("8"), None);
}

#[test]
fn library_needs_the_setting_and_the_gate() {
    let enable = |names: &[&str]| DriverGate {
        enable: names.iter().map(|s| (*s).to_owned()).collect(),
        ..DriverGate::default()
    };
    // Default gate: nothing ADLX-based is allowed, so amdadlx64.dll is never loaded.
    assert!(!allowed(true, &DriverGate::default()));
    assert!(allowed(true, &enable(&["adlx"])));
    assert!(allowed(true, &enable(&["sapphire_nitro_glow"])));
    assert!(allowed(true, &DriverGate::allow_all()));
    assert!(!allowed(false, &DriverGate::allow_all()));
    let disabled = DriverGate {
        disable: ["adlx".to_owned()].into(),
        ..DriverGate::allow_all()
    };
    assert!(!allowed(true, &disabled));
}

#[test]
fn lighting_claim_honours_the_gate() {
    let nitro = PciIds {
        vendor: 0x1002,
        device: 0x744c,
        subsystem_vendor: 0x1da2,
        subsystem_device: 0xe471,
    };
    // Switched off: the driver is named but nothing is claimed (and no I2C call follows).
    assert_eq!(
        lighting_for(&nitro, &DriverGate::default())
            .unwrap_err()
            .name,
        "sapphire_nitro_glow"
    );
    let on = DriverGate {
        enable: ["sapphire_nitro_glow".to_owned()].into(),
        ..DriverGate::default()
    };
    let (d, m) = lighting_for(&nitro, &on).unwrap().unwrap();
    assert_eq!((d.name, m.address), ("sapphire_nitro_glow", 0x28));
    let plain = PciIds {
        subsystem_vendor: 0x1043,
        ..nitro
    };
    assert!(lighting_for(&plain, &on).unwrap().is_none());
}

/// A missing library is `unsupported`, never a panic.
#[test]
fn missing_library_is_unsupported() {
    let err = Adlx::load_named(w!("orlum-no-such-library.dll")).unwrap_err();
    assert_eq!(err.code(), ErrorCode::Unsupported);
}

/// A System32 library without the ADLX exports is rejected before anything is called.
#[test]
fn library_without_adlx_exports_is_unsupported() {
    let err = Adlx::load_named(w!("version.dll")).unwrap_err();
    assert_eq!(err.code(), ErrorCode::Unsupported);
}
