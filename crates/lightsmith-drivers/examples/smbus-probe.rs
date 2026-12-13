// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Read-only SMBus probe through PawnIO: prints whether PawnIO and its SMBus modules are
//! installed, each bound SMBus host (PCI ids) and, per allow-listed address, the read-only
//! evidence the `smbus` bus scan uses (acknowledge, mirror / signature bytes, SPD type bytes).
//!
//! Every transaction goes through `ReadOnly` (writes are refused before the bus) and a
//! recorder; the probe prints "no writes were sent" only when the recording proves it. It
//! never opens a device, never selects an SPD page and never writes a register pointer.
//! Without PawnIO, its modules or Administrator rights it prints a hint and exits without
//! touching any hardware.
//!
//! ```pwsh
//! # elevated prompt; optional extra folders holding SmbusPIIX4.bin / SmbusI801.bin
//! cargo run -p lightsmith-drivers --example smbus-probe -- C:\path\to\pawnio-modules
//! ```

#[cfg(all(windows, feature = "smbus"))]
fn main() {
    use std::path::PathBuf;

    use lightsmith_drivers::i2c::{ReadOnly, Recorder};
    use lightsmith_drivers::smbus::pawnio::{self, PawnIoBackend};
    use lightsmith_drivers::smbus::probe::{MirrorEvidence, probe_host};
    use lightsmith_drivers::smbus::{Backend, PAWNIO_URL};

    let extra: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let st = pawnio::status(&extra);
    match &st.install_dir {
        Some(dir) => println!(
            "PawnIO: installed in {} (version {})",
            dir.display(),
            st.version.as_deref().unwrap_or("unknown")
        ),
        None => {
            println!(
                "PawnIO: not found. Install it from {PAWNIO_URL}; Lightsmith never installs it."
            );
            println!("Nothing was sent on any bus.");
            return;
        }
    }
    for d in &st.module_dirs {
        println!("module folder searched: {}", d.display());
    }
    if st.modules.is_empty() {
        println!(
            "PawnIO SMBus modules: none found. Copy {} (AMD) or {} (Intel) from the PawnIO.Modules release into one of the folders above.",
            pawnio::MODULE_PIIX4,
            pawnio::MODULE_I801
        );
        println!("Nothing was sent on any bus.");
        return;
    }
    for (name, path) in &st.modules {
        println!("module {name}: {}", path.display());
    }
    if !st.elevated {
        println!(
            "Not elevated: run this probe from an Administrator prompt. Nothing was sent on any bus."
        );
        return;
    }

    let hosts = match PawnIoBackend::new(extra).hosts() {
        Ok(h) => h,
        Err(e) => {
            println!("PawnIO could not be used: {e}");
            if let Some(hint) = e.hint() {
                println!("hint: {hint}");
            }
            println!("Nothing was sent on any bus.");
            return;
        }
    };
    if hosts.is_empty() {
        println!("No SMBus host on the allow-list was bound. Nothing was sent on any bus.");
        return;
    }

    let mirror = |label: &str, m: &MirrorEvidence| {
        println!(
            "  {label} 0x{:02x}: {} read {:02x?}{}",
            m.addr,
            if m.ack { "ack " } else { "nack" },
            m.read,
            if m.passed { " -> match" } else { "" }
        );
    };
    let mut total_writes = 0usize;
    let mut total_reads = 0usize;
    for host in &hosts {
        let i = host.info();
        println!(
            "host {} | subsystem {:04x}:{:04x}",
            i.label(),
            i.pci_subsys_vendor,
            i.pci_subsys_device
        );
        let mut bus = host.lock();
        let mut rec = Recorder::new(&mut **bus);
        let ev = probe_host(&mut ReadOnly(&mut rec), i, &|d| std::thread::sleep(d));
        total_reads += rec.ops().len();
        total_writes += rec.writes().len();
        for s in &ev.spd {
            println!(
                "  SPD slot {} 0x{:02x}: bytes {:02x?} -> {:?}",
                s.slot, s.addr, s.bytes, s.kind
            );
        }
        if ev.spd.is_empty() {
            println!("  SPD: no module answered at 0x50-0x57");
        }
        for m in &ev.corsair {
            mirror("Corsair signature", m);
        }
        for f in &ev.fury {
            println!(
                "  FURY slot {} 0x{:02x} ({}): {} words {:04x?}{}{}",
                f.slot,
                f.addr,
                if f.ddr5 { "DDR5" } else { "DDR4" },
                if f.ack { "ack " } else { "nack" },
                f.words,
                if f.signature {
                    " -> FURY signature"
                } else {
                    ""
                },
                f.model
                    .map(|m| format!(", model 0x{m:02x}"))
                    .unwrap_or_default()
            );
        }
        for m in &ev.ene_dram {
            mirror("ENE DRAM mirror", m);
        }
        for m in &ev.xtreem {
            mirror("Xtreem mirror", m);
        }
        for m in &ev.ene_mobo {
            mirror("ENE motherboard mirror", m);
        }
    }
    println!("{total_reads} transactions recorded.");
    if total_writes == 0 {
        println!("no writes were sent");
    } else {
        // Unreachable through ReadOnly; reported loudly should that ever change.
        println!("WARNING: {total_writes} write transactions were recorded");
        std::process::exit(1);
    }
}

#[cfg(not(all(windows, feature = "smbus")))]
fn main() {
    println!("The SMBus probe needs Windows and the `smbus` feature (PawnIO). Nothing was sent.");
}
