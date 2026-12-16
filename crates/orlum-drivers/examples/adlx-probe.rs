// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Read-only probe of AMD graphics cards through the system's `amdadlx64.dll`: prints whether
//! ADLX loaded and its version, each GPU's name and PCI ids, the `model` Orlum would
//! publish, whether the GPU's I2C interface is available, and the lighting driver whose
//! table lists the card. Nothing is sent on any I2C bus unless `--read` is given.
//!
//! Default mode makes only ADLX queries: `ADLXQueryVersion`/`ADLXQueryFullVersion`,
//! `ADLXInitialize`, `IADLXSystem::GetGPUs`, the `IADLXGPU` identity getters,
//! `IADLXSystem::GetI2C` + `IADLXI2C::Version`, and `IADLXI2C::IsSupported` for the documented
//! address of a card a lighting driver lists (a driver query; no bus transaction).
//!
//! ```pwsh
//! cargo run -p orlum-drivers --example adlx-probe
//! # One documented read-only identification at a documented address (here Nitro Glow V3):
//! cargo run -p orlum-drivers --example adlx-probe -- --read oem 0x28
//! ```
//!
//! `--read <line> <addr>` runs the matched driver's identification (one register read through
//! the read-only bus view) only on GPUs whose matched driver documents `<addr>` for that card.
//! It never writes. Exit code 0 also when ADLX is not available; 2 on bad arguments.

#[cfg(all(windows, feature = "os-sensors"))]
fn parse_args() -> orlum_core::Result<Option<(i32, u8)>> {
    use orlum_core::Error;

    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [] => Ok(None),
        [flag, line, addr] if flag == "--read" => {
            let line = orlum_drivers::os::adlx_parse_line(line).ok_or_else(|| {
                Error::usage(format!(
                    "unknown I2C line '{line}' (use 1-7, oem, od, oem2-oem6)"
                ))
            })?;
            let a = addr.trim_start_matches("0x").trim_start_matches("0X");
            let addr = u8::from_str_radix(a, 16)
                .map_err(|_| Error::usage(format!("'{addr}' is not a hex 7-bit address")))?;
            orlum_drivers::i2c::check_addr(addr)?;
            Ok(Some((line, addr)))
        }
        _ => Err(Error::usage("usage: adlx-probe [--read <line> <addr>]")),
    }
}

#[cfg(all(windows, feature = "os-sensors"))]
fn main() {
    use orlum_drivers::os::{adlx_line_name, adlx_probe};

    let read = match parse_args() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let report = match adlx_probe(read) {
        Ok(r) => r,
        Err(e) => {
            println!("ADLX not available ({e})");
            println!("Sent on I2C: nothing.");
            return;
        }
    };
    println!(
        "ADLX loaded: version {} (full {})",
        report.version.as_deref().unwrap_or("(unknown)"),
        report.full_version.map_or_else(
            || "unknown".to_owned(),
            |v| format!(
                "{}.{}.{}.{}",
                v >> 48,
                (v >> 32) & 0xffff,
                (v >> 16) & 0xffff,
                v & 0xffff
            )
        )
    );
    if report.gpus.is_empty() {
        println!("ADLX reports no GPUs");
    }
    let mut sent = Vec::new();
    for g in &report.gpus {
        println!(
            "GPU {}: {}",
            g.index,
            g.name.as_deref().unwrap_or("(no name)")
        );
        match g.pci {
            Some((v, d, sv, sd)) => {
                println!("  PCI ids      {v:04x}:{d:04x} subsystem {sv:04x}:{sd:04x}");
            }
            None => println!("  PCI ids      (unknown)"),
        }
        if let Some(h) = &g.hardware_id {
            println!("  hardware id  {h}");
        }
        if let Some(u) = g.unique_id {
            println!("  unique id    {u}");
        }
        if let Some(v) = &g.vbios_version {
            println!("  VBIOS        {v}");
        }
        println!("  model        {}", g.model.as_deref().unwrap_or("(none)"));
        match &g.i2c {
            Ok((major, minor)) => {
                println!("  I2C          supported (IADLXI2C version {major}.{minor})");
            }
            Err(e) => println!("  I2C          not available: {e}"),
        }
        match &g.lighting {
            Some((driver, board, addr, supported)) => {
                println!("  lighting     {driver}: {board}, address 0x{addr:02x}");
                match supported {
                    Ok(s) => println!("  IsSupported  line OEM, 0x{addr:02x}: {s}"),
                    Err(e) => println!("  IsSupported  line OEM, 0x{addr:02x}: query failed: {e}"),
                }
            }
            None => println!("  lighting     no driver lists this card"),
        }
        if let Some(r) = &g.read {
            println!("  read         {} identification:", r.driver);
            for op in &r.sent {
                println!("    sent {op:?}");
            }
            match &r.result {
                Ok(()) => println!("    controller answered"),
                Err(e) => println!("    no answer: {e}"),
            }
            sent.extend(r.sent.iter().map(|op| format!("GPU {}: {op:?}", g.index)));
        }
    }
    if let (Some((line, addr)), true) = (read, sent.is_empty()) {
        println!(
            "No GPU has a driver that documents address 0x{addr:02x}; nothing was read on line {}.",
            adlx_line_name(line)
        );
    }
    if sent.is_empty() {
        println!("Sent on I2C: nothing (only ADLX queries were made).");
    } else {
        println!("Sent on I2C (reads only, no writes):");
        for s in &sent {
            println!("  {s}");
        }
    }
}

#[cfg(not(all(windows, feature = "os-sensors")))]
fn main() {
    println!("ADLX not available (Windows only)");
}
