// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Pack engine tests: validation rules, the renderer on synthetic packs, the embedded packs
//! and their examples, the pack device on `RecordingTransport`, detectors and user packs.

use std::time::Duration;

use orlum_core::{DeviceId, ErrorCode, ModeSettings, ParamValue, Rgb};

use super::device::{DeviceMeta, PackHidDevice, device_info};
use super::render::{self, Layout};
use super::*;
use crate::test_util::{Shared, candidate};
use crate::transport::{RecordingTransport, TransportOp};
use crate::{Device, Frame};

const HEAD: &str = r#"
schema = 1
id = "test_pack"
name = "Test"
vendor = "Acme"
status = "verified"
notes = "docs/protocols/test.md"
"#;

/// A pack with one strip device: zone A (40 LEDs, resizable, ch 1) and zone B (3, ch 2).
fn zone_pack(direct: &str) -> String {
    format!(
        r#"{HEAD}
[params]
cmd = 0x51

[[device]]
name = "Strip"
kind = "led_strip"
vid = 0x1234
pid = 0x0001
interface = {{ usage_page = 0xff00 }}
zones = [
  {{ name = "A", leds = 40, resizable = [1, 40], params = {{ ch = 1 }} }},
  {{ name = "B", leds = 3, params = {{ ch = 2 }} }},
]
{direct}
"#
    )
}

const ZONE_DIRECT: &str = r#"
[direct]
scope = "zone"
chunk = 20
commit_scope = "zone"

[[direct.init]]
len = 4
data = [0x01, "cmd", "total"]

[[direct.packet]]
len = 70
data = [0x02, "ch", "start", "count", "chunk", "chunks", "last", "zone", "zone_leds", "colors:20"]

[[direct.commit]]
len = 4
data = [0x03, "ch", "last"]

[[direct.release]]
len = 2
data = [0x04, "cmd"]
"#;

fn load(text: &str) -> Pack {
    match parse("test.toml", text, false) {
        Ok(p) => p,
        Err(e) => panic!("pack should load: {e}"),
    }
}

fn reject(text: &str) -> PackProblem {
    match parse("test.toml", text, false) {
        Ok(_) => panic!("pack should be rejected"),
        Err(e) => e,
    }
}

fn leak(p: Pack) -> &'static Pack {
    Box::leak(Box::new(p))
}

fn rgb(n: u8) -> Rgb {
    Rgb::new(n, n.wrapping_add(1), n.wrapping_add(2))
}

// ---------------------------------------------------------------------------------------
// Validation rules
// ---------------------------------------------------------------------------------------

#[test]
fn synthetic_pack_loads() {
    let p = load(&zone_pack(ZONE_DIRECT));
    assert_eq!(p.id, "test_pack");
    assert_eq!(p.stability(), Stability::Verified);
    assert_eq!(p.min_frame_interval, Duration::from_millis(33));
    let dev = &p.devices[0];
    assert_eq!(dev.vendor, "Acme");
    assert_eq!(dev.zones[0].params.get("ch"), Some(&1));
    assert_eq!(dev.zones[0].params.get("cmd"), Some(&0x51));
}

#[test]
fn unknown_keys_are_rejected() {
    let e = reject(&format!("{}\nfrobnicate = 1\n", zone_pack(ZONE_DIRECT)));
    assert!(e.message.contains("frobnicate"), "{e}");
    let e = reject(&zone_pack(
        &ZONE_DIRECT.replace("chunk = 20", "chunk = 20\nchunky = 1"),
    ));
    assert!(e.message.contains("chunky"), "{e}");
}

#[test]
fn header_rules() {
    let base = zone_pack(ZONE_DIRECT);
    let e = reject(&base.replace("schema = 1", "schema = 2"));
    assert_eq!(e.field.as_deref(), Some("schema"));
    let e = reject(&base.replace("id = \"test_pack\"", "id = \"Test-Pack\""));
    assert_eq!(e.field.as_deref(), Some("id"));
    let long = format!("id = \"{}\"", "a".repeat(41));
    let e = reject(&base.replace("id = \"test_pack\"", &long));
    assert_eq!(e.field.as_deref(), Some("id"));
    let e = reject(&base.replace("status = \"verified\"", "status = \"stable\""));
    assert!(e.message.contains("stable"), "{e}");
    let e = reject(&base.replace("notes = \"docs/protocols/test.md\"", "notes = \" \""));
    assert_eq!(e.field.as_deref(), Some("notes"));
    let e = reject(&base.replace(
        "status = \"verified\"",
        "status = \"verified\"\nmin_frame_interval_ms = 5",
    ));
    assert_eq!(e.field.as_deref(), Some("min_frame_interval_ms"));
    let e = reject(&base.replace(
        "status = \"verified\"",
        "status = \"verified\"\nkeepalive_ms = 20",
    ));
    assert_eq!(e.field.as_deref(), Some("keepalive_ms"));
}

#[test]
fn param_rules() {
    let base = zone_pack(ZONE_DIRECT);
    let e = reject(&base.replace("cmd = 0x51", "cmd = 70000"));
    assert_eq!(e.field.as_deref(), Some("params.cmd"));
    let e = reject(&base.replace("cmd = 0x51", "cmd = 0x51\nstart = 1"));
    assert_eq!(e.field.as_deref(), Some("params.start"));
    let e = reject(&base.replace("cmd = 0x51", "cmd = 0x51\nBad = 1"));
    assert_eq!(e.field.as_deref(), Some("params.Bad"));
}

#[test]
fn zone_rules() {
    let base = zone_pack(ZONE_DIRECT);
    let e = reject(&base.replace("name = \"B\", leds = 3", "name = \"B\", leds = 0"));
    assert_eq!(e.field.as_deref(), Some("device[0].zones[1].leds"));
    let e = reject(&base.replace("name = \"B\", leds = 3", "name = \"B\", leds = 2049"));
    assert_eq!(e.field.as_deref(), Some("device[0].zones[1].leds"));
    let e = reject(&base.replace(
        "name = \"B\", leds = 3",
        "name = \"B\", rows = 64, cols = 33",
    ));
    assert_eq!(e.field.as_deref(), Some("device[0].zones[1].rows"));
    let e = reject(&base.replace("name = \"B\", leds = 3", "name = \"A\", leds = 3"));
    assert_eq!(e.field.as_deref(), Some("device[0].zones[1]"));
    let e = reject(&base.replace("resizable = [1, 40]", "resizable = [1, 30]"));
    assert_eq!(e.field.as_deref(), Some("device[0].zones[0].resizable"));
    let e = reject(&base.replace(
        "name = \"B\", leds = 3",
        "name = \"B\", rows = 1, cols = 3, resizable = [1, 3]",
    ));
    assert_eq!(e.field.as_deref(), Some("device[0].zones[1].resizable"));
    let e = reject(&base.replace("name = \"B\", leds = 3", "name = \"B\", leds = 3, rows = 1"));
    assert_eq!(e.field.as_deref(), Some("device[0].zones[1]"));
}

#[test]
fn device_rules() {
    let base = zone_pack(ZONE_DIRECT);
    let twice = base.replace(
        "[direct]",
        r#"[[device]]
name = "Again"
kind = "led_strip"
vid = 0x1234
pid = 0x0001
interface = { usage_page = 0xff00 }
zones = [{ name = "A", leds = 1, params = { ch = 1 } }]

[direct]"#,
    );
    let e = reject(&twice);
    assert_eq!(e.field.as_deref(), Some("device[1]"));
    // A different interface filter makes it a different entry.
    load(&twice.replace(
        "name = \"Again\"\nkind = \"led_strip\"\nvid = 0x1234\npid = 0x0001\ninterface = { usage_page = 0xff00 }",
        "name = \"Again\"\nkind = \"led_strip\"\nvid = 0x1234\npid = 0x0001\ninterface = { usage_page = 0xff01 }",
    ));
    let e = reject(&base.replace("kind = \"led_strip\"", "kind = \"toaster\""));
    assert!(e.message.contains("toaster"), "{e}");
    let e = reject(&base.replace("vid = 0x1234", "vid = 0x12345"));
    assert!(e.field.is_none(), "serde range error: {e}");
}

#[test]
fn a_pack_needs_something_to_do() {
    let e = reject(&zone_pack(""));
    assert_eq!(e.field.as_deref(), Some("direct"));
}

#[test]
fn template_rules() {
    // Spec scenario "Bad template": colors:30 (90 bytes) in a 64-byte packet.
    let text = zone_pack(
        &ZONE_DIRECT
            .replace("len = 70", "len = 64")
            .replace("colors:20", "colors:30"),
    );
    let e = reject(&text);
    assert_eq!(e.field.as_deref(), Some("direct.packet[0].data[9]"));
    let err: Error = e.into();
    assert_eq!(err.code(), ErrorCode::InvalidParams);
    assert!(err.message().contains("direct.packet[0]"));

    // A chunk bigger than the colour token.
    let e = reject(&zone_pack(&ZONE_DIRECT.replace("colors:20", "colors:10")));
    assert!(
        e.field
            .as_deref()
            .is_some_and(|f| f.starts_with("direct.packet[0].data[9]")),
        "{e}"
    );
    // Bare `colors` sized by the largest chunk (20 LEDs = 60 bytes + 9 > 64).
    let e = reject(&zone_pack(
        &ZONE_DIRECT
            .replace("len = 70", "len = 64")
            .replace("colors:20", "colors"),
    ));
    assert!(
        e.field
            .as_deref()
            .is_some_and(|f| f.starts_with("direct.packet[0].data[9]")),
        "{e}"
    );
    // Length range.
    let e = reject(&zone_pack(&ZONE_DIRECT.replace("len = 70", "len = 4097")));
    assert_eq!(e.field.as_deref(), Some("direct.packet[0].len"));
    let e = reject(&zone_pack(&ZONE_DIRECT.replace("len = 2\n", "len = 0\n")));
    assert_eq!(e.field.as_deref(), Some("direct.release[0].len"));
    // Tokens that do not parse.
    let e = reject(&zone_pack(
        &ZONE_DIRECT.replace("\"total\"]", "\"total +\"]"),
    ));
    assert_eq!(e.field.as_deref(), Some("direct.init[0].data[2]"));
    let e = reject(&zone_pack(&ZONE_DIRECT.replace("[0x01, ", "[0x101, ")));
    assert_eq!(e.field.as_deref(), Some("direct.init[0].data[0]"));
    // Unknown variable.
    let e = reject(&zone_pack(&ZONE_DIRECT.replace("\"total\"]", "\"bogus\"]")));
    assert!(e.message.contains("bogus"), "{e}");
    // `ch` exists only per zone, so it is unknown in init.
    let e = reject(&zone_pack(&ZONE_DIRECT.replace("\"total\"]", "\"ch\"]")));
    assert!(
        e.field
            .as_deref()
            .is_some_and(|f| f.starts_with("direct.init[0]")),
        "{e}"
    );
    // Colour tokens outside direct.packet.
    let e = reject(&zone_pack(
        &ZONE_DIRECT.replace("[0x03, \"ch\", \"last\"]", "[0x03, \"colors:1\"]"),
    ));
    assert_eq!(e.field.as_deref(), Some("direct.commit[0].data[1]"));
    // Delay and `when`.
    let e = reject(&zone_pack(
        &ZONE_DIRECT.replace("len = 2\n", "len = 2\ndelay_ms = 101\n"),
    ));
    assert_eq!(e.field.as_deref(), Some("direct.release[0].delay_ms"));
    let e = reject(&zone_pack(
        &ZONE_DIRECT.replace("len = 2\n", "len = 2\nwhen = \"1 +\"\n"),
    ));
    assert_eq!(e.field.as_deref(), Some("direct.release[0].when"));
    // order
    let e = reject(&zone_pack(
        &ZONE_DIRECT.replace("chunk = 20", "chunk = 20\norder = \"rrb\""),
    ));
    assert_eq!(e.field.as_deref(), Some("direct.order"));
    // u16 at the very end.
    let e = reject(&zone_pack(
        &ZONE_DIRECT.replace("[0x04, \"cmd\"]", "[0x04, \"u16le(cmd)\"]"),
    ));
    assert_eq!(e.field.as_deref(), Some("direct.release[0].data[1]"));
}

#[test]
fn checksum_rules() {
    let with = |c: &str| {
        zone_pack(&ZONE_DIRECT.replace(
            "data = [0x01, \"cmd\", \"total\"]",
            &format!("data = [0x01, \"cmd\", \"total\"]\nchecksum = {c}"),
        ))
    };
    load(&with("{ algo = \"xor\", from = 0, to = 2, at = 3 }"));
    let e = reject(&with("{ algo = \"xor\", from = 0, to = 4, at = 3 }"));
    assert_eq!(e.field.as_deref(), Some("direct.init[0].checksum"));
    let e = reject(&with("{ algo = \"xor\", from = 2, to = 1, at = 3 }"));
    assert_eq!(e.field.as_deref(), Some("direct.init[0].checksum"));
    let e = reject(&with("{ algo = \"xor\", from = 0, to = 2, at = 4 }"));
    assert_eq!(e.field.as_deref(), Some("direct.init[0].checksum.at"));
    let e = reject(&with("{ algo = \"sum16_le\", from = 0, to = 1, at = 3 }"));
    assert_eq!(e.field.as_deref(), Some("direct.init[0].checksum.at"));
    let e = reject(&with("{ algo = \"xor\", from = 0, to = 3, at = 3 }"));
    assert_eq!(e.field.as_deref(), Some("direct.init[0].checksum.at"));
    let e = reject(&with("{ algo = \"crc8\", from = 0, to = 2, at = 3 }"));
    assert_eq!(e.field.as_deref(), Some("direct.init[0].checksum.poly"));
    let e = reject(&with(
        "{ algo = \"const_minus_sum8\", from = 0, to = 2, at = 3 }",
    ));
    assert_eq!(e.field.as_deref(), Some("direct.init[0].checksum.value"));
    let e = reject(&with("{ algo = \"md5\", from = 0, to = 2, at = 3 }"));
    assert!(e.message.contains("md5"), "{e}");
}

const MODE_PACK: &str = r##"
[[device]]
name = "Pad"
kind = "mousepad"
vid = 0x1234
pid = 0x0002
params = { dev = 7 }
zones = [{ name = "Pad", leds = 1 }]

[[mode]]
name = "Breathing"
colors = 2
speed = [1, 5]
brightness = [0, 100]
directions = ["left", "right"]

[[mode.packets]]
len = 12
data = [0x40, "dev", "c0.r", "c0.g", "c0.b", "c1.r", "c1.g", "c1.b", "speed", "brightness", "direction"]

[[mode.packets]]
len = 2
data = [0x41, 0x01]
when = "speed - 1"

[[example]]
what = "mode"
mode = "Breathing"
colors = ["#010203", "#0a0b0c"]
speed = 3
direction = "right"
expect = ["40 07 01 02 03 0a 0b 0c 03 64 01 00", "41 01"]

[[example]]
what = "mode"
mode = "Breathing"
colors = ["#010203", "#0a0b0c"]
speed = 1
expect = ["40 07 01 02 03 0a 0b 0c 01 64 ..", ]
"##;

#[test]
fn mode_rules_and_rendering() {
    let p = load(&format!("{HEAD}{MODE_PACK}"));
    assert!(p.direct.is_none());
    assert!(check_examples(&p).is_empty(), "{:?}", check_examples(&p));
    let e = reject(&format!(
        "{HEAD}{}",
        MODE_PACK.replace("\"c1.b\"", "\"c2.b\"")
    ));
    assert!(e.message.contains("c2.b"), "{e}");
    let e = reject(&format!(
        "{HEAD}{}",
        MODE_PACK.replace("speed = [1, 5]", "speed = [5, 1]")
    ));
    assert_eq!(e.field.as_deref(), Some("mode[0].speed"));
    let e = reject(&format!(
        "{HEAD}{}",
        MODE_PACK.replace(
            "directions = [\"left\", \"right\"]",
            "directions = [\"sideways\"]"
        )
    ));
    assert!(e.message.contains("sideways"), "{e}");
    let e = reject(&format!(
        "{HEAD}{}",
        MODE_PACK.replace("speed = 3\n", "speed = 9\n")
    ));
    assert_eq!(e.field.as_deref(), Some("example[0]"));
    let e = reject(&format!(
        "{HEAD}{}",
        MODE_PACK.replace("mode = \"Breathing\"\ncolors", "mode = \"Nope\"\ncolors")
    ));
    assert_eq!(e.field.as_deref(), Some("example[0].mode"));
    // An example that does not match is reported by check_examples, not by loading.
    let p = load(&format!(
        "{HEAD}{}",
        MODE_PACK.replace("\"41 01\"", "\"41 02\"")
    ));
    let problems = check_examples(&p);
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].field.as_deref(), Some("example[0]"));
    assert!(problems[0].message.contains("packet 1"), "{}", problems[0]);
}

const PROP_PACK: &str = r#"
[[device]]
name = "Headset"
kind = "headset"
vid = 0x1234
pid = 0x0003
zones = [{ name = "Logo", leds = 1 }]

[[property]]
id = "battery.level"
unit = "percent"
request = { len = 8, data = [0x05, 0x80] }
reply = { read = "input", len = 8, match = [[0, 0x05], [1, 0x80]], skip = 2 }
value = { offset = 2, min = 0, max = 100 }

[[property]]
id = "battery.charging"
type = "bool"
request = { len = 8, data = [0x05, 0x80] }
reply = { read = "input", len = 8, match = [[0, 0x05], [1, 0x80]], skip = 2 }
value = { offset = 3 }
true_values = [1]

[[property]]
id = "connection.type"
type = "enum"
reply = { read = "feature", len = 4, report_id = 0x09, match = [[0, 0x09]] }
value = { offset = 1, mask = 0x0f }
map = { "1" = "wired", "2" = "wireless" }
"#;

#[test]
fn property_rules() {
    let p = load(&format!("{HEAD}{PROP_PACK}"));
    assert_eq!(p.properties.len(), 3);
    let level = &p.properties[0].spec;
    assert_eq!(level.group, orlum_core::PropertyGroup::Battery);
    assert_eq!((level.min, level.max), (Some(0.0), Some(100.0)));
    assert!(level.volatile && !level.is_writable());
    let e = reject(&format!(
        "{HEAD}{}",
        PROP_PACK.replace("offset = 2,", "offset = 8,")
    ));
    assert_eq!(e.field.as_deref(), Some("property[0].value.offset"));
    let e = reject(&format!(
        "{HEAD}{}",
        PROP_PACK.replace(
            "[[0, 0x05], [1, 0x80]], skip = 2 }\nvalue = { offset = 2",
            "[[9, 0x05]], skip = 2 }\nvalue = { offset = 2"
        )
    ));
    assert_eq!(e.field.as_deref(), Some("property[0].reply.match[0]"));
    let e = reject(&format!(
        "{HEAD}{}",
        PROP_PACK.replace("id = \"connection.type\"", "id = \"battery.level\"")
    ));
    assert_eq!(e.field.as_deref(), Some("property[2].id"));
    let e = reject(&format!(
        "{HEAD}{}",
        PROP_PACK.replace("id = \"connection.type\"", "id = \"widget.type\"")
    ));
    assert_eq!(e.field.as_deref(), Some("property[2].group"));
    let e = reject(&format!(
        "{HEAD}{}",
        PROP_PACK.replace(
            "{ \"1\" = \"wired\", \"2\" = \"wireless\" }",
            "{ \"one\" = \"wired\" }"
        )
    ));
    assert_eq!(e.field.as_deref(), Some("property[2].map.one"));
    let e = reject(&format!("{HEAD}{}", PROP_PACK.replace("len = 8, data = [0x05, 0x80] }\nreply = { read = \"input\", len = 8, match = [[0, 0x05], [1, 0x80]], skip = 2 }\nvalue = { offset = 2", "len = 8, data = [0x05, \"colors:1\"] }\nreply = { read = \"input\", len = 8, match = [[0, 0x05], [1, 0x80]], skip = 2 }\nvalue = { offset = 2")));
    assert_eq!(e.field.as_deref(), Some("property[0].request.data[1]"));
}

// ---------------------------------------------------------------------------------------
// Renderer
// ---------------------------------------------------------------------------------------

fn frame_of(n: usize) -> Vec<Rgb> {
    (0..n).map(|i| rgb(i as u8)).collect()
}

#[test]
fn zone_scope_chunks_and_commits() {
    // Spec scenario "Chunked frame": a 40-LED zone with chunk = 20 is sent as two packets
    // (start 0 and 20), then the commit.
    let p = load(&zone_pack(ZONE_DIRECT));
    let direct = p.direct.as_ref().expect("direct");
    let dev = &p.devices[0];
    let layout = Layout::default_for(dev);
    let colors = frame_of(43);
    let init = render::render_init(direct, &layout).expect("init");
    assert_eq!(init.len(), 1);
    assert_eq!(init[0].bytes, [0x01, 0x51, 43, 0]);
    let packets = render::render_frame(direct, &layout, &colors, None).expect("frame");
    let heads: Vec<&[u8]> = packets
        .iter()
        .map(|p| &p.bytes[..p.bytes.len().min(9)])
        .collect();
    assert_eq!(
        heads,
        [
            &[0x02, 1, 0, 20, 0, 2, 0, 0, 40][..],
            &[0x02, 1, 20, 20, 1, 2, 0, 0, 40][..],
            &[0x03, 1, 0, 0][..],
            &[0x02, 2, 0, 3, 0, 1, 1, 1, 3][..],
            &[0x03, 2, 1, 0][..],
        ]
    );
    // Colour bytes, rgb order, zero-padded to 20 LEDs.
    assert_eq!(packets[1].bytes[9..12], [20, 21, 22]);
    assert_eq!(
        packets[3].bytes[9..18],
        [40, 41, 42, 41, 42, 43, 42, 43, 44]
    );
    assert!(packets[3].bytes[18..].iter().all(|b| *b == 0));
    assert_eq!(packets[0].bytes.len(), 70);
    // Only zone B.
    let only_b =
        render::render_frame(direct, &layout, &colors, Some(&[false, true])).expect("frame");
    assert_eq!(only_b.len(), 2);
    assert_eq!(only_b[0].bytes[..7], [0x02, 2, 0, 3, 0, 1, 1]);
    // Release.
    let release = render::render_release(direct, &layout).expect("release");
    assert_eq!(release[0].bytes, [0x04, 0x51]);
    // A resized zone: 25 LEDs -> chunks of 20 and 5.
    let small = Layout::new(dev, &[25, 3]);
    let packets = render::render_frame(direct, &small, &frame_of(28), None).expect("frame");
    assert_eq!(packets[1].bytes[..4], [0x02, 1, 20, 5]);
}

const ROW_PACK: &str = r#"
[[device]]
name = "Board"
kind = "keyboard"
vid = 0x1234
pid = 0x0004
zones = [{ name = "M", rows = 2, cols = 3 }, { name = "L", leds = 5 }]

[direct]
by_row = true
chunk = 4
order = "bgr"

[[direct.packet]]
len = 32
pad = 0xee
data = [0x10, "row", "start", "count", "zone", "last", "u16be(start * 100)", "reds:4", "colors:4"]
checksum = { algo = "sum8", from = 1, to = 30, at = 31 }

[[direct.commit]]
len = 4
data = [0x20, "chunks", "u16le(total)"]
when = "total - 11"
"#;

#[test]
fn device_scope_by_row_chunks() {
    let p = load(&format!("{HEAD}{ROW_PACK}"));
    let direct = p.direct.as_ref().expect("direct");
    let layout = Layout::default_for(&p.devices[0]);
    let colors = frame_of(11);
    let packets = render::render_frame(direct, &layout, &colors, None).expect("frame");
    // Two matrix rows, then the linear zone in chunks of 4 and 1. The commit is skipped:
    // `when = total - 11` is zero.
    assert_eq!(packets.len(), 4);
    let heads: Vec<&[u8]> = packets.iter().map(|p| &p.bytes[..6]).collect();
    assert_eq!(
        heads,
        [
            &[0x10, 0, 0, 3, 0, 0][..],
            &[0x10, 1, 3, 3, 0, 0][..],
            &[0x10, 0, 6, 4, 1, 0][..],
            &[0x10, 0, 10, 1, 1, 1][..],
        ]
    );
    let p1 = &packets[1].bytes;
    assert_eq!(p1[6..8], [0x01, 0x2c], "u16be(3 * 100)");
    assert_eq!(p1[8..12], [3, 4, 5, 0], "reds:4");
    assert_eq!(p1[12..21], [5, 4, 3, 6, 5, 4, 7, 6, 5], "bgr order");
    assert_eq!(p1[21..24], [0, 0, 0], "colors:4 zero padding");
    assert!(p1[24..31].iter().all(|b| *b == 0xee), "template padding");
    let sum = p1[1..=30].iter().fold(0u8, |a, b| a.wrapping_add(*b));
    assert_eq!(p1[31], sum);
    // With `when` true the per-frame commit follows the last chunk.
    let p = load(&format!(
        "{HEAD}{}",
        ROW_PACK.replace("total - 11", "total")
    ));
    let direct = p.direct.as_ref().expect("direct");
    let packets = render::render_frame(direct, &layout, &colors, None).expect("frame");
    assert_eq!(packets.len(), 5);
    assert_eq!(packets[4].bytes, [0x20, 4, 11, 0]);
}

#[test]
fn spec_checksum_scenario() {
    // Spec scenario "Checksum": xor from 2 to 87 at 88.
    let text = format!(
        "{HEAD}{}",
        r#"
[[device]]
name = "K"
kind = "keyboard"
vid = 0x1234
pid = 0x0005
zones = [{ name = "K", leds = 20 }]

[direct]
[[direct.packet]]
write = "feature"
len = 90
data = [0x00, 0x1f, 0x00, 0x00, 0x00, 0x47, 0x0f, 0x03, "colors"]
checksum = { algo = "xor", from = 2, to = 87, at = 88 }
"#
    );
    let p = load(&text);
    let direct = p.direct.as_ref().expect("direct");
    let layout = Layout::default_for(&p.devices[0]);
    let packets = render::render_frame(direct, &layout, &frame_of(20), None).expect("frame");
    let b = &packets[0].bytes;
    assert_eq!(packets[0].write, WriteKind::Feature);
    assert_eq!(b[88], b[2..=87].iter().fold(0, |a, x| a ^ x));
    assert_ne!(b[88], 0);
}

// ---------------------------------------------------------------------------------------
// Embedded packs
// ---------------------------------------------------------------------------------------

#[test]
fn direct_max_sum_scales_bright_colours() {
    let rgb = |r, g, b| orlum_core::Rgb { r, g, b };
    // At or under the limit: unchanged.
    assert_eq!(render::limit_sum(rgb(255, 0, 0), 460), rgb(255, 0, 0));
    assert_eq!(render::limit_sum(rgb(200, 200, 60), 460), rgb(200, 200, 60));
    // White at 460 is 153 per channel; the hue of a mixed colour is kept.
    assert_eq!(
        render::limit_sum(rgb(255, 255, 255), 460),
        rgb(153, 153, 153)
    );
    assert_eq!(render::limit_sum(rgb(255, 255, 0), 460), rgb(230, 230, 0));
    // The frame renderer applies it per LED.
    let text = zone_pack(ZONE_DIRECT).replace("[direct]\n", "[direct]\nmax_sum = 30\n");
    assert!(text.contains("max_sum"));
    let p = load(&text);
    let direct = p.direct.as_ref().expect("direct");
    let layout = Layout::default_for(&p.devices[0]);
    let packets = render::render_frame(direct, &layout, &frame_of(43), None).expect("frame");
    // LED 0 is (0, 1, 2): under the limit. LED 20 is (20, 21, 22): sum 63, scaled by 30/63.
    assert_eq!(packets[0].bytes[9..12], [0, 1, 2]);
    assert_eq!(packets[1].bytes[9..12], [9, 10, 10]);
    // Out of range.
    let bad = zone_pack(ZONE_DIRECT).replace("[direct]\n", "[direct]\nmax_sum = 765\n");
    let _ = reject(&bad);
}

/// A pack with one device whose zones are `zones`, and `direct` after it.
fn one_device(zones: &str, direct: &str) -> String {
    format!(
        r#"{HEAD}
[[device]]
name = "D"
kind = "keyboard"
vid = 0x1234
pid = 0x0010
zones = {zones}
{direct}
"#
    )
}

fn frame_bytes(p: &Pack, colors: &[Rgb]) -> Vec<Vec<u8>> {
    let direct = p.direct.as_ref().expect("direct");
    let layout = Layout::default_for(&p.devices[0]);
    render::render_frame(direct, &layout, colors, None)
        .expect("frame")
        .into_iter()
        .map(|p| p.bytes)
        .collect()
}

#[test]
fn rgb565_tokens() {
    // (R & 0xF8) << 8 | (G & 0xFC) << 3 | (B & 0xF8) >> 3, by hand:
    // ff 80 00 -> f800 | 0400 | 0000 = fc00; 12 34 56 -> 1000 | 01a0 | 000a = 11aa.
    assert_eq!(render::rgb565(Rgb::new(0xff, 0x80, 0x00)), 0xfc00);
    assert_eq!(render::rgb565(Rgb::new(0x12, 0x34, 0x56)), 0x11aa);
    let p = load(&one_device(
        r#"[{ name = "K", leds = 2 }]"#,
        r#"
[direct]
[[direct.packet]]
len = 12
pad = 0xee
data = [0x05, "rgb565le:3", "rgb565be"]
"#,
    ));
    let frame = [Rgb::new(0xff, 0x80, 0x00), Rgb::new(0x12, 0x34, 0x56)];
    assert_eq!(
        frame_bytes(&p, &frame),
        [vec![
            0x05, 0x00, 0xfc, 0xaa, 0x11, 0x00, 0x00, 0xfc, 0x00, 0x11, 0xaa, 0xee
        ]]
    );
    // A chunk larger than the token, a zero count, colour tokens outside direct.packet.
    let e = reject(&one_device(
        r#"[{ name = "K", leds = 4 }]"#,
        "[direct]\n[[direct.packet]]\nlen = 12\ndata = [0x05, \"rgb565le:3\"]\n",
    ));
    assert_eq!(
        e.field.as_deref(),
        Some("direct.packet[0].data[1] (device[0])")
    );
    let _ = reject(&one_device(
        r#"[{ name = "K", leds = 4 }]"#,
        "[direct]\n[[direct.packet]]\nlen = 12\ndata = [0x05, \"rgb565be:0\"]\n",
    ));
    let e = reject(&one_device(
        r#"[{ name = "K", leds = 4 }]"#,
        "[direct]\n[[direct.init]]\nlen = 12\ndata = [\"rgb565le\"]\n[[direct.packet]]\nlen = 12\ndata = [0x05, \"rgb565le\"]\n",
    ));
    assert_eq!(e.field.as_deref(), Some("direct.init[0].data[0]"));
}

const ENTRY_DIRECT: &str = r#"
[direct]
chunk = 3
entry = ["wire", "r", "g", "b", "slot << 4 | index"]
entry_pad = 0xff

[[direct.packet]]
len = 20
data = [0x01, "count", "entries:3"]
"#;

#[test]
fn entries_with_wire_ids_and_pad() {
    // Zone A has a wire table, zone B uses its LED index (scope "device": 2, 3).
    let p = load(&one_device(
        r#"[{ name = "A", leds = 2, wire = [7, 5] }, { name = "B", leds = 2 }]"#,
        ENTRY_DIRECT,
    ));
    let frame: Vec<Rgb> = (0..4).map(|i| Rgb::new(0x10 * i, 0x11, 0x12)).collect();
    assert_eq!(
        frame_bytes(&p, &frame),
        [
            vec![
                0x01, 3, //
                7, 0x00, 0x11, 0x12, 0x00, //
                5, 0x10, 0x11, 0x12, 0x11, //
                2, 0x20, 0x11, 0x12, 0x22, //
                0, 0, 0,
            ],
            vec![
                0x01, 1, //
                3, 0x30, 0x11, 0x12, 0x03, //
                0xff, 0xff, 0xff, 0xff, 0xff, //
                0xff, 0xff, 0xff, 0xff, 0xff, //
                0, 0, 0,
            ],
        ]
    );
    // An entry may carry the LED's own colours in direct.order, or RGB565.
    let p = load(&one_device(
        r#"[{ name = "A", leds = 1 }]"#,
        "[direct]\norder = \"bgr\"\nentry = [\"colors\", \"rgb565be\", 0xaa]\n[[direct.packet]]\nlen = 8\ndata = [\"entries\"]\n",
    ));
    assert_eq!(
        frame_bytes(&p, &[Rgb::new(0xff, 0x80, 0x00)]),
        [vec![0x00, 0x80, 0xff, 0xfc, 0x00, 0xaa, 0, 0]]
    );
    // Rules.
    let no_entry = ENTRY_DIRECT.replace(
        "entry = [\"wire\", \"r\", \"g\", \"b\", \"slot << 4 | index\"]\nentry_pad = 0xff\n",
        "",
    );
    let e = reject(&one_device(r#"[{ name = "A", leds = 2 }]"#, &no_entry));
    assert_eq!(e.field.as_deref(), Some("direct.entry"));
    let unused = ENTRY_DIRECT.replace("\"entries:3\"", "\"colors:3\"");
    let e = reject(&one_device(r#"[{ name = "A", leds = 2 }]"#, &unused));
    assert_eq!(e.field.as_deref(), Some("direct.entry"));
    let bad_token = ENTRY_DIRECT.replace("\"wire\", \"r\"", "\"colors:2\", \"r\"");
    let e = reject(&one_device(r#"[{ name = "A", leds = 2 }]"#, &bad_token));
    assert_eq!(e.field.as_deref(), Some("direct.entry[0]"));
    let unknown = ENTRY_DIRECT.replace("\"wire\", \"r\"", "\"nope\", \"r\"");
    let e = reject(&one_device(r#"[{ name = "A", leds = 2 }]"#, &unknown));
    assert_eq!(e.field.as_deref(), Some("direct.entry[0] (device[0])"));
    let too_small = ENTRY_DIRECT.replace("chunk = 3", "chunk = 4");
    let e = reject(&one_device(r#"[{ name = "A", leds = 4 }]"#, &too_small));
    assert_eq!(
        e.field.as_deref(),
        Some("direct.packet[0].data[2] (device[0])")
    );
    let too_long = ENTRY_DIRECT.replace("len = 20", "len = 16");
    let e = reject(&one_device(r#"[{ name = "A", leds = 2 }]"#, &too_long));
    assert_eq!(
        e.field.as_deref(),
        Some("direct.packet[0].data[2] (device[0])")
    );
    let e = reject(&format!(
        "{HEAD}\n[params]\nslot = 1\n{}",
        one_device(r#"[{ name = "A", leds = 2 }]"#, ENTRY_DIRECT).replace(HEAD, "")
    ));
    assert_eq!(e.field.as_deref(), Some("params.slot"));
}

#[test]
fn wire_tables_place_leds_in_a_wire_frame() {
    // 2 x 3 matrix on a 2 x 5 wire grid: row r, column c at r * 5 + c; slots 3, 4 and 8
    // stay black. The chunks cut the 9-slot wire frame (slot 8 is the last one listed).
    let p = load(&one_device(
        r#"[{ name = "M", rows = 2, cols = 3, wire = ["0..=2", 5, 6, 7] }]"#,
        "[direct]\nchunk = 5\n[[direct.packet]]\nlen = 18\ndata = [0x02, \"start\", \"count\", \"colors:5\"]\n",
    ));
    let frame: Vec<Rgb> = (1..=6).map(|i| Rgb::new(i, i, i)).collect();
    let packets = frame_bytes(&p, &frame);
    assert_eq!(
        packets,
        [
            vec![0x02, 0, 5, 1, 1, 1, 2, 2, 2, 3, 3, 3, 0, 0, 0, 0, 0, 0],
            vec![0x02, 5, 3, 4, 4, 4, 5, 5, 5, 6, 6, 6, 0, 0, 0, 0, 0, 0],
        ]
    );
    // Rules: length, duplicates, ranges, resizable zones, by_row, device scope coverage,
    // a pack without [direct].
    let direct = "[direct]\n[[direct.packet]]\nlen = 40\ndata = [0x02, \"colors\"]\n";
    let cases = [
        (
            r#"[{ name = "A", leds = 3, wire = [0, 1] }]"#,
            "device[0].zones[0].wire",
        ),
        (
            r#"[{ name = "A", leds = 3, wire = [0, 1, 1] }]"#,
            "device[0].zones[0].wire",
        ),
        (
            r#"[{ name = "A", leds = 3, wire = ["2..=0", 4, 5] }]"#,
            "device[0].zones[0].wire[0]",
        ),
        (
            r#"[{ name = "A", leds = 3, wire = ["0..2", 4] }]"#,
            "device[0].zones[0].wire[0]",
        ),
        (
            r#"[{ name = "A", leds = 1, wire = [4096] }]"#,
            "device[0].zones[0].wire[0]",
        ),
        (
            r#"[{ name = "A", leds = 3, resizable = [1, 3], wire = [0, 1, 2] }]"#,
            "device[0].zones[0].wire",
        ),
        (
            r#"[{ name = "A", leds = 1, wire = [4] }, { name = "B", leds = 1 }]"#,
            "device[0].zones",
        ),
        (
            r#"[{ name = "A", leds = 1, wire = [4] }, { name = "B", leds = 1, wire = [4] }]"#,
            "device[0].zones[1].wire",
        ),
    ];
    for (zones, field) in cases {
        let e = reject(&one_device(zones, direct));
        assert_eq!(e.field.as_deref(), Some(field), "{zones}");
    }
    let e = reject(&one_device(
        r#"[{ name = "M", rows = 1, cols = 2, wire = [0, 3] }]"#,
        &direct.replace("[direct]\n", "[direct]\nby_row = true\n"),
    ));
    assert_eq!(e.field.as_deref(), Some("device[0].zones"));
    let e = reject(&one_device(
        r#"[{ name = "A", leds = 2, wire = [0, 3] }]"#,
        "[[mode]]\nname = \"On\"\npackets = [{ len = 2, data = [1] }]\n",
    ));
    assert_eq!(e.field.as_deref(), Some("device[0].zones"));
    // Zone scope: each zone has its own wire frame.
    let p = load(&one_device(
        r#"[{ name = "A", leds = 1, wire = [2] }, { name = "B", leds = 2 }]"#,
        "[direct]\nscope = \"zone\"\n[[direct.packet]]\nlen = 12\ndata = [0x03, \"zone\", \"count\", \"colors:3\"]\n",
    ));
    let frame = [Rgb::new(9, 9, 9), Rgb::new(1, 2, 3), Rgb::new(4, 5, 6)];
    assert_eq!(
        frame_bytes(&p, &frame),
        [
            vec![0x03, 0, 3, 0, 0, 0, 0, 0, 0, 9, 9, 9],
            vec![0x03, 1, 2, 1, 2, 3, 4, 5, 6, 0, 0, 0],
        ]
    );
}

const FIRST_DIRECT: &str = r#"
[direct]
chunk = 10
first_chunk = 4

[[direct.first_packet]]
len = 16
data = [0x10, "start", "count", "chunk", "colors:4"]

[[direct.packet]]
len = 34
data = [0x11, "start", "count", "chunk", "colors:10"]
"#;

#[test]
fn first_chunk_and_first_packet() {
    let p = load(&one_device(r#"[{ name = "A", leds = 25 }]"#, FIRST_DIRECT));
    let packets = frame_bytes(&p, &frame_of(25));
    let heads: Vec<&[u8]> = packets.iter().map(|b| &b[..4]).collect();
    assert_eq!(
        heads,
        [
            &[0x10, 0, 4, 0][..],
            &[0x11, 4, 10, 1][..],
            &[0x11, 14, 10, 2][..],
            &[0x11, 24, 1, 3][..]
        ]
    );
    assert_eq!(packets[0].len(), 16);
    assert_eq!(packets[0][4..7], [0, 1, 2]);
    assert_eq!(packets[1][4..7], [4, 5, 6]);
    // Without first_packet, `packet` sends every chunk and must hold the larger size.
    let p = load(&one_device(
        r#"[{ name = "A", leds = 12 }]"#,
        "[direct]\nchunk = 5\nfirst_chunk = 2\n[[direct.packet]]\nlen = 20\ndata = [0x12, \"count\", \"colors:5\"]\n",
    ));
    let counts: Vec<u8> = frame_bytes(&p, &frame_of(12))
        .iter()
        .map(|b| b[1])
        .collect();
    assert_eq!(counts, [2, 5, 5]);
    // first_packet is checked against the first chunk, packet against the rest.
    let e = reject(&one_device(
        r#"[{ name = "A", leds = 25 }]"#,
        &FIRST_DIRECT.replace("first_chunk = 4", "first_chunk = 5"),
    ));
    assert_eq!(
        e.field.as_deref(),
        Some("direct.first_packet[0].data[4] (device[0])")
    );
    let e = reject(&one_device(
        r#"[{ name = "A", leds = 25 }]"#,
        &FIRST_DIRECT.replace("chunk = 10\n", "chunk = 11\n"),
    ));
    assert_eq!(
        e.field.as_deref(),
        Some("direct.packet[0].data[4] (device[0])")
    );
    for (from, to) in [
        ("first_chunk = 4", "first_chunk = 0"),
        ("first_chunk = 4", "first_chunk = 4\nby_row = true"),
    ] {
        let e = reject(&one_device(
            r#"[{ name = "A", leds = 25 }]"#,
            &FIRST_DIRECT.replace(from, to),
        ));
        assert_eq!(e.field.as_deref(), Some("direct.first_chunk"), "{to}");
    }
}

#[test]
fn color_bytes_windows() {
    // Seven LEDs = 21 colour bytes in grb order, split 4 + 10 + the rest (zero-padded).
    let p = load(&one_device(
        r#"[{ name = "A", leds = 7 }]"#,
        r#"
[direct]
order = "grb"
[[direct.packet]]
len = 5
data = [0x20, "color_bytes:0:4"]
[[direct.packet]]
len = 11
data = [0x21, "color_bytes:4:10"]
[[direct.packet]]
len = 11
data = [0x22, "color_bytes:14:10"]
"#,
    ));
    let packets = frame_bytes(&p, &frame_of(7));
    // LED i is (i, i + 1, i + 2), sent as g r b: 1 0 2 | 2 1 3 | 3 2 4 | ...
    assert_eq!(
        packets,
        [
            vec![0x20, 1, 0, 2, 2],
            vec![0x21, 1, 3, 3, 2, 4, 4, 3, 5, 5, 4],
            vec![0x22, 6, 6, 5, 7, 7, 6, 8, 0, 0, 0],
        ]
    );
    let t = |s: &str| Token::parse(&schema::TokenDef::Text(s.to_owned()));
    for bad in [
        "color_bytes:1",
        "color_bytes:0:0",
        "color_bytes:65536:1",
        "color_bytes:0:4097",
    ] {
        assert!(t(bad).is_err(), "{bad}");
    }
    assert_eq!(t("color_bytes:3:60").map(|t| t.width(0)).ok(), Some(60));
}

#[test]
fn every_embedded_pack_validates_and_its_examples_match() {
    assert!(
        !embedded_sources().is_empty(),
        "build.rs embedded no packs from assets/protocols"
    );
    let mut ids = BTreeSet::new();
    for (path, text) in embedded_sources() {
        let pack = match parse(path, text, false) {
            Ok(p) => p,
            Err(e) => panic!("{e}"),
        };
        assert!(ids.insert(pack.id.clone()), "duplicate pack id {}", pack.id);
        // Packs that send lighting packets need golden vectors; property-only packs are
        // covered by their own device tests.
        let lights = pack.direct.is_some() || !pack.modes.is_empty();
        assert!(
            !lights || !pack.examples.is_empty(),
            "{path} has no examples"
        );
        let problems = check_examples(&pack);
        assert!(problems.is_empty(), "{path}: {problems:#?}");
        assert!(
            path.ends_with(&format!("/{}.toml", pack.id)),
            "{path}: the file is named after the pack id"
        );
    }
    assert_eq!(embedded().len(), embedded_sources().len());
}

// ---------------------------------------------------------------------------------------
// Pack device
// ---------------------------------------------------------------------------------------

fn meta() -> DeviceMeta {
    DeviceMeta {
        id: DeviceId::new("hid", 0x1234, 0x0001, "test").expect("id"),
        location: "HID: test".to_owned(),
        serial: None,
    }
}

fn writes(ops: &[TransportOp]) -> Vec<Vec<u8>> {
    ops.iter()
        .filter_map(|op| match op {
            TransportOp::Write(b) | TransportOp::SendFeatureReport(b) => Some(b.clone()),
            _ => None,
        })
        .collect()
}

type Handle = Arc<Mutex<RecordingTransport>>;

fn open(pack: &'static Pack, reads: Vec<Vec<u8>>) -> (PackHidDevice, Handle) {
    let handle: Handle = Arc::new(Mutex::new(RecordingTransport::with_reads(reads)));
    let dev =
        PackHidDevice::new(pack, 0, meta(), Box::new(Shared(handle.clone()))).expect("device");
    (dev, handle)
}

fn take(h: &Handle) -> Vec<TransportOp> {
    h.lock().expect("lock").take_ops()
}

#[test]
fn device_info_from_pack() {
    let pack = leak(load(&zone_pack(ZONE_DIRECT)));
    let (dev, h) = open(pack, Vec::new());
    let info = dev.info();
    assert_eq!(info.name, "Strip");
    assert_eq!(info.vendor, "Acme");
    assert_eq!(info.kind, DeviceKind::LedStrip);
    assert_eq!(info.led_count(), 43);
    assert_eq!(info.zones[0].resizable(), Some(1..=40));
    assert!(info.caps.direct && info.caps.resizable_zones && !info.caps.save_to_flash);
    assert_eq!(info.modes[0].name, "Direct");
    assert!(take(&h).is_empty(), "opening sends nothing");
}

#[test]
fn frame_sequence_and_skip_unchanged() {
    let pack = leak(load(&zone_pack(ZONE_DIRECT)));
    let (mut dev, h) = open(pack, Vec::new());
    let mut colors = frame_of(43);
    dev.write_frame(Frame::Rgb(&colors)).expect("frame");
    let sent = writes(&take(&h));
    assert_eq!(
        sent.len(),
        6,
        "init + zone A (2 + commit) + zone B (1 + commit)"
    );
    assert_eq!(sent[0], [0x01, 0x51, 43, 0]);
    // Same frame: nothing.
    dev.write_frame(Frame::Rgb(&colors)).expect("frame");
    assert!(take(&h).is_empty());
    // Only zone B changed: its packet and commit, no init.
    colors[41] = Rgb::WHITE;
    dev.write_frame(Frame::Rgb(&colors)).expect("frame");
    let sent = writes(&take(&h));
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0][..3], [0x02, 2, 0]);
    assert_eq!(sent[1], [0x03, 2, 1, 0]);
    // Selecting Direct again resends the whole frame (without init).
    dev.set_mode(0, &ModeSettings::default()).expect("direct");
    dev.write_frame(Frame::Rgb(&colors)).expect("frame");
    assert_eq!(writes(&take(&h)).len(), 5);
    // Resize zone A to 25: chunks of 20 and 5.
    dev.resize_zone("A", 25).expect("resize");
    let colors = frame_of(28);
    dev.write_frame(Frame::Rgb(&colors)).expect("frame");
    let sent = writes(&take(&h));
    assert_eq!(sent[1][..4], [0x02, 1, 20, 5]);
    // Wrong length and save-to-flash fail without sending.
    assert!(dev.write_frame(Frame::Rgb(&frame_of(5))).is_err());
    let err = dev.save_to_flash().expect_err("unsupported");
    assert_eq!(err.code(), ErrorCode::Unsupported);
    assert!(take(&h).is_empty());
    // Release on close, once.
    dev.close().expect("close");
    assert_eq!(writes(&take(&h)), [vec![0x04, 0x51]]);
    dev.close().expect("close again");
    assert!(take(&h).is_empty());
    assert!(dev.write_frame(Frame::Rgb(&colors)).is_err());
}

#[test]
fn release_only_after_something_was_sent() {
    let pack = leak(load(&zone_pack(ZONE_DIRECT)));
    let (mut dev, h) = open(pack, Vec::new());
    dev.close().expect("close");
    assert!(take(&h).is_empty());
}

#[test]
fn hardware_mode_then_direct_sends_init_again() {
    let text = format!(
        "{}\n{}",
        zone_pack(ZONE_DIRECT),
        r#"
[[mode]]
name = "Static"
colors = 1
[[mode.packets]]
len = 5
data = [0x30, "cmd", "c0.r", "c0.g", "c0.b"]
"#
    );
    let pack = leak(load(&text));
    let (mut dev, h) = open(pack, Vec::new());
    assert_eq!(dev.info().modes.len(), 2);
    let colors = frame_of(43);
    dev.write_frame(Frame::Rgb(&colors)).expect("frame");
    take(&h);
    let settings = ModeSettings {
        colors: vec![Rgb::new(1, 2, 3)],
        ..ModeSettings::default()
    };
    dev.set_mode(1, &settings).expect("mode");
    assert_eq!(writes(&take(&h)), [vec![0x30, 0x51, 1, 2, 3]]);
    assert!(
        dev.set_mode(1, &ModeSettings::default()).is_err(),
        "needs one colour"
    );
    assert!(dev.set_mode(7, &settings).is_err());
    assert!(take(&h).is_empty());
    dev.write_frame(Frame::Rgb(&colors)).expect("frame");
    let sent = writes(&take(&h));
    assert_eq!(sent.len(), 6);
    assert_eq!(sent[0][0], 0x01, "init again after a hardware mode");
}

#[test]
fn drain_reads_after_a_packet() {
    let text = zone_pack(&ZONE_DIRECT.replace(
        "data = [0x01, \"cmd\", \"total\"]",
        "data = [0x01, \"cmd\", \"total\"]\nwrite = \"feature\"\nreply = { read = \"feature\", len = 4 }",
    ));
    let pack = leak(load(&text));
    // No scripted read: the drain fails and is ignored.
    let (mut dev, h) = open(pack, vec![vec![0x01, 0, 0, 0]]);
    dev.write_frame(Frame::Rgb(&frame_of(43))).expect("frame");
    let ops = take(&h);
    assert_eq!(
        ops[0],
        TransportOp::SendFeatureReport(vec![0x01, 0x51, 43, 0])
    );
    assert!(matches!(
        &ops[1],
        TransportOp::GetFeatureReport {
            report_id: 0x01,
            ..
        }
    ));
    assert_eq!(writes(&ops).len(), 6);
}

#[test]
fn properties_read_with_match_skip_and_shared_exchange() {
    let pack = leak(load(&format!("{HEAD}{PROP_PACK}")));
    let reply = vec![0x05, 0x80, 0x4b, 0x01, 0, 0, 0, 0];
    let (mut dev, h) = open(
        pack,
        vec![vec![0x07, 0x00, 0x11], reply, vec![0x09, 0x32, 0, 0]],
    );
    assert_eq!(dev.property_poll_interval(), Some(Duration::from_secs(5)));
    let values = dev
        .read_properties(&["battery.level", "battery.charging", "connection.type"])
        .expect("read");
    assert_eq!(
        values,
        [
            ("battery.level".to_owned(), ParamValue::Number(75.0)),
            ("battery.charging".to_owned(), ParamValue::Bool(true)),
            (
                "connection.type".to_owned(),
                ParamValue::Enum("wireless".to_owned())
            ),
        ]
    );
    let ops = take(&h);
    // One request for both battery properties, two input reads (one skipped), one feature read.
    assert_eq!(writes(&ops), [vec![0x05, 0x80, 0, 0, 0, 0, 0, 0]]);
    assert_eq!(
        ops.iter()
            .filter(|op| matches!(op, TransportOp::ReadTimeout { .. }))
            .count(),
        2
    );
    assert!(ops.iter().any(|op| matches!(
        op,
        TransportOp::GetFeatureReport {
            report_id: 0x09,
            ..
        }
    )));
    // Writes are refused.
    assert!(
        dev.write_properties(&[("battery.level".to_owned(), ParamValue::Number(1.0))])
            .is_err()
    );
}

const WRITE_PACK: &str = r#"
[params]
dpi = 0
dpi_max = 0
idle = 0

[[device]]
name = "Mouse"
kind = "mouse"
vid = 0x1234
pid = 0x0004
params = { dpi = 1, dpi_max = 26000 }

[[device]]
name = "Wireless mouse"
kind = "mouse"
vid = 0x1234
pid = 0x0005
params = { dpi = 2, dpi_max = 6400, idle = 1 }

[[property]]
id = "pointer.dpi"
when = "dpi & 1"
unit = "dpi"
step = 50
request = { write = "feature", len = 8, data = [0x00, 0x85] }
reply = { read = "feature", len = 8, match = [[1, 0x02]], skip = 2, wait_ms = 1 }
value = { offset = 2, len = 2, endian = "be", min = 100, max = "dpi_max" }
write = { persistence = "device", packets = [{ write = "feature", len = 8, data = [0x00, 0x05, "u16be(value)", "u16be(value)"] }], reply = { read = "feature", len = 8, match = [[1, 0x02]], skip = 2 } }

[[property]]
id = "pointer.dpi"
when = "dpi & 2"
unit = "dpi"
step = 100
reply = { read = "feature", len = 8 }
value = { offset = 2, mul = 100, min = 100, max = "dpi_max" }
write = { persistence = "daemon", packets = [{ len = 8, data = [0x00, 0x06, "value"] }] }

[[property]]
id = "power.auto_off_minutes"
when = "idle"
unit = "minutes"
step = 1
reply = { read = "feature", len = 8 }
value = { offset = 2, len = 2, endian = "be", mul = 0.0166666667, min = 1, max = 15 }
write = { persistence = "device", packets = [{ len = 8, data = [0x00, 0x07, "u16be(value)"] }] }

[[example]]
what = "property"
property = "pointer.dpi"
value = 1600
expect = ["00 05 06 40 06 40 .."]

[[example]]
device = 1
what = "property"
property = "power.auto_off_minutes"
value = 15
expect = ["00 07 03 84 .."]
"#;

fn write_pack() -> &'static Pack {
    leak(load(&format!("{HEAD}{WRITE_PACK}")))
}

fn open_device(pack: &'static Pack, dev: usize, reads: Vec<Vec<u8>>) -> (PackHidDevice, Handle) {
    let handle: Handle = Arc::new(Mutex::new(RecordingTransport::with_reads(reads)));
    let dev =
        PackHidDevice::new(pack, dev, meta(), Box::new(Shared(handle.clone()))).expect("device");
    (dev, handle)
}

#[test]
fn each_device_gets_its_own_properties_and_ranges() {
    let pack = write_pack();
    assert!(check_examples(pack).is_empty());
    let (wired, _) = open_device(pack, 0, Vec::new());
    let props = wired.properties();
    assert_eq!(props.len(), 1, "no idle time on the wired mouse");
    assert_eq!((props[0].max, props[0].step), (Some(26000.0), Some(50.0)));
    assert!(props[0].is_writable() && !props[0].volatile);
    let (wireless, _) = open_device(pack, 1, Vec::new());
    let props = wireless.properties();
    assert_eq!(props[0].max, Some(6400.0));
    assert_eq!(
        props[0].persistence,
        orlum_core::PropertyPersistence::Daemon
    );
    assert_eq!(props[1].id, "power.auto_off_minutes");
}

#[test]
fn a_property_write_is_confirmed_by_the_device() {
    let dpi = |v: f64| [("pointer.dpi".to_owned(), ParamValue::Number(v))];
    let busy = vec![0x00, 0x01, 0, 0, 0, 0, 0, 0];
    let done = vec![0x00, 0x02, 0x06, 0x40, 0, 0, 0, 0];
    let (mut dev, h) = open_device(write_pack(), 0, vec![busy.clone(), done.clone(), done]);
    dev.write_properties(&dpi(1600.0)).expect("write");
    assert_eq!(
        writes(&take(&h)),
        [vec![0x00, 0x05, 0x06, 0x40, 0x06, 0x40, 0, 0]]
    );
    let values = dev.read_properties(&["pointer.dpi"]).expect("read");
    assert_eq!(values[0].1, ParamValue::Number(1600.0));

    // A mouse that never says "done" (asleep) is an error, not a silent success.
    let (mut dev, _h) = open_device(write_pack(), 0, vec![busy.clone(), busy.clone(), busy]);
    let e = dev.write_properties(&dpi(1600.0)).expect_err("asleep");
    assert_eq!(e.code(), ErrorCode::DeviceIo);
    // An unknown property sends nothing.
    let (mut dev, h) = open_device(write_pack(), 0, Vec::new());
    assert!(
        dev.write_properties(&[("battery.level".to_owned(), ParamValue::Number(1.0))])
            .is_err()
    );
    assert!(writes(&take(&h)).is_empty());
}

#[test]
fn scaled_values_land_on_their_step() {
    let reads = vec![vec![0x00, 0x00, 0x03, 0x84, 0, 0, 0, 0]];
    let (mut dev, _h) = open_device(write_pack(), 1, reads);
    let values = dev
        .read_properties(&["power.auto_off_minutes"])
        .expect("read");
    assert_eq!(values[0].1, ParamValue::Number(15.0));
}

#[test]
fn write_rules() {
    let text = format!("{HEAD}{WRITE_PACK}");
    // A pack from a file cannot change settings.
    let e = parse("user.toml", &text, true).expect_err("user pack");
    assert_eq!(e.field.as_deref(), Some("property[0].write"));
    // Two properties with one id on one device.
    let e = reject(&text.replace("when = \"dpi & 2\"", "when = \"dpi\""));
    assert_eq!(e.field.as_deref(), Some("property[1].id"));
    // A limit that names no parameter.
    let e = reject(&text.replace(
        "max = \"dpi_max\" }\nwrite = { persistence = \"device\"",
        "max = \"nope\" }\nwrite = { persistence = \"device\"",
    ));
    assert_eq!(e.field.as_deref(), Some("property[0] (device[0])"));
    // An example outside the range.
    let e = reject(&text.replace("value = 1600", "value = 26050"));
    assert_eq!(e.field.as_deref(), Some("example[0].value"));
}

#[test]
fn every_writable_embedded_property_has_an_example() {
    for pack in embedded() {
        for (i, p) in pack.properties.iter().enumerate() {
            let shown = pack
                .examples
                .iter()
                .any(|e| matches!(&e.kind, ExampleKind::Property { index, .. } if *index == i));
            assert!(
                p.write.is_none() || shown,
                "{}: property[{i}] '{}' is writable but has no example",
                pack.id,
                p.spec.id
            );
        }
    }
}

/// A report from the recordings (`hex:crc`) as it goes out on Windows: report id, 90 bytes with
/// the crc in the last but one.
fn razer_report(word: &str) -> Vec<u8> {
    let (body, crc) = word.split_once(':').expect("crc");
    let bytes = |h: &str| -> Vec<u8> {
        let digit = |c: u8| u8::try_from(char::from(c).to_digit(16).expect("hex")).expect("digit");
        let (pairs, _) = h.as_bytes().as_chunks::<2>();
        pairs
            .iter()
            .map(|[hi, lo]| digit(*hi) << 4 | digit(*lo))
            .collect()
    };
    let mut report = vec![0u8; 91];
    let body = bytes(body);
    report[1..=body.len()].copy_from_slice(&body);
    report[89] = bytes(crc)[0];
    report
}

fn razer_device(pid: u16) -> (&'static Pack, &'static PackDevice) {
    embedded()
        .iter()
        .find_map(|p| {
            let device = p.devices.iter().find(|d| d.vid == 0x1532 && d.pid == pid)?;
            Some((p, device))
        })
        .unwrap_or_else(|| panic!("{pid:04x} is in no pack"))
}

#[test]
fn razer_keyboard_frames_match_openrazer() {
    let table = include_str!("testdata/razer_frames.txt");
    let mut checked = 0;
    for row in table.lines().filter(|l| !l.starts_with('#')) {
        let mut words = row.split_whitespace();
        let pid = u16::from_str_radix(words.next().expect("pid"), 16).expect("pid");
        let (pack, device) = razer_device(pid);
        let colors = vec![Rgb::new(1, 2, 3); device.default_led_count()];
        let layout = Layout::default_for(device);
        let sent: Vec<Vec<u8>> = render::render_frame(
            pack.direct.as_ref().expect("direct"),
            &layout,
            &colors,
            None,
        )
        .expect("render")
        .into_iter()
        .map(|p| p.bytes)
        .collect();
        let third_row = razer_report(words.next().expect("row"));
        assert_eq!(sent.get(2), Some(&third_row), "{}", device.name);
        let show = razer_report(words.next().expect("show"));
        assert_eq!(sent.last(), Some(&show), "{}", device.name);
        checked += 1;
    }
    assert!(checked > 90, "{checked} keyboards");
}

/// The lights of the Razer mice, set to one colour.
#[test]
fn razer_mouse_lights_match_openrazer() {
    let table = include_str!("testdata/razer_mouse_lights.txt");
    let mut checked = 0;
    for row in table.lines().filter(|l| !l.starts_with('#')) {
        let mut words = row.split_whitespace();
        let pid = u16::from_str_radix(words.next().expect("pid"), 16).expect("pid");
        let expected: Vec<Vec<u8>> = words.map(razer_report).collect();
        let (pack, device) = razer_device(pid);
        let colors = vec![Rgb::new(1, 2, 3); device.default_led_count()];
        let sent: Vec<Vec<u8>> = render::render_frame(
            pack.direct.as_ref().expect("direct"),
            &Layout::default_for(device),
            &colors,
            None,
        )
        .expect("render")
        .into_iter()
        .map(|p| p.bytes)
        .collect();
        // For the mice with a "static" frame only the colours are recorded.
        assert_eq!(sent.get(..expected.len()), Some(&expected[..]), "{pid:04x}");
        assert!(sent.len() - expected.len() <= 1, "{pid:04x}");
        checked += 1;
    }
    assert!(checked >= 25, "{checked} mice");
}

#[test]
fn device_without_zones_in_a_pack_with_lights() {
    let (pack, device) = razer_device(0x00c0);
    assert!(pack.direct.is_some() && device.zones.is_empty());
    let meta = DeviceMeta {
        id: "hid:1532:00c0:test".parse().expect("id"),
        location: "test".to_owned(),
        serial: None,
    };
    let info = device_info(pack, device, &meta).expect("info");
    assert!(info.modes.is_empty() && !info.caps.direct && !info.caps.per_led);
    assert!(!info.properties.is_empty());
    // Lights are never left out by mistake: `zones = []` has to be written down.
    let lights = "[direct]\n[[direct.packet]]\nlen = 4\ndata = [0x01, \"r\", \"g\", \"b\"]\n";
    let zones = "zones = [{ name = \"Logo\", leds = 1 }]\n";
    let text = format!("{HEAD}{PROP_PACK}{lights}");
    let pack = load(&text.replace(zones, "zones = []\n"));
    assert!(pack.devices.iter().all(|d| d.zones.is_empty()));
    assert_eq!(
        reject(&text.replace(zones, "")).field.as_deref(),
        Some("device[0].zones")
    );
}

/// Every setting of every Razer mouse is sent byte for byte as OpenRazer sends it.
#[test]
fn razer_settings_match_openrazer() {
    let table = include_str!("testdata/razer_settings.txt");
    let mut checked = BTreeSet::new();
    for row in table.lines().filter(|l| !l.starts_with('#')) {
        let mut words = row.split_whitespace();
        let (Some(pid), Some(id), Some(value)) = (words.next(), words.next(), words.next()) else {
            panic!("bad row: {row}");
        };
        let expected: Vec<Vec<u8>> = words.map(razer_report).collect();
        let pid = u16::from_str_radix(pid, 16).expect("pid");
        let (pack, device) = razer_device(pid);
        let props = pack.device_properties(device).expect("properties");
        let prop = props
            .iter()
            .find(|p| p.spec.id == id)
            .unwrap_or_else(|| panic!("{pid:04x} has no {id}"));
        let value = prop.spec.parse_value(value).expect("value");
        let value = prop.spec.validate(&value).expect("accepted value");
        let sent: Vec<Vec<u8>> = render::render_write(prop.def, &device.params, &value)
            .expect("render")
            .into_iter()
            .map(|p| p.bytes)
            .collect();
        assert_eq!(sent, expected, "{pid:04x} {id}");
        checked.insert((pid, id.to_owned()));
    }
    // And nothing can be changed on a mouse that the recording does not cover.
    for pack in embedded().iter().filter(|p| p.id.starts_with("razer_")) {
        for d in &pack.devices {
            for p in pack.device_properties(d).expect("properties") {
                assert!(
                    !p.spec.is_writable() || checked.contains(&(d.pid, p.spec.id.clone())),
                    "{}: {} is not in razer_settings.txt",
                    d.name,
                    p.spec.id
                );
            }
        }
    }
    assert!(checked.len() > 300, "{} settings", checked.len());
}

#[test]
fn unmatched_reply_makes_the_property_unavailable() {
    let pack = leak(load(&format!("{HEAD}{PROP_PACK}")));
    let junk = vec![0x07, 0, 0, 0, 0, 0, 0, 0];
    let (mut dev, h) = open(pack, vec![junk.clone(), junk.clone(), junk.clone(), junk]);
    let values = dev.read_properties(&["battery.level"]).expect("read");
    assert!(values.is_empty());
    let reads = take(&h)
        .iter()
        .filter(|op| matches!(op, TransportOp::ReadTimeout { .. }))
        .count();
    assert_eq!(reads, 3, "one read plus `skip = 2` more");
    // No reply at all (the transport has no more scripted reads after one).
    let (mut dev, _h) = open(pack, Vec::new());
    assert!(
        dev.read_properties(&["battery.level"])
            .expect("read")
            .is_empty()
    );
}

// ---------------------------------------------------------------------------------------
// Detectors and user packs
// ---------------------------------------------------------------------------------------

#[test]
fn detector_table_order_and_matching() {
    let table = *super::super::HID_DETECTORS;
    let names: Vec<&str> = table.iter().map(|d| d.name()).collect();
    let code = super::super::CODE_DETECTORS.len();
    assert!(names[..code].contains(&"msi_mysticlight"));
    assert_eq!(names.last(), Some(&"lamparray"));
    // Code detectors, packs, generic class detectors, LampArray.
    let code = super::super::CODE_DETECTORS.len();
    let generic = super::super::GENERIC_DETECTORS.len();
    let packs: Vec<&str> = names[code..names.len() - 1 - generic].to_vec();
    assert_eq!(names[names.len() - 1 - generic], "logitech_hidpp");
    let mut sorted = packs.clone();
    sorted.sort_unstable();
    assert_eq!(packs, sorted, "packs in id order");
    assert!(packs.contains(&"nzxt_hue2") && packs.contains(&"razer_chroma_ext"));

    let find = |name: &str| {
        table
            .iter()
            .copied()
            .find(|d| d.name() == name)
            .expect("detector")
    };
    let nzxt = find("nzxt_hue2");
    assert_eq!(nzxt.stability(), Stability::Experimental);
    assert!(nzxt.matches(&candidate(0x1e71, 0x2001, &[(0, 0xff00, 1)])));
    assert!(!nzxt.matches(&candidate(0x1e71, 0x2011, &[(0, 0xff00, 1)])));
    let razer = find("razer_chroma_ext");
    let huntsman = |iface| candidate(0x1532, 0x0227, &[iface]);
    assert!(razer.matches(&huntsman((2, 0x01, 0x02))));
    assert!(
        !razer.matches(&huntsman((0, 0x01, 0x06))),
        "keyboard interface is not the control one"
    );
    let c = huntsman((2, 0x01, 0x02));
    assert_eq!(razer.identify(&c).map(|id| id.vid()), Some(0x1532));
    // A gate without experimental drivers keeps the pack switched off.
    struct OneBus(&'static [&'static dyn Detector]);
    impl crate::Bus for OneBus {
        fn name(&self) -> &'static str {
            "hid"
        }
        fn scan(&self) -> Result<Vec<Candidate>> {
            Ok(Vec::new())
        }
        fn detectors(&self) -> &'static [&'static dyn Detector] {
            self.0
        }
    }
    assert!(matches!(
        crate::find_claim(&OneBus(table), &c),
        Some(crate::Claim::Gated(d)) if d.name() == "razer_chroma_ext"
    ));
}

/// With only an interface number to go by, the collection with the feature report is opened.
#[test]
fn the_collection_with_the_feature_report_is_opened() {
    let pack = embedded()
        .iter()
        .find(|p| p.id == "razer_mouse")
        .expect("razer_mouse");
    let device = pack
        .devices
        .iter()
        .find(|d| d.interface.number == Some(3) && d.interface.usage_page.is_none())
        .expect("a mouse known by its interface number");
    let interfaces = [(0, 0x01, 0x02), (3, 0x01, 0x06), (3, 0x0c, 0x01)];
    let mut h = crate::test_util::hid_candidate(device.vid, device.pid, &interfaces);
    let opened = |h: &HidCandidate| pack.find(h).map(|(_, i)| i.usage_page);
    assert_eq!(opened(&h), Some(0x01), "nothing known: the first one");
    h.interfaces[0].feature_reports = vec![(0, 91)];
    h.interfaces[2].feature_reports = vec![(0, 91)];
    assert_eq!(opened(&h), Some(0x0c));
}

/// A filter on a declared report tells a controller on USB from the same one on Bluetooth.
#[test]
fn a_filter_can_ask_for_a_declared_report() {
    let pack = embedded_pack("sony_dualsense");
    let mut pad = crate::test_util::hid_candidate(0x054c, 0x0ce6, &[(3, 0x01, 0x05)]);
    assert!(pack.find(&pad).is_none(), "reports not known");
    pad.interfaces[0].output_reports = vec![(0x31, 78)];
    assert!(pack.find(&pad).is_none(), "Bluetooth");
    pad.interfaces[0].feature_reports = vec![(0x02, 48)];
    assert!(pack.find(&pad).is_none(), "a feature report is not enough");
    pad.interfaces[0].output_reports = vec![(0x02, 48)];
    assert!(pack.find(&pad).is_some(), "USB");

    // With a length, id and length must both be right.
    let pack = embedded_pack("ite_8291");
    let mut keyboard = crate::test_util::hid_candidate(0x048d, 0x600b, &[(1, 0xff03, 0x01)]);
    for (reports, found) in [
        (vec![], false),
        (vec![(0x08, 8), (0x16, 8)], false),
        (vec![(0x00, 8)], false),
        (vec![(0x5a, 17), (0x00, 9)], true),
    ] {
        keyboard.interfaces[0].feature_reports = reports.clone();
        assert_eq!(pack.find(&keyboard).is_some(), found, "{reports:?}");
    }
}

#[test]
fn a_filter_report_is_validated() {
    let with = |report: &str| {
        zone_pack(ZONE_DIRECT).replacen(
            "usage_page = 0xff00",
            &format!("usage_page = 0xff00, {report}"),
            1,
        )
    };
    load(&with("output_report = { id = 1 }"));
    load(&with("feature_report = { id = 0, len = 9 }"));
    let p = reject(&with("feature_report = { id = 0, len = 1 }"));
    assert!(p.to_string().contains("feature_report.len"), "{p}");
    reject(&with("output_report = { id = 256 }"));
    reject(&with("output_report = { len = 9 }"));
    reject(&with("output_report = { id = 1, length = 9 }"));
}

struct TempDir(std::path::PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir =
            std::env::temp_dir().join(format!("orlum-pack-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn user_packs_are_experimental_and_problems_are_reported() {
    let dir = TempDir::new("user");
    let (_, mm800) = embedded_sources()
        .iter()
        .find(|(path, _)| path.ends_with("corsair_mm800.toml"))
        .expect("embedded pack");
    let good = mm800
        .replace("id = \"corsair_mm800\"", "id = \"user_strip\"")
        .replace("status = \"experimental\"", "status = \"verified\"");
    std::fs::write(dir.0.join("a_good.toml"), &good).expect("write");
    std::fs::write(dir.0.join("b_broken.toml"), "schema = 1\nid = ").expect("write");
    let dup = good.replace("id = \"user_strip\"", "id = \"nzxt_hue2\"");
    std::fs::write(dir.0.join("c_dup.toml"), dup).expect("write");
    std::fs::write(dir.0.join("d_again.toml"), &good).expect("write");
    std::fs::write(dir.0.join("notes.txt"), "not a pack").expect("write");

    let (packs, problems) = load_user_dir(&dir.0);
    assert_eq!(packs.len(), 1);
    assert_eq!(packs[0].id, "user_strip");
    assert!(packs[0].user);
    assert_eq!(
        packs[0].status,
        PackStatus::Verified,
        "the file says verified"
    );
    assert_eq!(
        packs[0].stability(),
        Stability::Experimental,
        "but user packs are experimental"
    );
    assert_eq!(problems.len(), 3, "{problems:#?}");
    assert!(problems[0].file.ends_with("b_broken.toml"));
    assert!(problems[1].file.ends_with("c_dup.toml"));
    assert_eq!(problems[1].field.as_deref(), Some("id"));
    assert!(problems[2].file.ends_with("d_again.toml"));

    // The bus table gets the user pack between the code detectors and LampArray, the
    // embedded nzxt_hue2 keeps working, and the problems are kept for the engine.
    let packs = PackTable::new(&crate::hid::HidConfig {
        user_packs_dir: Some(dir.0.clone()),
        ..Default::default()
    });
    let table = packs.detectors();
    let names: Vec<&str> = table.iter().map(|d| d.name()).collect();
    assert_eq!(names.iter().filter(|n| **n == "nzxt_hue2").count(), 1);
    let user = table
        .iter()
        .copied()
        .find(|d| d.name() == "user_strip")
        .expect("user pack");
    assert_eq!(user.stability(), Stability::Experimental);
    assert_eq!(names.last(), Some(&"lamparray"));
    assert_eq!(load_report().len(), 3);

    // Test vectors are checked at load too: wrong bytes or none at all keep a pack out.
    let vectors = TempDir::new("user-vectors");
    let (head, _) = good.split_once("[[example]]").expect("has an example");
    std::fs::write(vectors.0.join("none.toml"), head).expect("write");
    let wrong = format!("{head}[[example]]\nwhat = \"frame\"\nexpect = [\"de ad\"]\n");
    let wrong = wrong.replace("id = \"user_strip\"", "id = \"user_wrong\"");
    std::fs::write(vectors.0.join("wrong.toml"), wrong).expect("write");
    let (packs, problems) = load_user_dir(&vectors.0);
    assert!(packs.is_empty());
    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert_eq!(problems[0].field.as_deref(), Some("example"));
    assert_eq!(problems[1].field.as_deref(), Some("example[0]"));

    // A missing folder is not an error.
    let (packs, problems) = load_user_dir(&dir.0.join("missing"));
    assert!(packs.is_empty() && problems.is_empty());
}

#[test]
fn spec_battery_scenario() {
    // Spec scenario "Battery level": reply byte 0x4b with mul = 1 reads 75.
    let text = format!(
        "{HEAD}{}",
        r#"
[[device]]
name = "H"
kind = "headset"
vid = 0x1234
pid = 0x0001
zones = [{ name = "H", leds = 1 }]

[[property]]
id = "battery.level"
reply = { read = "input", len = 4 }
value = { offset = 1, mul = 1 }
"#
    );
    let pack = leak(load(&text));
    let (mut dev, _h) = open(pack, vec![vec![0x00, 0x4b, 0, 0]]);
    assert_eq!(
        dev.read_properties(&["battery.level"]).expect("read"),
        [("battery.level".to_owned(), ParamValue::Number(75.0))]
    );
    // No [direct]: frames are refused.
    assert_eq!(
        dev.write_frame(Frame::Rgb(&[Rgb::BLACK]))
            .expect_err("no direct")
            .code(),
        ErrorCode::Unsupported
    );
}

// ---------------------------------------------------------------------------------------
// Property-only packs (devices without lights)
// ---------------------------------------------------------------------------------------

fn embedded_pack(id: &str) -> &'static Pack {
    embedded()
        .iter()
        .find(|p| p.id == id)
        .expect("embedded pack")
}

#[test]
fn headset_pack_has_no_zones_and_reads_battery() {
    let pack = embedded_pack("hyperx_cloud_alpha_wireless");
    let reply = |cmd: u8, value: u8| {
        let mut r = vec![0u8; 31];
        r[..4].copy_from_slice(&[0x21, 0xbb, cmd, value]);
        r
    };
    // An unrelated report arrives first and is skipped.
    let (mut dev, h) = open(
        pack,
        vec![
            vec![0x21, 0xbb, 0x24, 0x00],
            reply(0x0b, 0x4b),
            reply(0x0c, 0x00),
        ],
    );
    assert!(dev.info().zones.is_empty());
    assert!(dev.info().modes.is_empty());
    let values = dev
        .read_properties(&["battery.level", "battery.charging"])
        .expect("read");
    assert_eq!(
        values,
        [
            ("battery.level".to_owned(), ParamValue::Number(75.0)),
            ("battery.charging".to_owned(), ParamValue::Bool(false)),
        ]
    );
    let mut level = vec![0u8; 31];
    level[..3].copy_from_slice(&[0x21, 0xbb, 0x0b]);
    let mut charging = vec![0u8; 31];
    charging[..3].copy_from_slice(&[0x21, 0xbb, 0x0c]);
    assert_eq!(writes(&take(&h)), [level, charging]);
}

#[test]
fn compx_battery_request_is_the_20_byte_frame() {
    let pack = embedded_pack("compx_keyboard_battery");
    // Measured on an AULA F75 receiver: 100 %, full, not charging.
    let mut full = vec![0u8; 20];
    full[..7].copy_from_slice(&[0x13, 0x4a, 0x01, 0x00, 0x02, 0x64, 0x01]);
    full[19] = 0xc5;
    let (mut dev, h) = open(pack, vec![full]);
    let values = dev
        .read_properties(&["battery.level", "battery.charging"])
        .expect("read");
    assert_eq!(
        values,
        [
            ("battery.level".to_owned(), ParamValue::Number(100.0)),
            ("battery.charging".to_owned(), ParamValue::Bool(false)),
        ]
    );
    let sent = writes(&take(&h));
    assert_eq!(sent.len(), 1, "both properties share one exchange");
    let mut want = vec![0u8; 20];
    want[..3].copy_from_slice(&[0x13, 0x4a, 0x01]);
    want[19] = 0x5e;
    assert_eq!(sent[0], want);

    // On the cable the high nibble of the flags byte is set.
    let mut charging = vec![0u8; 20];
    charging[..7].copy_from_slice(&[0x13, 0x4a, 0x01, 0x00, 0x02, 0x5e, 0x10]);
    let (mut dev, _h) = open(pack, vec![charging]);
    let values = dev
        .read_properties(&["battery.level", "battery.charging"])
        .expect("read");
    assert_eq!(
        values,
        [
            ("battery.level".to_owned(), ParamValue::Number(94.0)),
            ("battery.charging".to_owned(), ParamValue::Bool(true)),
        ]
    );
}

#[test]
fn property_request_needs_a_declared_output_report() {
    let pack = embedded_pack("compx_keyboard_battery");
    // A receiver whose collection declares the 17-byte report 0x08: nothing is sent.
    let (dev, h) = open(pack, Vec::new());
    let mut dev = dev.with_output_reports(vec![(0x08, 17)]);
    let values = dev
        .read_properties(&["battery.level", "battery.charging"])
        .expect("read");
    assert!(values.is_empty());
    assert!(take(&h).is_empty(), "undeclared report is not written");

    // The declared 20-byte report 0x13 is written.
    let (dev, h) = open(pack, Vec::new());
    let mut dev = dev.with_output_reports(vec![(0x13, 20)]);
    dev.read_properties(&["battery.level"]).expect("read");
    assert_eq!(writes(&take(&h)).len(), 1);
}

// ---------------------------------------------------------------------------------------
// What a user pack may send (runtime-device-packs D4)
// ---------------------------------------------------------------------------------------

/// The test strip, whose interface declares these output reports.
fn strip_with(output: &[(u8, usize)]) -> HidCandidate {
    let mut h = crate::test_util::hid_candidate(0x1234, 0x0001, &[(0, 0xff00, 1)]);
    for i in &mut h.interfaces {
        i.output_reports = output.to_vec();
    }
    h
}

fn user_pack(text: &str) -> Pack {
    match parse("test.toml", text, true) {
        Ok(p) => p,
        Err(e) => panic!("pack should load: {e}"),
    }
}

const ALL_ZONE_REPORTS: [(u8, usize); 4] = [(1, 4), (2, 70), (3, 4), (4, 2)];

#[test]
fn a_user_pack_needs_every_report_declared() {
    let pack = user_pack(&zone_pack(ZONE_DIRECT));
    check_candidate(&pack, &strip_with(&ALL_ZONE_REPORTS)).expect("all declared");

    // The frame report is declared with another length.
    let e = check_candidate(&pack, &strip_with(&[(1, 4), (2, 33), (3, 4), (4, 2)]))
        .expect_err("length differs");
    assert_eq!(e.code(), ErrorCode::InvalidParams);
    assert!(e.message().contains("direct.packet[0]"), "{e}");
    assert!(e.message().contains("0x02 and 70 bytes"), "{e}");
    assert!(
        e.hint()
            .is_some_and(|h| h.contains("id 0x02 with 33 bytes")),
        "{:?}",
        e.hint()
    );

    // The release report is only sent at the end; it counts all the same.
    let e = check_candidate(&pack, &strip_with(&[(1, 4), (2, 70), (3, 4)])).expect_err("release");
    assert!(e.message().contains("direct.release[0]"), "{e}");

    // An interface that declares nothing (or cannot be read) allows nothing.
    assert!(check_candidate(&pack, &strip_with(&[])).is_err());

    // Feature reports are a list of their own.
    let feature = ZONE_DIRECT.replace("len = 2\n", "write = \"feature\"\nlen = 2\n");
    let pack = user_pack(&zone_pack(&feature));
    let mut h = strip_with(&ALL_ZONE_REPORTS);
    let e = check_candidate(&pack, &h).expect_err("not a feature report");
    assert!(e.message().contains("no feature report"), "{e}");
    for i in &mut h.interfaces {
        i.feature_reports = vec![(4, 2)];
    }
    check_candidate(&pack, &h).expect("declared as feature");
}

#[test]
fn a_pack_may_not_name_a_bootloader() {
    let text = zone_pack(ZONE_DIRECT)
        .replace("vid = 0x1234", "vid = 0x0483")
        .replace("pid = 0x0001", "pid = 0xdf11");
    let e = reject(&text);
    assert_eq!(e.field.as_deref(), Some("device[0]"));
    assert!(e.message.contains("bootloader"), "{e}");
}

#[test]
fn packs_can_be_added_and_removed_while_the_table_is_in_use() {
    let table = PackTable::new(&crate::hid::HidConfig::default());
    let before = table.detectors().len();
    let first = user_pack(&zone_pack(ZONE_DIRECT));
    let hash = first.hash.clone();
    assert_eq!(hash.len(), 64);
    table.add(first).expect("add");
    let added = table.detectors();
    assert_eq!(added.len(), before + 1);
    let c = Candidate::Hid(strip_with(&ALL_ZONE_REPORTS));
    let key = |table: &PackTable| {
        table
            .detectors()
            .iter()
            .find(|d| d.name() == "test_pack")
            .map(|d| (d.stability(), d.claim_key(&c)))
    };
    let (stability, old) = key(&table).expect("in the table");
    assert_eq!(stability, Stability::Experimental, "whatever the file says");

    // Ids are driver names: neither a user pack's nor a built-in driver's can be reused.
    let again = user_pack(&zone_pack(ZONE_DIRECT));
    let e = table.add(again).expect_err("same id");
    assert_eq!(e.code(), ErrorCode::AlreadyExists);
    for taken in ["msi_mysticlight", "nzxt_hue2", "lamparray"] {
        let text = zone_pack(ZONE_DIRECT).replace("test_pack", taken);
        assert!(table.add(user_pack(&text)).is_err(), "{taken}");
    }

    // The same id with other contents is a different claim.
    assert!(table.remove("test_pack").is_some());
    assert!(table.remove("test_pack").is_none());
    assert_eq!(table.detectors().len(), before);
    let changed = zone_pack(ZONE_DIRECT).replace("cmd = 0x51", "cmd = 0x52");
    table.add(user_pack(&changed)).expect("add");
    let (_, new) = key(&table).expect("in the table");
    assert_ne!(old, new);
}
