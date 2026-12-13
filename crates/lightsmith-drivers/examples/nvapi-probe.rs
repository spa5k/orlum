// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Read-only probe of NVIDIA GPU lighting through the system's `nvapi64.dll`: enumerates the
//! physical GPUs and prints each one's name, PCI identifiers and bus, the `model` Lightsmith
//! would publish, the illumination devices and zones (with their current colours), and the
//! zones the experimental `nvapi_illum` driver would expose. Never calls a set function.
//!
//! ```pwsh
//! cargo run -p lightsmith-drivers --example nvapi-probe
//! ```

#[cfg(all(windows, feature = "os-sensors"))]
fn main() {
    let gpus = match lightsmith_drivers::os::nvapi_probe() {
        Ok(gpus) => gpus,
        Err(e) => {
            println!("NVAPI unavailable: {e}");
            return;
        }
    };
    if gpus.is_empty() {
        println!("NVAPI reports no physical GPUs");
    }
    for (i, g) in gpus.iter().enumerate() {
        println!("GPU {i}: {}", g.name.as_deref().unwrap_or("(no name)"));
        match g.pci_bus {
            Some(bus) => println!("  PCI bus      {bus}"),
            None => println!("  PCI bus      (unknown)"),
        }
        if let Some((device, subsystem, revision)) = g.pci_ids {
            println!(
                "  PCI ids      device {device:#010x} subsystem {subsystem:#010x} revision {revision:#x}"
            );
        }
        println!("  model        {}", g.model.as_deref().unwrap_or("(none)"));
        match &g.illum_devices {
            Ok(lines) if lines.is_empty() => println!("  illum devices: none"),
            Ok(lines) => {
                println!("  illum devices:");
                for l in lines {
                    println!("    {l}");
                }
            }
            Err(e) => println!("  illum devices: {e}"),
        }
        match &g.illum_zones {
            Ok(lines) if lines.is_empty() => println!("  illum zones: none"),
            Ok(lines) => {
                println!("  illum zones:");
                for l in lines {
                    println!("    {l}");
                }
            }
            Err(e) => println!("  illum zones: {e}"),
        }
        if g.exposed.is_empty() {
            println!("  Lightsmith would expose: no zones (sensors-only GPU device)");
        } else {
            println!("  Lightsmith would expose:");
            for z in &g.exposed {
                println!("    {z}");
            }
        }
    }
}

#[cfg(not(all(windows, feature = "os-sensors")))]
fn main() {
    eprintln!("NVAPI is Windows-only");
}
