// SPDX-License-Identifier: GPL-3.0-or-later
//! Print every merged HID candidate as JSON (hardware inventory, design D13).
//!
//! `cargo run -p lightsmith-drivers --example hid-inventory`
//!
//! Reads enumeration metadata only; no device is opened for I/O. Output goes to stdout.

#[cfg(feature = "hid")]
fn main() {
    use lightsmith_drivers::hid::{self, LIGHTING_PAGE};

    let candidates = match hid::scan_candidates() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(e.exit_code());
        }
    };
    let mut out = String::from("[\n");
    for (n, c) in candidates.iter().enumerate() {
        let interfaces: Vec<String> = c
            .interfaces
            .iter()
            .map(|i| {
                format!(
                    "{{\"interface\": {}, \"usage_page\": \"0x{:04x}\", \"usage\": \"0x{:04x}\"}}",
                    i.interface_number, i.usage_page, i.usage
                )
            })
            .collect();
        out.push_str(&format!(
            concat!(
                "  {{\n",
                "    \"id\": {},\n",
                "    \"vid\": \"{:04x}\",\n",
                "    \"pid\": \"{:04x}\",\n",
                "    \"manufacturer\": {},\n",
                "    \"product\": {},\n",
                "    \"serial_present\": {},\n",
                "    \"lamparray\": {},\n",
                "    \"usage_page_0x59\": {},\n",
                "    \"location\": {},\n",
                "    \"interfaces\": [\n      {}\n    ]\n",
                "  }}{}\n"
            ),
            json_str(&c.id.to_string()),
            c.vid,
            c.pid,
            json_opt(c.manufacturer.as_deref()),
            json_opt(c.product.as_deref()),
            c.serial.is_some(),
            c.lamparray_interface().is_some(),
            c.interfaces_on_page(LIGHTING_PAGE).next().is_some(),
            json_str(&c.location),
            interfaces.join(",\n      "),
            if n + 1 == candidates.len() { "" } else { "," }
        ));
    }
    out.push_str("]\n");
    print!("{out}");
}

#[cfg(feature = "hid")]
fn json_opt(s: Option<&str>) -> String {
    s.map_or_else(|| "null".to_owned(), json_str)
}

#[cfg(feature = "hid")]
fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(not(feature = "hid"))]
fn main() {
    eprintln!("hid-inventory needs the `hid` feature");
    std::process::exit(8);
}
