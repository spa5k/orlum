// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Read-only probe of the MSI Mystic Light controller (`0db0:0076`), openspec change
//! add-msi-mysticlight-driver task 1.2.
//!
//! `cargo run -p lightsmith-drivers --example mystic-probe`
//!
//! Opens only the vendor lighting collection and issues GET_FEATURE requests and a report
//! descriptor read. It never sends a feature or output report. It finally runs the
//! driver's (read-only) open path and prints the resulting device model. Output: stdout.

#[cfg(all(windows, feature = "hid"))]
fn main() {
    use lightsmith_drivers::hid::descriptor::{ReportDescriptor, ReportKind};
    use lightsmith_drivers::hid::{self, msi_mysticlight as ml};
    use lightsmith_drivers::transport::Transport;
    use lightsmith_drivers::{Candidate, Detector};
    use ml::protocol::{self, SetupReport, Variant};

    let board = ml::board_name();
    println!(
        "board (HKLM\\HARDWARE\\DESCRIPTION\\System\\BIOS\\BaseBoardProduct): {}",
        board.as_deref().unwrap_or("<unavailable>")
    );
    if let Some(ref b) = board {
        let key = ml::config_key(b);
        println!("config key: {key}");
        match ml::board_config(&key) {
            Some(cfg) => println!("board config: {:?}", cfg.zones),
            None => println!("board config: <not in the 761 table>"),
        }
    }

    let candidates = match hid::scan_candidates() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(e.exit_code());
        }
    };
    let Some(cand) = candidates
        .iter()
        .find(|c| c.vid == ml::VID && c.pid == ml::PID)
    else {
        println!("no {:04x}:{:04x} device present", ml::VID, ml::PID);
        return;
    };
    println!(
        "device: {:04x}:{:04x} {:?} {:?}, interfaces {}",
        cand.vid,
        cand.pid,
        cand.manufacturer,
        cand.product,
        cand.interfaces
            .iter()
            .map(|i| format!(
                "{}:{:04x}/{:04x}",
                i.interface_number, i.usage_page, i.usage
            ))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let Some(iface) = ml::vendor_interface(cand) else {
        println!("no vendor lighting collection");
        return;
    };
    println!(
        "vendor collection: {}:{:04x}/{:04x}",
        iface.interface_number, iface.usage_page, iface.usage
    );

    let mut t =
        match lightsmith_drivers::hid::transport::open_interface(&iface.path, "Mystic Light probe")
        {
            Ok(t) => t,
            Err(e) => {
                println!("open failed: {e}");
                return;
            }
        };

    match t.report_descriptor() {
        Ok(d) => {
            let desc = ReportDescriptor::parse(&d);
            println!("\nreport descriptor ({} bytes):", d.len());
            for r in &desc.reports {
                let total = r.byte_len() + 1;
                let kind = match r.kind {
                    ReportKind::Input => "input",
                    ReportKind::Output => "output",
                    ReportKind::Feature => "feature",
                };
                println!("  {kind:<7} id 0x{:02x}: {total} bytes incl. id", r.id);
            }
            println!(
                "variant (from descriptor): {}",
                Variant::from_descriptor(&desc).name()
            );
        }
        Err(e) => println!("report descriptor: {e}"),
    }

    // Upstream's first probe: GET feature 0x52 into a 200-byte buffer (read only).
    let mut legacy = vec![0u8; 200];
    legacy[0] = protocol::LEGACY_REPORT_ID;
    match t.get_feature_report(&mut legacy) {
        Ok(n) => println!("\nGET 0x52 (upstream length probe): {n} bytes"),
        Err(e) => println!("\nGET 0x52 (upstream length probe): {e}"),
    }

    let mut buf = vec![0u8; protocol::SETUP_LEN];
    buf[0] = protocol::SETUP_REPORT_ID;
    match t.get_feature_report(&mut buf) {
        Ok(n) => {
            buf.truncate(n);
            println!("GET 0x50 (setup report): {n} bytes");
            hexdump(&buf);
            match SetupReport::parse(&buf) {
                Ok(r) => {
                    println!(
                        "parse -> serialize byte-identical: {}",
                        r.serialize() == buf
                    );
                    for line in r.describe() {
                        println!("  {line}");
                    }
                }
                Err(e) => println!("not a 761 setup report: {e}"),
            }
        }
        Err(e) => println!("GET 0x50 (setup report): {e}"),
    }
    drop(t);

    println!("\ndriver open (read-only path):");
    match ml::DETECTOR.open(&Candidate::Hid(cand.clone())) {
        Ok(dev) => {
            let info = dev.info();
            println!(
                "  name: {}  kind: {}  vendor: {}",
                info.name, info.kind, info.vendor
            );
            for z in &info.zones {
                println!(
                    "  zone {:<8} {} {} LEDs, resizable {:?}",
                    z.name(),
                    z.shape(),
                    z.leds().len(),
                    z.resizable()
                );
            }
            let modes: Vec<&str> = info.modes.iter().map(|m| m.name.as_str()).collect();
            println!("  modes: {modes:?}");
            println!("  caps: {:?}", info.caps);
            println!("  min frame interval: {:?}", info.min_frame_interval);
        }
        Err(e) => println!(
            "  open error: {e} (reason {:?}, hint {:?})",
            e.reason(),
            e.hint()
        ),
    }
}

#[cfg(all(windows, feature = "hid"))]
fn hexdump(bytes: &[u8]) {
    for (n, chunk) in bytes.chunks(16).enumerate() {
        let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02x}")).collect();
        println!("  {:04x}: {}", n * 16, hex.join(" "));
    }
}

#[cfg(not(all(windows, feature = "hid")))]
fn main() {
    eprintln!("mystic-probe needs Windows and the `hid` feature");
}
