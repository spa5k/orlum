// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Testing
@testable import OrlumAppCore
@testable import OrlumKit

private func number(_ key: String, _ def: Double, _ lo: Double, _ hi: Double, _ step: Double = 0.1) -> ParamSpec {
    ParamSpec(key: key, label: key, defaultValue: .number(def), kind: .number(min: lo, max: hi, step: step, unit: nil))
}

@Suite("Effect words")
struct EffectWordsTests {
    @Test func periodSliderCentresOnTheDefault() {
        let period = number(EffectSpeed.periodKey, 5, 0.5, 30)
        #expect(EffectSpeed.value(at: 50, for: period) == 5)
        #expect(EffectSpeed.value(at: 0, for: period) == 20)
        #expect(EffectSpeed.value(at: 100, for: period) == 1.25)
        #expect(EffectSpeed.describe(EffectSpeed.position(of: 5, for: period), for: period) == "Medium")
    }

    @Test func frequencySliderStartsStill() {
        let speed = number(EffectSpeed.frequencyKey, 0, 0, 2, 0.05)
        #expect(EffectSpeed.value(at: 0, for: speed) == 0)
        #expect(EffectSpeed.value(at: 100, for: speed) == 0.5)
        #expect(EffectSpeed.position(of: 0, for: speed) == 0)
        #expect(EffectSpeed.describe(0, for: speed) == "Still")
    }

    @Test func positionsRoundTrip() {
        let period = number(EffectSpeed.periodKey, 4, 0.1, 100)
        for position in stride(from: 0.0, through: 100, by: 10) {
            #expect(EffectSpeed.position(of: EffectSpeed.value(at: position, for: period), for: period) == position)
        }
    }

    @Test func valuesAreClampedToTheSpec() {
        let spec = number(EffectSpeed.periodKey, 4, 3, 6)
        #expect(EffectSpeed.value(at: 0, for: spec) == 6)
        #expect(EffectSpeed.value(at: 100, for: spec) == 3)
        #expect(EffectSpeed.position(of: 600, for: spec) == 0)
    }

    @Test func settingTitles() {
        #expect(EffectWords.setting(number(EffectSpeed.periodKey, 1, 1, 2)).title == "Speed")
        #expect(EffectWords.setting(number("min_level", 0, 0, 1)).title == "How dark it gets")
        #expect(EffectWords.setting(ParamSpec(key: "sparkle_rate", label: "Sparkle", defaultValue: .number(1), kind: .bool)).title == "Sparkle")
        #expect(EffectWords.setting(ParamSpec(key: "sparkle_rate", label: "", defaultValue: .number(1), kind: .bool)).title == "Sparkle rate")
        #expect(EffectWords.option("right") == "To the right")
        #expect(EffectWords.option("counter_clockwise") == "Counter clockwise")
    }

    @Test func namesAndOrder() {
        let effects = [EffectInfo(id: "zap", name: "Zap"), EffectInfo(id: "gradient", name: "Gradient"), EffectInfo(id: "static", name: "Static")]
        #expect(EffectWords.sorted(effects).map(\.id) == ["static", "gradient", "zap"])
        #expect(EffectWords.name("rainbow-wave") == "Rainbow wave")
        #expect(EffectWords.name("zap", effects: effects) == "Zap")
        #expect(EffectWords.name("new-thing") == "New thing")
        #expect(EffectWords.hasOwnColours("fire") && !EffectWords.hasOwnColours("breathing"))
    }
}

@Suite("Profile words")
struct ProfileWordsTests {
    let four = ["work", "evening", "gaming", "off"]

    @Test func move() {
        #expect(ProfileWords.move(four, "evening", by: -1) == ["evening", "work", "gaming", "off"])
        #expect(ProfileWords.move(four, "evening", by: 1) == ["work", "gaming", "evening", "off"])
        #expect(ProfileWords.move(four, "work", by: -1) == nil)
        #expect(ProfileWords.move(four, "off", by: 1) == nil)
        #expect(ProfileWords.move(four, "party", by: 1) == nil)
    }

    @Test func orderChangesOnlyForThoseThatDiffer() {
        let changes = ProfileWords.orderChanges(["work", "evening", "gaming"], current: ["work": 10, "evening": 30, "gaming": nil])
        #expect(changes.map(\.name) == ["evening", "gaming"])
        #expect(changes.map(\.order) == [20, 30])
    }

    @Test func sameName() {
        let profiles = [ProfileSummary(name: "movie-night", displayName: "Movie night"), ProfileSummary(name: "work")]
        #expect(ProfileWords.sameName("  movie NIGHT ", in: profiles) == "movie-night")
        #expect(ProfileWords.sameName("Movie night", in: profiles, except: "movie-night") == nil)
        #expect(ProfileWords.sameName("Work", in: profiles) == "work")
        #expect(ProfileWords.sameName("Party", in: profiles) == nil)
        #expect(ProfileWords.sameName("   ", in: profiles) == nil)
    }

    @Test func notOn() {
        #expect(ProfileWords.notOn([]) == "")
        #expect(ProfileWords.notOn(["Aula F75"]) == "Not on Aula F75")
        #expect(ProfileWords.notOn(["Aula F75", "Desk strip"]) == "Not on Aula F75 or Desk strip")
        #expect(ProfileWords.notOn(["a", "b", "c"]) == "Not on 3 devices")
    }

    @Test func namesFromDisplayNames() {
        #expect(ProfileWords.name(for: "Movie night") == "movie-night")
        #expect(ProfileWords.name(for: "  Rock & Roll!! ") == "rock-roll")
        #expect(ProfileWords.name(for: "Movie night", taken: ["movie-night", "movie-night-2"]) == "movie-night-3")
        #expect(ProfileWords.name(for: "🎉") == "profile")
        #expect(ProfileWords.name(for: "Café") == "caf")
        #expect(ProfileWords.isValidName(ProfileWords.name(for: String(repeating: "long name ", count: 20))))
    }

    @Test func nameRules() {
        #expect(ProfileWords.isValidName("evening"))
        #expect(ProfileWords.isValidName("9-to_5"))
        #expect(!ProfileWords.isValidName("-evening"))
        #expect(!ProfileWords.isValidName("_x"))
        #expect(!ProfileWords.isValidName("Evening"))
        #expect(!ProfileWords.isValidName(""))
        #expect(!ProfileWords.isValidName(String(repeating: "a", count: 65)))
        #expect(ProfileWords.isValidName(String(repeating: "a", count: 64)))
    }

    @Test func ordered() {
        let list = [ProfileSummary(name: "c"), ProfileSummary(name: "b", order: 20), ProfileSummary(name: "a", order: 10),
                    ProfileSummary(name: "bad", valid: false)]
        #expect(ProfileWords.ordered(list).map(\.name) == ["a", "b", "c"])
    }

    @Test func displayNameRules() {
        #expect(ProfileWords.checkDisplayName("  Evening ") == "Evening")
        #expect(ProfileWords.checkDisplayName("   ") == nil)
        #expect(ProfileWords.checkDisplayName(String(repeating: "x", count: 49)) == nil)
        #expect(ProfileWords.checkDisplayName("a\u{7}b") == nil)
    }
}

@Suite("Device and overview words")
struct DeviceWordsTests {
    private func device(_ kind: DeviceKind, _ name: String, status: DeviceStatus = .ok, id: String = "virtual:0:0:x") -> DeviceSummary {
        DeviceSummary(id: id, kind: kind, name: name, status: status)
    }

    @Test func kinds() {
        #expect(KindWords.title(.ledStrip) == "Light strip")
        #expect(KindWords.noun(.gpu) == "graphics card")
        #expect(KindWords.symbol(.keyboard) == "keyboard")
        #expect(KindWords.symbol(.mouse) == "computermouse")
        #expect(KindWords.symbol(.headset) == "headphones")
        #expect(KindWords.symbol(.microphone) == "mic")
        #expect(KindWords.symbol(.dram) == "memorychip")
        #expect(KindWords.title(.unknown("hover_board")) == "Hover board")
        #expect(KindWords.order(.mouse) < KindWords.order(.keyboard))
        #expect(KindWords.order(.keyboard) < KindWords.order(.ledStrip))
        #expect(KindWords.order(.other) < KindWords.order(.unknown("x")))
    }

    @Test func rows() {
        #expect(DeviceWords.row(for: device(.keyboard, "Aula F75")) == DeviceRowWords(line: "Keyboard", tone: .normal))
        #expect(DeviceWords.row(for: device(.ledStrip, "Desk strip")) == DeviceRowWords(line: nil, tone: .normal))
        #expect(DeviceWords.row(for: device(.mouse, "G502", status: .offline, id: "hid:046d:c08b:1")) == DeviceRowWords(line: "Asleep, move it", tone: .resting))
        #expect(DeviceWords.row(for: device(.mouse, "G502", status: .offline)).tone == .resting)
        #expect(DeviceWords.row(for: device(.keyboard, "K", status: .accessDenied)).tone == .problem)
        #expect(DeviceWords.row(for: device(.keyboard, "K", status: .unsupported)) == DeviceRowWords(line: "Orlum can't control it yet", tone: .resting))
    }

    @Test func statusHeaderKeepsTheDaemonHint() {
        var d = device(.keyboard, "K", status: .accessDenied)
        d.hint = "allow Orlum in System Settings › Privacy & Security › Input Monitoring"
        let words = DeviceWords.status(for: d)
        #expect(words?.title == "Permission needed")
        #expect(words?.hint == d.hint)
        #expect(DeviceWords.status(for: device(.keyboard, "K")) == nil)
    }

    @Test func names() {
        #expect(DeviceWords.displayName("hid:046d:c08b:1", kind: .mouse) == "Mouse")
        #expect(DeviceWords.displayName("hid:x", kind: .other) == "Unknown device")
        #expect(DeviceWords.friendlyName(own: "Aula F75 (2.4G receiver)", product: nil) == "Aula F75")
        #expect(DeviceWords.friendlyName(own: "Aula Keyboard", product: "Aula F75") == "Aula F75")
        #expect(DeviceWords.friendlyName(own: "SteelSeries Aerox 3", product: "Aerox 3") == "SteelSeries Aerox 3")
    }

    @Test func ages() {
        let now = Date(timeIntervalSince1970: 100_000)
        #expect(DeviceWords.age(now.addingTimeInterval(-10), now: now) == "just now")
        #expect(DeviceWords.age(now.addingTimeInterval(-300), now: now) == "5 min ago")
        #expect(DeviceWords.age(now.addingTimeInterval(-7200), now: now) == "2 h ago")
        #expect(DeviceWords.age(now.addingTimeInterval(-90000), now: now) == "1 d ago")
    }

    @Test func rescan() {
        #expect(DeviceWords.rescanResult(added: 1, opening: 0, removed: 2, total: 3) == "Found 1 new device, 2 devices are no longer connected.")
        #expect(DeviceWords.rescanResult(added: 0, opening: 0, removed: 0, total: 3) == "Nothing new was found. Everything connected is listed.")
        #expect(DeviceWords.rescanResult(added: 0, opening: 0, removed: 0, total: 0) == "Nothing new was found.")
    }

    @Test func overviewStatusLine() {
        #expect(OverviewWords.statusLine(devices: 0, needsAttention: 0) == "Welcome to Orlum")
        #expect(OverviewWords.statusLine(devices: 1, needsAttention: 0) == "1 device · everything is working")
        #expect(OverviewWords.statusLine(devices: 3, needsAttention: 1) == "3 devices · 1 thing needs attention")
        #expect(OverviewWords.statusLine(devices: 3, needsAttention: 2) == "3 devices · 2 things need attention")
    }

    @Test func overviewLights() {
        #expect(OverviewWords.lights(looks: [], lit: 2, profile: nil) == ("Lights off", ""))
        #expect(OverviewWords.lights(looks: ["Rainbow wave", "Rainbow wave"], lit: 2, profile: nil) == ("Rainbow wave", "On both devices"))
        #expect(OverviewWords.lights(looks: ["Red", "Blue", "Red"], lit: 3, profile: "Evening") == ("Evening", "Different looks on all 3 devices"))
        #expect(OverviewWords.lights(looks: ["Red"], lit: 3, profile: nil) == ("Red", "On 1 of 3 devices"))
    }

    @Test func attention() {
        #expect(OverviewWords.deviceItem(name: "K", status: .ok, asleep: false) == nil)
        #expect(OverviewWords.deviceItem(name: "K", status: .offline, asleep: true) == nil)
        #expect(OverviewWords.deviceItem(name: "K", status: .accessDenied, asleep: false)?.action == "Open")
        #expect(OverviewWords.isLowBattery(level: 10, charging: false))
        #expect(!OverviewWords.isLowBattery(level: 10, charging: true))
        #expect(!OverviewWords.isLowBattery(level: 50, charging: nil))
        #expect(OverviewWords.conflictItem(apps: ["OpenRGB", "iCUE", "G HUB"])?.title == "OpenRGB, iCUE and 1 more are running")
    }

    @Test func looks() {
        #expect(LookWords.describe(nil) == "Not set by Orlum")
        #expect(LookWords.describe(.off) == "Off")
        #expect(LookWords.describe(.staticColors(["#FF0000"])) == "Red")
        #expect(LookWords.describe(.staticColors(["#fff1dc"])) == "Warm white")
        #expect(LookWords.describe(.staticColors(["#ff0000", "#0000ff"])) == "Several colours")
        #expect(LookWords.describe(.effect(id: "rainbow-wave", params: [:])) == "Rainbow wave")
    }
}

@Suite("Property and diagnostics words")
struct PropertyWordsTests {
    @Test func formatting() {
        let dpi = PropertySpec(id: "pointer.dpi", group: .pointer, label: "DPI", type: .number, unit: .dpi)
        #expect(PropertyWords.format(.number(1600), spec: dpi) == "1600 dpi")
        let pct = PropertySpec(id: "battery.level", group: .battery, label: "Battery", type: .number, unit: .percent)
        #expect(PropertyWords.format(.number(67), spec: pct) == "67%")
        #expect(PropertyWords.format(.number(48.25), spec: PropertySpec(id: "temp.cpu", group: .sensors, label: "CPU", type: .number, unit: .celsius)) == "48.2\u{00A0}°C")
        let rate = PropertySpec(id: "pointer.polling_rate_hz", group: .pointer, label: "Rate", type: .enumeration,
                                options: [PropertyOption(value: "1000", label: "1000 Hz")])
        #expect(PropertyWords.format(.string("1000"), spec: rate) == "1000 Hz")
        #expect(PropertyWords.format(.bool(true), spec: rate) == "On")
        #expect(PropertyWords.format(nil, spec: rate) == "")
    }

    @Test func titles() {
        let dpi = PropertySpec(id: "pointer.dpi", group: .pointer, label: "DPI", type: .number)
        #expect(PropertyWords.describe(dpi, kind: .mouse).title == "Pointer speed")
        let off = PropertySpec(id: "power.auto_off_minutes", group: .power, label: "Auto off", type: .number)
        #expect(PropertyWords.describe(off, kind: .mouse).title == "Go to sleep when not used")
        #expect(PropertyWords.describe(off, kind: .headset).title == "Turn off when not used")
        let other = PropertySpec(id: "x.y", group: .unknown("x"), label: "Glow", type: .bool)
        #expect(PropertyWords.describe(other, kind: .mouse).title == "Glow")
    }

    @Test func sectionsInAStableOrder() {
        let mouse = Sample.devices[1]
        let sections = DeviceSectionPlanner.sections(for: mouse)
        #expect(sections.map(\.kind) == [.pointer, .battery, .power, .lighting])
        let keyboard = Sample.devices[0]
        #expect(DeviceSectionPlanner.sections(for: keyboard).map(\.kind) == [.lighting])
        #expect(DeviceSectionPlanner.sections(for: Sample.devices[3]).isEmpty)
        // A device without lights shows its read-only status readings in Status.
        var noLights = mouse
        noLights.zones = []
        #expect(DeviceSectionPlanner.sections(for: noLights).first?.kind == .status)
        // Unknown groups go to Other Settings.
        var odd = keyboard
        odd.properties = [PropertySpec(id: "x", group: .unknown("x"), label: "X", access: .readWrite, type: .bool)]
        #expect(DeviceSectionPlanner.sections(for: odd).map(\.kind) == [.lighting, .other])
        // Unavailable sensor readings without a value are left out.
        var sensor = keyboard
        sensor.properties = [PropertySpec(id: "temp.cpu", group: .sensors, label: "CPU", type: .number)]
        #expect(DeviceSectionPlanner.sections(for: sensor, unavailable: ["temp.cpu"]).map(\.kind) == [.lighting])
    }

    @Test func diagnostics() {
        #expect(DiagnosticsWords.summary(connected: false, version: "1", warnings: 0) == "Not connected")
        #expect(DiagnosticsWords.summary(connected: true, version: "0.1.0", warnings: 1) == "Running, version 0.1.0 · 1 warning")
        #expect(DiagnosticsWords.deviceCounts(DeviceCounts(total: 6, byStatus: ["ok": 6])) == "6, all working")
        #expect(DiagnosticsWords.deviceCounts(DeviceCounts(total: 6, byStatus: ["ok": 5, "offline": 1])) == "6: 5 working, 1 offline")
        #expect(DiagnosticsWords.deviceCounts(DeviceCounts(total: 0)) == "None")
        #expect(DiagnosticsWords.attribution("mcp:claude-code") == "claude-code (AI tool)")
        #expect(DiagnosticsWords.uptime(seconds: 42) == "42 s")
        #expect(DiagnosticsWords.uptime(seconds: 3725) == "1 h 2 min")
        #expect(DiagnosticsWords.uptime(seconds: 90000) == "1 d 1 h")
        #expect(DiagnosticsWords.mode("run") == "Background agent")
        #expect(DiagnosticsWords.date("2026-01-01T00:00:41Z") != nil)
        #expect(DiagnosticsWords.date("2026-01-01T00:00:41.123Z") != nil)
    }

    @Test func serviceProblems() {
        #expect(ServiceProblem.describe(.connected(HelloResult(daemonVersion: "1", capabilities: [])), agentInstalled: true, instance: nil) == nil)
        #expect(ServiceProblem.describe(.connecting, agentInstalled: false, instance: nil)?.isWaiting == true)
        let off = ServiceProblem.describe(.unavailable(.unavailable("no socket")), agentInstalled: false, instance: nil)
        #expect(off?.title == "Orlum is turned off")
        #expect(off?.actionLabel == "Turn On Orlum")
        let untrusted = ServiceProblem.describe(.untrusted(.untrusted(serverUID: 502)), agentInstalled: true, instance: nil)
        #expect(untrusted?.kind == .untrusted && untrusted?.action == ServiceProblemAction.none)
        let version = ServiceProblem.describe(.unavailable(OrlumError(code: .unsupported, message: "", reason: "protocol_version")),
                                              agentInstalled: true, instance: nil)
        #expect(version?.kind == .differentVersion)
        let timeout = ServiceProblem.describe(.unavailable(.unavailable("slow", reason: "timeout")), agentInstalled: true, instance: nil)
        #expect(timeout?.kind == .notResponding && timeout?.actionLabel == "Restart Orlum")
        let test = ServiceProblem.describe(.unavailable(.unavailable("no socket")), agentInstalled: false, instance: "dev")
        #expect(test?.kind == .testInstanceMissing)
        #expect(ServiceProblem.details(.unavailable("no socket", hint: "turn on"), socket: "/s").contains("daemon_unavailable\nno socket\nturn on\nSocket: /s"))
    }

    @Test func colourNames() {
        #expect(ColourNames.name(of: "#00ff00") == "Green")
        #expect(ColourNames.name(of: "#ffffff") == "White")
        #expect(ColourNames.name(of: "#000000") == "Black")
        #expect(ColourNames.name(of: "#ff7a00") == "Orange")
        #expect(ColourNames.name(of: "nope") == nil)
    }
}
