// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `drivers.*` and `packs.*` on a real engine with a HID bus whose devices are fakes: the
//! detector table, the gate, the workers and the pack engine are the real ones.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use orlum_core::paths::Paths;
use orlum_core::{DeviceId, DeviceStatus, Error, ErrorCode, Result};
use orlum_drivers::hid::pack::{PackOpener, PackTable};
use orlum_drivers::hid::{HidCandidate, HidConfig, HidInterface};
use orlum_drivers::transport::Transport;
use orlum_drivers::{Bus, Candidate, Detector, DriverGate, DriverPart, LiveGate, Stability};
use orlum_proto::session::{CallerPrivilege, RequestHandler};
use orlum_proto::types::{
    ClientInfo, ClientKind, DevicesListParams, DriversListParams, DriversSetParams,
    DriversSetResult, Notification, PackIdParams, PackResult, PackState, PacksListParams,
    PacksRemoveResult, PacksTryParams, Request, Response, SetColorParams, capabilities,
};

use super::packs::TRIAL;
use super::{Known, host_gate, plan_switch};
use crate::config::DriversSection;
use crate::engine::{Engine, EngineOptions, HostMode};
use crate::events::lock;

/// Reports written per interface path.
type Written = Arc<Mutex<BTreeMap<String, Vec<Vec<u8>>>>>;

struct FakeTransport {
    path: String,
    written: Written,
}

impl Transport for FakeTransport {
    fn write(&mut self, data: &[u8]) -> Result<usize> {
        lock(&self.written)
            .entry(self.path.clone())
            .or_default()
            .push(data.to_vec());
        Ok(data.len())
    }

    fn send_feature_report(&mut self, _: &[u8]) -> Result<()> {
        Err(Error::device_io("no feature reports"))
    }

    fn get_feature_report(&mut self, _: &mut [u8]) -> Result<usize> {
        Err(Error::device_io("no feature reports"))
    }

    fn read_timeout(&mut self, _: &mut [u8], _: Duration) -> Result<usize> {
        Ok(0)
    }
}

struct FakeHid {
    table: PackTable,
    gate: LiveGate,
    present: Vec<HidCandidate>,
}

impl Bus for FakeHid {
    fn name(&self) -> &'static str {
        "hid"
    }
    fn scan(&self) -> Result<Vec<Candidate>> {
        Ok(self.present.iter().cloned().map(Candidate::Hid).collect())
    }
    fn detectors(&self) -> &'static [&'static dyn Detector] {
        self.table.detectors()
    }
    fn packs(&self) -> Option<&PackTable> {
        Some(&self.table)
    }
    fn gate(&self) -> Arc<DriverGate> {
        self.gate.get()
    }
}

/// A device with one interface that declares the 5-byte output report 0x07.
fn plugged(vid: u16, pid: u16, usage_page: u16) -> HidCandidate {
    HidCandidate {
        id: DeviceId::new("hid", vid, pid, "test").expect("id"),
        vid,
        pid,
        manufacturer: None,
        product: Some("Fake".to_owned()),
        serial: None,
        instance_id: "TEST".to_owned(),
        location: "test".to_owned(),
        interfaces: vec![HidInterface {
            path: format!("{vid:04x}:{pid:04x}"),
            interface_number: 0,
            usage_page,
            usage: 1,
            input_reports: Vec::new(),
            output_reports: vec![(7, 5)],
            feature_reports: Vec::new(),
        }],
    }
}

/// A pack for one LED: report 0x07, command `cmd`, then the colour.
fn pack_text(id: &str, pid: u16, cmd: u8) -> String {
    format!(
        r##"schema = 1
id = "{id}"
name = "Fake {id}"
vendor = "Acme"
status = "experimental"
notes = "recorded with the vendor app"

[[device]]
name = "Fake lamp"
kind = "other"
vid = 0x1234
pid = 0x{pid:04x}
interface = {{ usage_page = 0xff00 }}
zones = [{{ name = "Lamp", leds = 1 }}]

[direct]

[[direct.packet]]
len = 5
data = [0x07, {cmd}, "colors:1"]

[[example]]
what = "frame"
colors = ["#010203"]
expect = ["07 {cmd:02x} 01 02 03"]
"##
    )
}

struct Rig {
    engine: Arc<Engine>,
    written: Written,
    root: std::path::PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.engine.shutdown(Duration::from_secs(2));
        std::fs::remove_dir_all(&self.root).ok();
    }
}

const LAMP: u16 = 1;
const KEPT: u16 = 2;

/// An engine with the unsupported lamp 1234:0001 and lamp 1234:0002, which the kept pack
/// `kept_pack` drives. `config` is the whole `config.toml`.
fn rig_with(mode: HostMode, config: &str) -> Rig {
    let root = std::env::temp_dir().join(format!(
        "orlum-drivers-test-{}-{}",
        std::process::id(),
        fastrand::u64(..)
    ));
    let protocols = root.join("protocols");
    std::fs::create_dir_all(&protocols).expect("folder");
    std::fs::write(
        protocols.join("kept_pack.toml"),
        pack_text("kept_pack", KEPT, 1),
    )
    .expect("pack");
    std::fs::write(root.join("config.toml"), config).expect("config");
    let (cfg, warnings) = crate::config::load_str(config);
    assert!(warnings.is_empty(), "{warnings:?}");

    let written = Written::default();
    let opener: PackOpener = {
        let written = Arc::clone(&written);
        Arc::new(move |_, i: &HidInterface| {
            Ok((
                Box::new(FakeTransport {
                    path: i.path.clone(),
                    written: Arc::clone(&written),
                }) as Box<dyn Transport>,
                Err(Error::unsupported("no descriptor in tests")),
            ))
        })
    };
    let hid = HidConfig {
        user_packs_dir: cfg.drivers.user_packs.then_some(protocols),
        ..HidConfig::default()
    };
    let table = PackTable::with_opener(&hid, Some(opener));
    let engine = Engine::with_buses(
        EngineOptions {
            mode,
            paths: Paths::from_root(root.clone()),
            instance: Some("drivers-test".to_owned()),
            virtual_override: false,
            daemon_version: "test".to_owned(),
            config: cfg,
            config_warnings: Vec::new(),
            effect_provider: None,
            persistence: None,
            hue_backend: None,
        },
        |gate| {
            vec![Box::new(FakeHid {
                table,
                gate: gate.clone(),
                present: vec![
                    plugged(0x1234, LAMP, 0xff00),
                    plugged(0x1234, KEPT, 0xff00),
                    // A LampArray: driven by a verified driver (which cannot open the fake).
                    plugged(0x1234, 3, 0x59),
                ],
            })]
        },
    );
    engine.start();
    engine.wait_scan(Duration::from_secs(5));
    Rig {
        engine,
        written,
        root,
    }
}

const CONFIG: &str = "# my file\n[drivers]\nuser_packs = true # for the lamp\nenable = [\"kept_pack\"]\n\n[hid]\ndebounce_ms = 300\n";

fn rig() -> Rig {
    rig_with(HostMode::Run, CONFIG)
}

fn client() -> ClientInfo {
    ClientInfo {
        name: "test".to_owned(),
        kind: ClientKind::Cli,
        connection: 1,
    }
}

impl Rig {
    fn ask(&self, r: Request) -> Result<Response> {
        self.engine
            .handle_as(&client(), CallerPrivilege::ELEVATED, r)
    }

    fn set(&self, name: &str, enabled: bool) -> Result<DriversSetResult> {
        match self.ask(Request::DriversSet(DriversSetParams {
            name: name.to_owned(),
            enabled,
        }))? {
            Response::DriversSet(r) => Ok(r),
            other => panic!("{other:?}"),
        }
    }

    fn try_pack(&self, text: &str) -> Result<PackResult> {
        match self.ask(Request::PacksTry(PacksTryParams {
            content: text.to_owned(),
        }))? {
            Response::Pack(r) => Ok(r),
            other => panic!("{other:?}"),
        }
    }

    fn keep(&self, id: &str) -> Result<PackResult> {
        match self.ask(Request::PacksKeep(PackIdParams { id: id.to_owned() }))? {
            Response::Pack(r) => Ok(r),
            other => panic!("{other:?}"),
        }
    }

    fn remove(&self, id: &str) -> Result<PacksRemoveResult> {
        match self.ask(Request::PacksRemove(PackIdParams { id: id.to_owned() }))? {
            Response::PacksRemove(r) => Ok(r),
            other => panic!("{other:?}"),
        }
    }

    fn packs(&self) -> Vec<(String, PackState)> {
        match self.ask(Request::PacksList(PacksListParams {})) {
            Ok(Response::PacksList(r)) => r.packs.into_iter().map(|p| (p.id, p.state)).collect(),
            other => panic!("{other:?}"),
        }
    }

    fn status(&self, pid: u16) -> Option<DeviceStatus> {
        self.engine.device(&lamp(pid)).map(|(_, s)| s.status)
    }

    fn light(&self, pid: u16, color: &str) {
        self.ask(Request::StateSetColor(SetColorParams {
            selector: lamp(pid).to_string(),
            color: color.to_owned(),
            brightness: None,
            wait: Some(false),
        }))
        .expect("set color");
    }

    fn sent(&self, pid: u16) -> Vec<Vec<u8>> {
        lock(&self.written)
            .get(&format!("1234:{pid:04x}"))
            .cloned()
            .unwrap_or_default()
    }

    fn config(&self) -> String {
        std::fs::read_to_string(self.root.join("config.toml")).expect("config")
    }
}

fn lamp(pid: u16) -> DeviceId {
    DeviceId::new("hid", 0x1234, pid, "test").expect("id")
}

fn eventually(what: &str, check: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !check() {
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn switching_a_driver_reopens_only_its_devices_and_keeps_the_config_comments() {
    let r = rig();
    assert_eq!(r.status(KEPT), Some(DeviceStatus::Ok));
    r.try_pack(&pack_text("new_pack", LAMP, 2)).expect("try");
    let other = r
        .engine
        .read_devices()
        .get(&lamp(LAMP))
        .cloned()
        .expect("open");

    let off = r.set("kept_pack", false).expect("off");
    assert!(off.previous && !off.driver.enabled);
    assert_eq!(off.driver.devices.len(), 1);
    assert_eq!(r.status(KEPT), Some(DeviceStatus::Unsupported));
    let hint = r.engine.device(&lamp(KEPT)).and_then(|(_, s)| s.hint);
    assert!(
        hint.is_some_and(|h| h.contains("orlum driver enable kept_pack")),
        "the hint names the command"
    );
    assert_eq!(
        r.config(),
        CONFIG.replace("[\"kept_pack\"]\n", "[]\ndisable = [\"kept_pack\"]\n")
    );

    let on = r.set("kept_pack", true).expect("on");
    assert!(!on.previous && on.driver.enabled);
    assert_eq!(r.status(KEPT), Some(DeviceStatus::Ok));
    assert_eq!(
        r.config(),
        CONFIG.replace("\"kept_pack\"]\n", "\"kept_pack\"]\ndisable = []\n")
    );

    // The other lamp kept its handle all the time.
    let same = r
        .engine
        .read_devices()
        .get(&lamp(LAMP))
        .cloned()
        .expect("open");
    assert!(Arc::ptr_eq(&other, &same));
}

#[test]
fn every_driver_is_on_by_default_and_can_be_switched_off() {
    let r = rig_with(HostMode::Run, "");
    assert_eq!(r.status(KEPT), Some(DeviceStatus::Ok));
    r.set("kept_pack", false).expect("off");
    assert_eq!(r.status(KEPT), Some(DeviceStatus::Unsupported));
    assert!(r.config().contains("disable = [\"kept_pack\"]"));
    r.set("lamparray", false).expect("off");
    assert!(
        r.config()
            .contains("disable = [\"kept_pack\", \"lamparray\"]")
    );
    r.set("kept_pack", true).expect("on");
    assert_eq!(r.status(KEPT), Some(DeviceStatus::Ok));
    // Chosen by name, it goes before other untested drivers.
    assert!(r.config().contains("enable = [\"kept_pack\"]"));
}

#[test]
fn a_device_names_its_driver_and_says_when_it_is_switched_off() {
    let r = rig();
    let summary = || {
        let Ok(Response::DevicesList(list)) =
            r.ask(Request::DevicesList(DevicesListParams::default()))
        else {
            panic!("list");
        };
        let found = list.devices.into_iter().find(|d| d.id == lamp(KEPT));
        found.expect("listed")
    };
    assert_eq!(summary().driver.as_deref(), Some("kept_pack"));
    assert!(!summary().switched_off);
    r.set("kept_pack", false).expect("off");
    assert_eq!(summary().driver.as_deref(), Some("kept_pack"));
    assert!(summary().switched_off && summary().experimental);
    r.set("kept_pack", true).expect("on");
    assert!(!summary().switched_off);
}

#[test]
fn switching_a_pack_on_trial_off_ends_the_trial() {
    let r = rig();
    r.try_pack(&pack_text("new_pack", LAMP, 2)).expect("try");
    let before = r.config();
    r.set("new_pack", true)
        .expect_err("on already, and not a setting");
    let off = r.set("new_pack", false).expect("off");
    assert!(off.previous && !off.driver.enabled);
    assert_eq!(r.status(LAMP), None);
    assert_eq!(r.config(), before, "a trial is never saved");
}

#[test]
fn the_service_uses_the_amd_library_only_when_it_is_named() {
    let on_in = |section: &DriversSection, mode| {
        host_gate(section, mode).allows_named("adlx", Stability::Experimental)
    };
    let mut section = DriversSection::default();
    assert!(on_in(&section, HostMode::Run));
    assert!(
        !on_in(&section, HostMode::Service),
        "it crashes the service"
    );

    let adlx = Known::Part(DriverPart {
        name: "adlx",
        stability: Stability::Experimental,
    });
    plan_switch(&section, HostMode::Service, adlx, true).apply(&mut section);
    assert_eq!(section.enable, ["adlx"]);
    assert!(on_in(&section, HostMode::Service));
    plan_switch(&section, HostMode::Service, adlx, false).apply(&mut section);
    assert_eq!(section, DriversSection::default(), "off is the default");
}

#[test]
fn unknown_drivers_are_not_found_and_the_list_names_the_known_ones() {
    let r = rig();
    let e = r.set("nope", true).expect_err("unknown");
    assert_eq!(e.code(), ErrorCode::NotFound);
    assert_eq!(r.config(), CONFIG);
    let Ok(Response::DriversList(list)) = r.ask(Request::DriversList(DriversListParams {})) else {
        panic!("list");
    };
    let find = |n: &str| list.drivers.iter().find(|d| d.name == n).expect("listed");
    assert!(find("kept_pack").enabled);
    assert_eq!(find("kept_pack").devices.len(), 1);
    assert!(find("lamparray").enabled);
    assert!(find("nzxt_hue2").enabled, "untested, and on by default");
    assert!(
        r.engine
            .capability_list()
            .iter()
            .any(|c| c == capabilities::PACKS)
    );
}

#[test]
fn the_service_refuses_callers_that_are_not_elevated() {
    let r = rig_with(HostMode::Service, CONFIG);
    let content = pack_text("new_pack", LAMP, 2);
    let id = || PackIdParams {
        id: "kept_pack".to_owned(),
    };
    for request in [
        Request::DriversSet(DriversSetParams {
            name: "kept_pack".to_owned(),
            enabled: false,
        }),
        Request::PacksTry(PacksTryParams { content }),
        Request::PacksKeep(id()),
        Request::PacksRemove(id()),
    ] {
        let method = request.method();
        // `handle` is the path without a privilege; both must refuse.
        for e in [
            r.engine.handle(&client(), request.clone()),
            r.engine
                .handle_as(&client(), CallerPrivilege::UNPRIVILEGED, request.clone()),
        ] {
            let e = e.expect_err(method);
            assert_eq!(e.code(), ErrorCode::PermissionDenied, "{method}");
            assert_eq!(e.reason(), Some(orlum_core::reason::NOT_ELEVATED));
        }
    }
    assert_eq!(r.config(), CONFIG);
    assert_eq!(r.packs(), [("kept_pack".to_owned(), PackState::Kept)]);
    assert_eq!(r.status(KEPT), Some(DeviceStatus::Ok));
    assert_eq!(r.status(LAMP), None);
}

#[test]
fn a_trial_drives_the_device_and_leaves_no_trace_when_nobody_keeps_it() {
    let r = rig();
    assert_eq!(r.status(LAMP), None, "no driver knows it");
    let events = r.engine.subscribe(Vec::new(), Box::new(|| {}));
    let t = r.try_pack(&pack_text("new_pack", LAMP, 2)).expect("try");
    assert_eq!(t.pack.state, PackState::Trial);
    assert!(t.pack.enabled);
    assert!(t.pack.seconds_left.is_some_and(|s| s > 590 && s <= 600));
    assert_eq!(t.pack.hash.len(), 64);
    assert!(t.pack.file.is_none());
    assert_eq!(r.status(LAMP), Some(DeviceStatus::Ok));
    assert!(r.sent(LAMP).is_empty(), "opening sends nothing");
    r.light(LAMP, "#0a0b0c");
    eventually("the colour arrives", || {
        r.sent(LAMP).contains(&vec![7, 2, 0x0a, 0x0b, 0x0c])
    });

    // Before its time it goes on; after it, it is gone.
    assert!(!r.engine.end_trial_if_due(Instant::now()));
    assert!(r.engine.end_trial_if_due(Instant::now() + TRIAL));
    assert_eq!(r.status(LAMP), None);
    assert_eq!(r.packs(), [("kept_pack".to_owned(), PackState::Kept)]);
    assert!(!r.root.join("protocols/new_pack.toml").exists());
    assert_eq!(r.config(), CONFIG);
    let seen: Vec<Notification> = std::iter::from_fn(|| events.pop()).collect();
    assert!(
        seen.iter()
            .any(|n| matches!(n, Notification::DeviceRemoved { id } if *id == lamp(LAMP)))
    );
    assert_eq!(
        r.keep("new_pack").expect_err("over").code(),
        ErrorCode::NotFound
    );
}

#[test]
fn a_corrected_pack_replaces_the_one_on_trial() {
    let r = rig();
    r.try_pack(&pack_text("new_pack", LAMP, 2)).expect("try");
    // The same id with other bytes, then another id for the same device.
    r.try_pack(&pack_text("new_pack", LAMP, 3)).expect("again");
    r.light(LAMP, "#010101");
    eventually("the new bytes are used", || {
        r.sent(LAMP).last() == Some(&vec![7, 3, 1, 1, 1])
    });
    r.try_pack(&pack_text("other_pack", LAMP, 4))
        .expect("other");
    assert_eq!(
        r.packs(),
        [
            ("other_pack".to_owned(), PackState::Trial),
            ("kept_pack".to_owned(), PackState::Kept)
        ]
    );
    // A pack that is refused leaves the running trial alone.
    r.try_pack("schema = 1").expect_err("not a pack");
    assert_eq!(r.packs().len(), 2);
    assert_eq!(
        r.remove("other_pack").expect("remove").state,
        PackState::Trial
    );
    assert_eq!(r.status(LAMP), None);
}

#[test]
fn a_kept_pack_is_stored_allowed_and_removable() {
    let r = rig();
    let text = pack_text("new_pack", LAMP, 2);
    r.try_pack(&text).expect("try");
    let open = r
        .engine
        .read_devices()
        .get(&lamp(LAMP))
        .cloned()
        .expect("open");
    let kept = r.keep("new_pack").expect("keep");
    assert_eq!(kept.pack.state, PackState::Kept);
    let file = r.root.join("protocols").join("new_pack.toml");
    assert_eq!(std::fs::read_to_string(&file).expect("file"), text);
    assert_eq!(
        r.config(),
        CONFIG.replace("[\"kept_pack\"]", "[\"kept_pack\", \"new_pack\"]")
    );
    // Keeping does not interrupt the device, and the time limit is gone.
    let same = r
        .engine
        .read_devices()
        .get(&lamp(LAMP))
        .cloned()
        .expect("open");
    assert!(Arc::ptr_eq(&open, &same));
    assert!(!r.engine.end_trial_if_due(Instant::now() + TRIAL * 2));
    assert_eq!(
        r.keep("new_pack").expect_err("twice").code(),
        ErrorCode::AlreadyExists
    );
    // A restart loads it again.
    let (after, _) = crate::config::load_str(&r.config());
    assert!(after.drivers.user_packs);
    let (packs, problems) = orlum_drivers::hid::pack::load_user_dir(&r.root.join("protocols"));
    assert!(problems.is_empty(), "{problems:?}");
    assert!(packs.iter().any(|p| p.id == "new_pack"));

    assert_eq!(r.remove("new_pack").expect("remove").state, PackState::Kept);
    assert!(!file.exists());
    assert_eq!(r.config(), CONFIG);
    assert_eq!(r.status(LAMP), None);
    assert_eq!(r.status(KEPT), Some(DeviceStatus::Ok));
    assert_eq!(
        r.remove("nzxt_hue2").expect_err("built in").code(),
        ErrorCode::NotFound
    );
}

#[test]
fn a_pack_is_refused_before_anything_is_sent() {
    let r = rig();
    let good = pack_text("new_pack", LAMP, 2);
    let refused = |text: &str, code: ErrorCode, says: &str| {
        let e = r.try_pack(text).expect_err(says);
        assert_eq!(e.code(), code, "{e}");
        let all = format!("{} {}", e.message(), e.hint().unwrap_or_default());
        assert!(all.contains(says), "{all}");
    };
    // Its own test vectors fail.
    refused(
        &good.replace("07 02 01", "07 02 ff"),
        ErrorCode::InvalidParams,
        "packet 0 differs",
    );
    // A bootloader, also when another device of the pack is connected.
    refused(
        &format!(
            "{good}\n[[device]]\nname = \"DFU\"\nkind = \"other\"\nvid = 0x0483\npid = 0xdf11\nzones = [{{ name = \"Lamp\", leds = 1 }}]\n"
        ),
        ErrorCode::InvalidParams,
        "bootloader",
    );
    // Devices that already work: with a user pack, and with a verified driver.
    refused(
        &pack_text("new_pack", KEPT, 2),
        ErrorCode::AlreadyExists,
        "driver 'kept_pack'",
    );
    refused(
        &pack_text("new_pack", 3, 2).replace("0xff00", "0x59"),
        ErrorCode::AlreadyExists,
        "driver 'lamparray'",
    );
    // A name that is taken, and a device that is not there.
    refused(
        &good.replace("\"new_pack\"", "\"nzxt_hue2\""),
        ErrorCode::AlreadyExists,
        "another id",
    );
    refused(
        &pack_text("new_pack", 9, 2),
        ErrorCode::NotFound,
        "1234:0009",
    );
    assert!(lock(&r.written).is_empty());
    assert_eq!(r.packs(), [("kept_pack".to_owned(), PackState::Kept)]);
    assert_eq!(r.config(), CONFIG);
}

#[test]
fn a_switched_off_driver_is_suggested() {
    let r = rig();
    r.set("kept_pack", false).expect("off");
    let t = r.try_pack(&pack_text("new_pack", KEPT, 2)).expect("try");
    let hints: Vec<_> = t
        .warnings
        .iter()
        .filter_map(|w| w.hint.as_deref())
        .collect();
    assert!(
        hints
            .iter()
            .any(|h| h.contains("orlum driver enable kept_pack")),
        "{hints:?}"
    );
    assert_eq!(r.status(KEPT), Some(DeviceStatus::Ok));
}

#[test]
fn an_undeclared_report_is_a_hint_and_not_a_refusal() {
    let r = rig();
    let text = pack_text("new_pack", LAMP, 2)
        .replace("len = 5", "len = 65")
        .replace("01 02 03\"", "01 02 03 ..\"");
    let t = r.try_pack(&text).expect("try");
    let w = t
        .warnings
        .iter()
        .find(|w| w.code == "undeclared_report")
        .expect("warned");
    assert!(w.message.contains("0x07 and 65 bytes"), "{w:?}");
    assert_eq!(r.status(LAMP), Some(DeviceStatus::Ok));
    r.light(LAMP, "#010203");
    eventually("the report is sent as written", || {
        r.sent(LAMP).last().is_some_and(|p| p.len() == 65)
    });
}

#[test]
fn a_pack_takes_a_device_from_an_untested_driver_that_is_on_by_default() {
    let r = rig_with(HostMode::Run, "");
    assert_eq!(r.status(KEPT), Some(DeviceStatus::Ok));
    let t = r.try_pack(&pack_text("new_pack", KEPT, 2)).expect("try");
    assert!(
        t.warnings
            .iter()
            .any(|w| w.code == "driver_replaced" && w.message.contains("'kept_pack'"))
    );
    let driver = |name: &str| {
        r.engine
            .read_devices()
            .get(&lamp(KEPT))
            .is_some_and(|d| d.driver == name)
    };
    assert!(driver("new_pack"));
    r.remove("new_pack").expect("remove");
    assert!(driver("kept_pack"), "it returns");
    let Ok(Response::DevicesList(list)) = r.ask(Request::DevicesList(DevicesListParams::default()))
    else {
        panic!("list");
    };
    assert!(
        list.devices
            .iter()
            .any(|d| d.id == lamp(KEPT) && d.experimental),
        "clients can mark it"
    );
}

#[test]
fn packs_need_a_daemon_that_stays() {
    let r = rig_with(HostMode::Standalone, CONFIG);
    let e = r
        .try_pack(&pack_text("new_pack", LAMP, 2))
        .expect_err("standalone");
    assert_eq!(e.code(), ErrorCode::Unsupported);
    assert!(
        !r.engine
            .capability_list()
            .iter()
            .any(|c| c == capabilities::PACKS)
    );
}
