// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Read-only SMBus probe through PawnIO: prints whether PawnIO and its SMBus modules are
//! installed (with each module's SHA-256 and whether it is a verified build), each bound
//! SMBus host (PCI ids, Intel SPD write protection) and the read-only evidence the `smbus`
//! bus scan uses.
//!
//! Two stages:
//!
//! - `--spd-only` (stage 1): reads SPD bytes 0-2 at `0x50`-`0x57` of every host and prints
//!   the memory generation per host and for the whole machine. Nothing else is read.
//! - default (stage 2): stage 1, then the controller families that generation allows
//!   (acknowledge, mirror / signature bytes, Kingston FURY registers). It refuses to run when
//!   stage 1 leaves the generation undetermined, unless `--force-ddr4` or `--force-ddr5` is
//!   given; a force flag that contradicts the SPD evidence is refused.
//!
//! The probe holds each host only through its read-only view: every write is refused before
//! the bus, and a recorder proves it. On AMD hosts every transfer selects PIIX4 port 0 (a
//! chipset register, not an SMBus write) and puts the previous value back; the probe prints
//! those values and every restore result. Without PawnIO, a verified module or Administrator
//! rights it prints a hint and exits without touching any hardware.
//!
//! ```pwsh
//! # elevated prompt; optional extra folders holding SmbusPIIX4.bin / SmbusI801.bin
//! cargo run -p lightsmith-drivers --example smbus-probe -- --spd-only C:\path\to\pawnio-modules
//! cargo run -p lightsmith-drivers --example smbus-probe -- C:\path\to\pawnio-modules
//! ```
//!
//! Flags: `--spd-only`, `--force-ddr4`, `--force-ddr5`, `--piix4-aux-port` (also bind the AMD
//! auxiliary port; off by default). Every other argument is a module folder.

#[cfg(all(windows, feature = "smbus"))]
fn main() {
    use std::path::PathBuf;

    use lightsmith_drivers::i2c::Recorder;
    use lightsmith_drivers::smbus::guard::MemoryGeneration;
    use lightsmith_drivers::smbus::pawnio::{self, PawnIoBackend};
    use lightsmith_drivers::smbus::probe::{
        FuryEvidence, MirrorEvidence, SpdSlot, machine_generation, probe_host, probe_spd,
    };
    use lightsmith_drivers::smbus::{Backend, PAWNIO_URL};

    let mut spd_only = false;
    let mut force = None;
    let mut aux = false;
    let mut extra: Vec<PathBuf> = Vec::new();
    for a in std::env::args_os().skip(1) {
        match a.to_str() {
            Some("--spd-only") => spd_only = true,
            Some("--force-ddr4") => force = Some(MemoryGeneration::Ddr4),
            Some("--force-ddr5") => force = Some(MemoryGeneration::Ddr5),
            Some("--piix4-aux-port") => aux = true,
            Some(s) if s.starts_with("--") => {
                println!("unknown flag {s}. Nothing was sent on any bus.");
                std::process::exit(2);
            }
            _ => extra.push(PathBuf::from(a)),
        }
    }

    let st = pawnio::status(&extra);
    match &st.install_dir {
        Some(dir) => println!(
            "PawnIO: installed in {} (registered version {})",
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
    for m in &st.modules {
        let hash = match &m.sha256 {
            Ok(h) => h.clone(),
            Err(e) => format!("unreadable ({e})"),
        };
        let verdict = match m.known {
            Some(k) => format!("verified build, PawnIO.Modules {}", k.release),
            None => "NOT a verified build: it will not be loaded".to_owned(),
        };
        println!("module {}: {}", m.name, m.path.display());
        println!("  SHA-256 {hash} ({verdict})");
    }
    if !st.elevated {
        println!(
            "Not elevated: run this probe from an Administrator prompt. Nothing was sent on any bus."
        );
        return;
    }

    let backend = PawnIoBackend::new(extra, aux);
    let hosts = match backend.hosts() {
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
    if let Some(v) = backend.loaded_version() {
        println!("PawnIOLib pawnio_version: 0x{v:08x}");
    }
    if hosts.is_empty() {
        println!("No SMBus host on the allow-list was bound. Nothing was sent on any bus.");
        return;
    }
    if !aux {
        println!("AMD auxiliary port (PIIX4 port 1): not bound (pass --piix4-aux-port to bind it)");
    }

    let pause = |d: std::time::Duration| std::thread::sleep(d);
    let mut total_ops = 0usize;
    let mut total_writes = 0usize;

    // Stage 1: SPD type bytes of every host.
    println!("== stage 1: SPD bytes 0-2 at 0x50-0x57 (read-only, no paging)");
    let mut spd: Vec<Vec<SpdSlot>> = Vec::new();
    for host in &hosts {
        let i = host.info();
        println!(
            "host {} | subsystem {:04x}:{:04x}{}",
            i.label(),
            i.pci_subsys_vendor,
            i.pci_subsys_device,
            match i.write_protection {
                Some(true) => " | SPD write protection: on",
                Some(false) => " | SPD write protection: OFF",
                None => "",
            }
        );
        let mut guard = host.read_only();
        let mut ro = guard.bus();
        let mut rec = Recorder::new(&mut ro);
        let slots = probe_spd(&mut rec, &pause);
        total_ops += rec.ops().len();
        total_writes += rec.writes().len();
        for s in &slots {
            println!(
                "  SPD slot {} 0x{:02x}: bytes {:02x?} -> {:?}",
                s.slot, s.addr, s.bytes, s.kind
            );
        }
        if slots.is_empty() {
            println!("  SPD: no module answered at 0x50-0x57");
        }
        println!(
            "  memory generation of this host: {}",
            machine_generation(&slots)
        );
        spd.push(slots);
    }
    let evidence = machine_generation(spd.iter().flatten());
    println!("memory generation of the machine (all hosts): {evidence}");

    let generation = if spd_only {
        None
    } else {
        match (evidence, force) {
            (MemoryGeneration::Undetermined, None) => {
                println!(
                    "Stage 2 refused: the SPD evidence leaves the memory generation undetermined. Re-run with --force-ddr4 or --force-ddr5 only if you know it."
                );
                None
            }
            (MemoryGeneration::Undetermined, Some(f)) => {
                println!("stage 2 forced as {f} (SPD evidence undetermined)");
                Some(f)
            }
            (e, Some(f)) if e != f => {
                println!(
                    "Stage 2 refused: --force-{} contradicts the SPD evidence ({e}).",
                    f.to_string().to_lowercase()
                );
                None
            }
            (e, _) => Some(e),
        }
    };

    if let Some(generation) = generation {
        println!("== stage 2: controller families for {generation} (read-only)");
        let mirror = |label: &str, m: &MirrorEvidence| {
            println!(
                "  {label} 0x{:02x}: {} read {:02x?}{}",
                m.addr,
                if m.ack { "ack " } else { "nack" },
                m.read,
                if m.passed { " -> match" } else { "" }
            );
        };
        let fury = |f: &FuryEvidence| {
            println!(
                "  FURY slot {} 0x{:02x} ({}): {}",
                f.slot,
                f.addr,
                if f.ddr5 { "DDR5" } else { "DDR4" },
                if f.ack { "ack" } else { "nack" }
            );
            if !f.ack {
                return;
            }
            println!("    registers 1-4: {:04x?}", f.words);
            println!(
                "    registers 1-4 again (~50 ms later): {:04x?}",
                f.words_again
            );
            let word = |w: Option<u16>| w.map_or_else(|| "nack".to_owned(), |w| format!("{w:04x}"));
            println!("    register 0x06: {}", word(f.model_word));
            for (reg, w) in &f.registers {
                println!("    register 0x{reg:02x}: {}", word(*w));
            }
            println!(
                "    signature visible without begin: {}",
                if f.signature { "yes" } else { "no" }
            );
        };
        for (host, slots) in hosts.iter().zip(&spd) {
            println!("host {}", host.info().label());
            let mut guard = host.read_only();
            let mut ro = guard.bus();
            let mut rec = Recorder::new(&mut ro);
            let ev = probe_host(&mut rec, host.info(), slots, generation, &pause);
            total_ops += rec.ops().len();
            total_writes += rec.writes().len();
            for m in &ev.corsair {
                mirror("Corsair signature", m);
            }
            for f in &ev.fury {
                fury(f);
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
    }

    println!("== summary");
    println!("{total_ops} SMBus transactions recorded.");
    for host in &hosts {
        let Some(audit) = host.port_audit() else {
            continue;
        };
        let a = audit.snapshot();
        if a.selects == 0 && a.select_failures == 0 {
            continue;
        }
        println!(
            "host {}: PIIX4 port selected {} times ({} failed); port found selected before: {:?}; restores of a previous port: {} ok, {} failed{}",
            host.info().label(),
            a.selects,
            a.select_failures,
            a.previous,
            a.restores,
            a.restore_failures.len(),
            if a.restore_failures.is_empty() {
                String::new()
            } else {
                format!(" ({})", a.restore_failures.join("; "))
            }
        );
        if a.previous.iter().all(|p| *p == 0) {
            println!("  the port-select register already held port 0: it was never changed");
        }
    }
    if total_writes == 0 {
        println!(
            "no SMBus writes were sent (port selection is a chipset register, reported above)"
        );
    } else {
        // Unreachable through the read-only view; reported loudly should that ever change.
        println!("WARNING: {total_writes} write transactions were recorded");
        std::process::exit(1);
    }
}

#[cfg(not(all(windows, feature = "smbus")))]
fn main() {
    println!("The SMBus probe needs Windows and the `smbus` feature (PawnIO). Nothing was sent.");
}
