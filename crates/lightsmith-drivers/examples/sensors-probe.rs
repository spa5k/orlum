// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Read-only probe of the `os` bus: opens "This PC" and every NVIDIA GPU (through the system's
//! `nvml.dll`) and prints one reading of each property. Never writes anything.
//!
//! ```pwsh
//! cargo run -p lightsmith-drivers --example sensors-probe
//! ```

#[cfg(all(windows, feature = "os-sensors"))]
fn main() {
    use lightsmith_drivers::os::{OsBus, OsConfig};
    use lightsmith_drivers::{Bus, detect};

    let bus = OsBus::new(OsConfig::default());
    // Give the processor-load delta something to measure.
    let mut report = detect(&[&bus as &dyn Bus]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    for f in &report.failures {
        println!("failed: {} ({})", f.candidate, f.error);
    }
    for dev in &mut report.devices {
        let info = dev.info().clone();
        println!(
            "{} | {} | kind {} | firmware {:?}",
            info.id, info.name, info.kind, info.firmware_version
        );
        let ids: Vec<&str> = info.properties.iter().map(|p| p.id.as_str()).collect();
        match dev.read_properties(&ids) {
            Ok(values) => {
                for (id, v) in values {
                    let spec = info.property(&id).expect("published property");
                    println!("  {id:<18} {}", spec.display(&v));
                }
            }
            Err(e) => println!("  read failed: {e}"),
        }
        let _ = dev.close();
    }
}

#[cfg(not(all(windows, feature = "os-sensors")))]
fn main() {
    eprintln!("the os bus is Windows-only");
}
