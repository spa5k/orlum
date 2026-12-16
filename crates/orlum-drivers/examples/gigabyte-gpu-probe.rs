// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Probe of Gigabyte graphics-card lighting (RGB Fusion 2 "Blackwell", I2C address `0x75` on
//! GPU port 1) through the system's `nvapi64.dll`. Lists every NVIDIA GPU with its PCI and
//! subsystem ids and what the experimental `gigabyte_gpu` driver would claim, then, on GPUs
//! whose subsystem vendor is Gigabyte (`1458`) only:
//!
//! - default (read-only): exactly one plain 4-byte I2C read at `0x75`. No write of any kind.
//! - `--handshake`: additionally sends one 64-byte write `10 01 00…` then reads 4 bytes (the
//!   published handshake; changes no lighting). Expected reply on NVIDIA cards: `01 01 01 xx`.
//!
//! No lighting packet and no save-to-flash packet is ever sent. The last lines list every
//! transfer that was made.
//!
//! ```pwsh
//! cargo run -p orlum-drivers --example gigabyte-gpu-probe
//! cargo run -p orlum-drivers --example gigabyte-gpu-probe -- --handshake
//! ```

#[cfg(all(windows, feature = "os-sensors"))]
fn main() {
    use orlum_drivers::gpu_i2c::gigabyte;

    let mut handshake = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--handshake" => handshake = true,
            "-h" | "--help" => {
                println!("usage: gigabyte-gpu-probe [--handshake]");
                println!(
                    "  default      one plain 4-byte I2C read at 0x75 per Gigabyte GPU (no write)"
                );
                println!(
                    "  --handshake  also sends one 64-byte write `10 01 00...` then reads 4 bytes; changes no lighting"
                );
                return;
            }
            other => {
                eprintln!("unknown argument '{other}' (try --help)");
                std::process::exit(2);
            }
        }
    }
    println!(
        "mode: {}",
        if handshake {
            "--handshake (one 4-byte read, one 64-byte handshake write, one 4-byte read per Gigabyte GPU)"
        } else {
            "read-only (one 4-byte read per Gigabyte GPU, no write)"
        }
    );

    let gpus = match orlum_drivers::os::gigabyte_probe(handshake) {
        Ok(gpus) => gpus,
        Err(e) => {
            println!("NVAPI unavailable: {e}");
            println!("sent: nothing");
            return;
        }
    };
    if gpus.is_empty() {
        println!("NVAPI reports no physical GPUs");
    }
    let mut transcript = Vec::new();
    for g in &gpus {
        println!(
            "GPU {}: {}",
            g.gpu,
            g.name.as_deref().unwrap_or("(no name)")
        );
        match g.pci {
            Some(p) => println!(
                "  PCI          {:04x}:{:04x}, subsystem {}",
                p.vendor,
                p.device,
                p.subsystem()
            ),
            None => println!("  PCI          (NvAPI_GPU_GetPCIIdentifiers failed)"),
        }
        match &g.card {
            Some(c) => println!(
                "  gigabyte_gpu would claim it: {} layout '{}' ({:?})",
                c.name.unwrap_or("unknown model"),
                c.layout.name(),
                c.source
            ),
            None => println!("  gigabyte_gpu would not claim it"),
        }
        if let Some(why) = &g.skipped {
            println!("  no I2C transfer: {why}");
        }
        match &g.read {
            Some(Ok(b)) => println!(
                "  read 0x75 (4 bytes): {}",
                orlum_core::hex::encode_spaced(b)
            ),
            Some(Err(e)) => println!("  read 0x75 failed: {e}"),
            None => {}
        }
        match &g.handshake {
            Some(Ok(b)) => println!(
                "  handshake reply: {} ({})",
                orlum_core::hex::encode_spaced(b),
                if gigabyte::reply_ok(b) {
                    "matches 01 01/02 01 xx"
                } else {
                    "does NOT match 01 01/02 01 xx"
                }
            ),
            Some(Err(e)) => println!("  handshake failed: {e}"),
            None => {}
        }
        for t in &g.sent {
            transcript.push(format!("GPU {} port 1: {t}", g.gpu));
        }
    }
    println!();
    if transcript.is_empty() {
        println!("sent: no I2C transfer was made");
    } else {
        println!("sent, in order (nothing else was written):");
        for t in transcript {
            println!("  {t}");
        }
    }
}

#[cfg(not(all(windows, feature = "os-sensors")))]
fn main() {
    eprintln!("NVAPI is Windows-only (and needs the os-sensors feature)");
}
