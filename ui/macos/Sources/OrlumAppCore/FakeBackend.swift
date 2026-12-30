// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import OrlumKit

/// An in-memory daemon for SwiftUI previews and tests. It behaves like `orlumd run --virtual`: changes are applied
/// to its own state and announced with the same notifications a daemon sends.
public actor FakeOrlumBackend: OrlumBackend {
    /// Every call, as `method selector-or-name`, for tests.
    public private(set) var calls: [String] = []

    private var devices: [DeviceSummary]
    private var states: [String: DeviceState]
    private var activeProfile: String?
    private var profileList: [ProfileSummary]
    private var readyMadeList: [ReadyMadeProfile]
    private var effectList: [EffectInfo]
    private var propertyValues: [String: [String: ParamValue]]
    private var failures: [String: OrlumError] = [:]
    private var deviceFailures: [String: String] = [:]
    private var connected: Bool
    private let broadcaster = EventBroadcaster()
    private let hello = HelloResult(protocol: 1, daemonVersion: "0.1.0", capabilities: [
        Capability.devices, Capability.stateStatic, Capability.stateMode, Capability.stateOff, Capability.stateEffect,
        Capability.effects, Capability.profiles, Capability.events, Capability.conflicts, Capability.properties,
        Capability.profileMeta, Capability.readyMadeProfiles,
    ])

    /// A fake with the sample devices, effects and profiles (``Sample``). `connected` false starts it "turned off".
    public init(connected: Bool = true) {
        devices = Sample.devices
        states = Dictionary(uniqueKeysWithValues: Sample.devices.map {
            ($0.id, DeviceState(id: $0.id, source: $0.hasLights ? .staticColors(Array(repeating: "#ff7a00", count: $0.ledCount)) : nil,
                                brightness: 1, status: $0.status))
        })
        activeProfile = nil
        profileList = Sample.profiles
        readyMadeList = Sample.readyMade
        effectList = Sample.effects
        propertyValues = Sample.propertyValues
        self.connected = connected
    }

    // MARK: Test and preview controls

    /// Makes the next call of `method` fail with `error`.
    public func failNext(_ method: String, with error: OrlumError) { failures[method] = error }

    /// Makes `deviceId` report `failed` in mutation results.
    public func failDevice(_ deviceId: String, message: String) { deviceFailures[deviceId] = message }

    /// Simulates the daemon going away (`false`) or coming back (`true`).
    public func setConnected(_ on: Bool) {
        connected = on
        broadcaster.send(.state(on ? .connected(hello) : .unavailable(.unavailable("the Orlum daemon is not running (fake)"))))
    }

    /// Simulates plugging a device in.
    public func plugIn(_ device: DeviceSummary) {
        devices.removeAll { $0.id == device.id }
        devices.append(device)
        states[device.id] = DeviceState(id: device.id, source: nil, brightness: 1, status: device.status)
        broadcaster.send(.notification(.deviceAdded(device)))
    }

    /// Simulates unplugging a device.
    public func unplug(_ id: String) {
        devices.removeAll { $0.id == id }
        states[id] = nil
        broadcaster.send(.notification(.deviceRemoved(id: id)))
    }

    /// Simulates another client changing a device (sends `state.changed`).
    public func changeElsewhere(_ id: String, source: Source?, brightness: Double = 1) {
        states[id]?.source = source
        states[id]?.brightness = brightness
        activeProfile = nil
        broadcaster.send(.notification(.stateChanged(id: id, source: source, brightness: brightness)))
    }

    /// Sends any notification, including ones the app does not know about.
    public func send(_ notification: OrlumNotification) { broadcaster.send(.notification(notification)) }

    /// Clears the call log.
    public func clearCalls() { calls.removeAll() }

    // MARK: OrlumBackend

    public nonisolated func events() -> AsyncStream<ConnectionEvent> { broadcaster.stream() }

    public func start() {
        broadcaster.send(.state(connected ? .connected(hello) : .unavailable(.unavailable("the Orlum daemon is not running (fake)"))))
    }

    public func stop() { broadcaster.send(.state(.idle)) }

    public func retryNow() {
        if connected { broadcaster.send(.state(.connected(hello))) }
    }

    public func setWantsVolatileReadings(_ on: Bool) { calls.append("events.subscribe volatile=\(on)") }

    // MARK: OrlumAPI

    private func begin(_ method: String, _ detail: String = "") throws {
        calls.append(detail.isEmpty ? method : "\(method) \(detail)")
        guard connected else { throw OrlumError.unavailable("not connected to Orlum") }
        if let error = failures.removeValue(forKey: method) { throw error }
    }

    public func status() async throws -> DaemonStatus {
        try begin("daemon.status")
        var byStatus: [String: Int] = [:]
        for d in devices { byStatus[d.status.wireName, default: 0] += 1 }
        return DaemonStatus(daemonVersion: hello.daemonVersion, pid: 4242, mode: "run", startedAt: "2026-12-18T09:00:00Z",
                            uptimeSeconds: 3725, dataDir: "~/Library/Application Support/Orlum",
                            logDir: "~/Library/Application Support/Orlum/logs", devices: DeviceCounts(total: devices.count, byStatus: byStatus),
                            clients: [ConnectedClient(name: "Orlum UI", kind: .ui, connectedAt: "2026-12-18T09:00:05Z"),
                                      ConnectedClient(name: "claude-code", kind: .mcp, connectedAt: "2026-12-18T09:30:00Z")],
                            lastChanges: [LastChange(deviceId: Sample.stripId, client: "mcp:claude-code", method: "state.set_color",
                                                     at: "2026-12-18T09:31:00Z")],
                            warnings: [DaemonWarning(code: "config_unknown_key", message: "config.toml has an unknown key 'colour'",
                                                     hint: "Remove the line or fix its spelling.")])
    }

    public func listDevices(selector: String?) async throws -> [DeviceSummary] {
        try begin("devices.list")
        guard let selector else { return devices }
        let ids = Set(resolve(selector, lightsOnly: false))
        return devices.filter { ids.contains($0.id) }
    }

    public func device(id: String) async throws -> DeviceDetail {
        try begin("devices.get", id)
        guard let d = devices.first(where: { $0.id == id }) else {
            throw OrlumError(code: .notFound, message: "no device '\(id)'")
        }
        let leds = d.zones.map { z in
            ZoneLeds(zone: z.name, leds: (0..<z.ledCount).map { Led(name: "\(z.name) \($0 + 1)", localPos: LedPosition(x: Double($0), y: 0)) })
        }
        let modes = d.modes.map { name in
            ModeInfo(name: name, params: name == "Direct" ? ModeParams()
                : ModeParams(speed: RangeSpec(start: 1, end: 5), brightness: RangeSpec(start: 0, end: 100),
                             colors: RangeSpec(start: 0, end: 2), directions: name == "Wave" ? [.left, .right] : []))
        }
        return DeviceDetail(summary: d, modeParams: modes, zoneLeds: leds)
    }

    public func rescan() async throws -> RescanResult {
        try begin("devices.rescan")
        return RescanResult()
    }

    public func state(selector: String?) async throws -> StateSnapshot {
        try begin("state.get")
        let ids = selector.map { Set(resolve($0, lightsOnly: false)) }
        return StateSnapshot(devices: devices.compactMap { d in ids.map { $0.contains(d.id) } ?? true ? states[d.id] : nil },
                             activeProfile: activeProfile)
    }

    public func setColor(selector: String, color: String, brightness: Double?, wait: Bool?) async throws -> MutationResult {
        try begin("state.set_color", "\(selector) \(color)\(brightness.map { " \($0)" } ?? "")")
        let hex = Hex.normalized(color) ?? "#ffffff"
        return mutate(selector) { id in
            if selector.hasPrefix("zone:") || selector.hasPrefix("led:"),
               let device = self.devices.first(where: { $0.id == id }) {
                // One zone changes: keep the others' colours.
                let zoneName = selector.split(separator: "/").dropFirst().first.map(String.init) ?? ""
                var colors = self.expanded(self.states[id]?.source, count: device.ledCount)
                var offset = 0
                for z in device.zones {
                    if z.name.caseInsensitiveCompare(zoneName) == .orderedSame {
                        for i in offset..<(offset + z.ledCount) { colors[i] = hex }
                    }
                    offset += z.ledCount
                }
                return (.staticColors(colors), brightness)
            }
            // Like the daemon: one colour per light.
            let count = self.devices.first { $0.id == id }?.ledCount ?? 1
            return (.staticColors(Array(repeating: hex, count: max(count, 1))), brightness)
        }
    }

    public func setMode(selector: String, modeName: String, params: ModeSettings?, brightness: Double?, wait: Bool?) async throws -> MutationResult {
        try begin("state.set_mode", "\(selector) \(modeName)")
        return mutate(selector) { _ in (.hardwareMode(name: modeName, params: params ?? ModeSettings()), brightness) }
    }

    public func setEffect(selector: String, effectId: String, params: [String: ParamValue]?, brightness: Double?, wait: Bool?) async throws -> MutationResult {
        try begin("state.set_effect", "\(selector) \(effectId)\(params.map { " " + $0.keys.sorted().map { "\($0)=\(params?[$0]?.description ?? "")" }.joined(separator: ",") } ?? "")")
        guard let effect = effectList.first(where: { $0.id == effectId }) else {
            throw OrlumError(code: .notFound, message: "unknown effect '\(effectId)'")
        }
        var full = EffectWords.defaults(effect)
        for (k, v) in params ?? [:] { full[k] = v }
        return mutate(selector) { _ in (.effect(id: effectId, params: full), brightness) }
    }

    public func off(selector: String, wait: Bool?) async throws -> MutationResult {
        try begin("state.off", selector)
        return mutate(selector) { _ in (.off, nil) }
    }

    public func effects() async throws -> [EffectInfo] {
        try begin("effects.list")
        return effectList
    }

    public func profiles() async throws -> [ProfileSummary] {
        try begin("profiles.list")
        return profileList
    }

    public func loadProfile(name: String, wait: Bool?) async throws -> MutationResult {
        try begin("profiles.load", name)
        guard let p = profileList.first(where: { $0.name == name || $0.displayName == name }) else {
            throw OrlumError(code: .notFound, message: "profile '\(name)' not found")
        }
        let colors = p.preview?.colors ?? ["#ffffff"]
        var outcomes: [DeviceOutcome] = []
        for (i, d) in devices.enumerated() where d.hasLights {
            if let message = deviceFailures[d.id] {
                outcomes.append(DeviceOutcome(id: d.id, outcome: .failed, code: .deviceIO, message: message))
                continue
            }
            let source: Source = p.preview?.lightsOn == false ? .off : .staticColors([colors[i % colors.count]])
            states[d.id]?.source = source
            outcomes.append(DeviceOutcome(id: d.id, outcome: d.status == .ok ? .applied : .deferred))
            broadcaster.send(.notification(.stateChanged(id: d.id, source: source, brightness: states[d.id]?.brightness ?? 1)))
        }
        activeProfile = p.name
        broadcaster.send(.notification(.profileChanged(name: p.name, action: .loaded)))
        return MutationResult(devices: outcomes)
    }

    public func saveProfile(name: String, overwrite: Bool, selector: String?, displayName: String?, icon: String?, order: Int?) async throws -> ProfileSaveResult {
        try begin("profiles.save", "\(name) overwrite=\(overwrite)")
        guard ProfileWords.isValidName(name) else { throw OrlumError(code: .invalidParams, message: "invalid profile name '\(name)'") }
        let exists = profileList.contains { $0.name == name }
        if exists && !overwrite {
            throw OrlumError(code: .alreadyExists, message: "profile '\(name)' already exists",
                             hint: "Pick another name, or replace it: `--force` in the CLI, `overwrite: true` over IPC and MCP.")
        }
        let colors = devices.filter(\.hasLights).compactMap { expanded(states[$0.id]?.source, count: 1).first }
        let old = profileList.first { $0.name == name }
        let summary = ProfileSummary(name: name, modified: "2026-12-18T10:00:00Z", deviceCount: colors.count, valid: true,
                                     displayName: displayName ?? old?.displayName, icon: icon ?? old?.icon,
                                     order: order ?? old?.order ?? ((profileList.compactMap(\.order).max() ?? 0) + 10),
                                     preview: ProfilePreview(colors: colors.isEmpty ? ["#000000"] : colors, lightsOn: !colors.isEmpty))
        profileList.removeAll { $0.name == name }
        profileList.append(summary)
        broadcaster.send(.notification(.profileChanged(name: name, action: .saved)))
        return ProfileSaveResult(name: name, overwritten: exists)
    }

    public func deleteProfile(name: String) async throws {
        try begin("profiles.delete", name)
        guard profileList.contains(where: { $0.name == name }) else { throw OrlumError(code: .notFound, message: "profile '\(name)' not found") }
        profileList.removeAll { $0.name == name }
        if activeProfile == name { activeProfile = nil }
        broadcaster.send(.notification(.profileChanged(name: name, action: .deleted)))
    }

    public func setProfileMeta(name: String, displayName: MetaField<String>, icon: MetaField<String>, order: MetaField<Int>) async throws -> ProfileSummary {
        try begin("profiles.set_meta", name)
        guard let i = profileList.firstIndex(where: { $0.name == name }) else {
            throw OrlumError(code: .notFound, message: "profile '\(name)' not found")
        }
        switch displayName { case .set(let v): profileList[i].displayName = v; case .clear: profileList[i].displayName = nil; case .unchanged: break }
        switch icon { case .set(let v): profileList[i].icon = v; case .clear: profileList[i].icon = nil; case .unchanged: break }
        switch order { case .set(let v): profileList[i].order = v; case .clear: profileList[i].order = nil; case .unchanged: break }
        broadcaster.send(.notification(.profileChanged(name: name, action: .updated)))
        return profileList[i]
    }

    public func readyMadeProfiles() async throws -> [ReadyMadeProfile] {
        try begin("profiles.ready_made")
        return readyMadeList
    }

    public func addProfiles(names: [String], overwrite: Bool) async throws -> ProfileAddResult {
        try begin("profiles.add", names.joined(separator: ","))
        var created: [String] = [], skipped: [String] = []
        for name in names {
            guard let r = readyMadeList.first(where: { $0.name == name }) else {
                throw OrlumError(code: .notFound, message: "no ready-made profile '\(name)'")
            }
            if profileList.contains(where: { $0.name == name }) && !overwrite {
                skipped.append(name)
                continue
            }
            let colors: [String] = switch r.source {
            case .staticColors(let c): c
            case .effect(_, let p): p["colors"].flatMap { if case .colorList(let l) = $0 { l } else { nil } } ?? ["#ff6a00"]
            default: ["#808080"]
            }
            profileList.removeAll { $0.name == name }
            profileList.append(ProfileSummary(name: name, modified: "2026-12-18T10:00:00Z", deviceCount: devices.filter(\.hasLights).count,
                                              valid: true, displayName: r.displayName, icon: r.icon,
                                              order: (profileList.compactMap(\.order).max() ?? 0) + 10,
                                              preview: ProfilePreview(colors: colors, lightsOn: true)))
            created.append(name)
            broadcaster.send(.notification(.profileChanged(name: name, action: .saved)))
        }
        return ProfileAddResult(created: created, skipped: skipped)
    }

    public func subscribe(events: [String]?) async throws -> SubscribeResult {
        try begin("events.subscribe")
        return SubscribeResult(subscribed: events ?? OrlumNotification.allNames)
    }

    public func properties(selector: String?, ids: [String]?) async throws -> [DeviceProperties] {
        try begin("properties.get", selector ?? "all")
        let targets = selector.map { Set(resolve($0, lightsOnly: false)) }
        return devices.filter { !$0.properties.isEmpty && (targets?.contains($0.id) ?? true) }.map { d in
            var values = propertyValues[d.id] ?? [:]
            if let ids { values = values.filter { ids.contains($0.key) } }
            let unavailable = d.properties.map(\.id).filter { values[$0] == nil && (ids?.contains($0) ?? true) }
            return DeviceProperties(id: d.id, values: values, unavailable: unavailable)
        }
    }

    public func setProperties(selector: String, values: [String: ParamValue]) async throws -> MutationResult {
        try begin("properties.set", "\(selector) " + values.keys.sorted().map { "\($0)=\(values[$0]?.description ?? "")" }.joined(separator: ","))
        var outcomes: [DeviceOutcome] = []
        for id in resolve(selector, lightsOnly: false) {
            guard let d = devices.first(where: { $0.id == id }) else { continue }
            for (k, v) in values {
                guard let spec = d.properties.first(where: { $0.id == k }) else {
                    throw OrlumError(code: .notFound, message: "device '\(id)' has no property '\(k)'", reason: "unknown_property")
                }
                guard spec.isWritable else {
                    throw OrlumError(code: .invalidParams, message: "'\(k)' is read-only", reason: ErrorReason.readOnly)
                }
                if let n = v.number, let lo = spec.min, let hi = spec.max, n < lo || n > hi {
                    throw OrlumError(code: .invalidParams, message: "\(k) must be between \(lo) and \(hi)", reason: ErrorReason.outOfRange)
                }
            }
            for (k, v) in values { propertyValues[id, default: [:]][k] = v }
            outcomes.append(DeviceOutcome(id: id, outcome: .applied))
            broadcaster.send(.notification(.propertyChanged(id: id, values: values)))
        }
        return MutationResult(devices: outcomes)
    }

    public func conflicts() async throws -> ConflictsResult {
        try begin("diagnostics.conflicts")
        return ConflictsResult(checkedAt: "2026-12-18T10:00:00Z")
    }

    // MARK: Helpers

    /// The ids a selector matches (`all`, `kind:`, an id, `zone:`, `led:`, `name:`, comma unions).
    private func resolve(_ selector: String, lightsOnly: Bool) -> [String] {
        var ids: [String] = []
        for raw in selector.split(separator: ",") {
            let term = raw.trimmingCharacters(in: .whitespaces)
            let matched: [DeviceSummary]
            if term == "all" {
                matched = devices
            } else if term.hasPrefix("kind:") {
                matched = devices.filter { $0.kind.wireName == term.dropFirst(5) }
            } else if term.hasPrefix("zone:") || term.hasPrefix("led:") {
                let rest = term.drop { $0 != ":" }.dropFirst()
                let id = rest.split(separator: "/").first.map(String.init) ?? ""
                matched = devices.filter { $0.id == id }
            } else if term.hasPrefix("name:") {
                let glob = term.dropFirst(5).lowercased().replacingOccurrences(of: "*", with: "")
                matched = devices.filter { $0.name.lowercased().contains(glob) }
            } else {
                matched = devices.filter { $0.id == term }
            }
            for d in matched where (!lightsOnly || d.hasLights) && !ids.contains(d.id) { ids.append(d.id) }
        }
        return ids
    }

    private func mutate(_ selector: String, _ change: (String) -> (Source, Double?)) -> MutationResult {
        var outcomes: [DeviceOutcome] = []
        for id in resolve(selector, lightsOnly: true) {
            if let message = deviceFailures[id] {
                outcomes.append(DeviceOutcome(id: id, outcome: .failed, code: .deviceIO, message: message))
                continue
            }
            let (source, brightness) = change(id)
            states[id]?.source = source
            if let brightness { states[id]?.brightness = brightness }
            let status = devices.first { $0.id == id }?.status ?? .ok
            outcomes.append(DeviceOutcome(id: id, outcome: status == .ok ? .applied : .deferred))
            broadcaster.send(.notification(.stateChanged(id: id, source: source, brightness: states[id]?.brightness ?? 1)))
        }
        activeProfile = nil
        return MutationResult(devices: outcomes)
    }

    private func expanded(_ source: Source?, count: Int) -> [String] {
        let n = max(count, 1)
        switch source {
        case .staticColors(let c)? where c.count == n: return c
        case .staticColors(let c)? where !c.isEmpty: return Array(repeating: c[0], count: n)
        case .off?: return Array(repeating: "#000000", count: n)
        default: return Array(repeating: "#ffffff", count: n)
        }
    }
}

/// Sample data of the fake: a keyboard, a mouse with `pointer.dpi` and `battery.level`, a light strip with two zones,
/// a keyboard waiting for permission, effects with every parameter type, and profiles.
public enum Sample {
    public static let keyboardId = "virtual:0000:0002:kbd0"
    public static let mouseId = "virtual:0000:0004:mouse0"
    public static let stripId = "virtual:0000:0001:strip0"
    public static let deniedId = "hid:046d:c33f:5a1b2c"

    public static let devices: [DeviceSummary] = [
        DeviceSummary(id: keyboardId, kind: .keyboard, vendor: "Orlum", name: "Virtual Keyboard", location: keyboardId, serial: "kbd0",
                      zones: [ZoneSummary(name: "Keys", shape: .matrix, ledCount: 104)],
                      modes: ["Direct", "Static", "Breathing", "Rainbow", "Wave"],
                      caps: Caps(direct: true, perLed: true, saveToFlash: true, hardwareModes: true), firmwareVersion: "1.2.0"),
        DeviceSummary(id: mouseId, kind: .mouse, vendor: "Orlum", name: "Virtual Mouse", location: mouseId, serial: "mouse0",
                      zones: [ZoneSummary(name: "Logo", shape: .single, ledCount: 1), ZoneSummary(name: "Wheel", shape: .single, ledCount: 1)],
                      modes: ["Direct", "Static", "Breathing"], caps: Caps(direct: true, perLed: true, hardwareModes: true),
                      firmwareVersion: "0.9.4",
                      properties: [
                          PropertySpec(id: "pointer.dpi", group: .pointer, label: "Pointer speed", access: .readWrite, type: .number,
                                       min: 400, max: 6400, step: 400, unit: .dpi, persistence: .device),
                          PropertySpec(id: "pointer.polling_rate_hz", group: .pointer, label: "Polling rate", access: .readWrite, type: .enumeration,
                                       unit: .hz, options: [PropertyOption(value: "125", label: "125 Hz"), PropertyOption(value: "500", label: "500 Hz"),
                                                            PropertyOption(value: "1000", label: "1000 Hz")], persistence: .device),
                          PropertySpec(id: "battery.level", group: .battery, label: "Battery level", type: .number, min: 0, max: 100,
                                       unit: .percent, volatile: true),
                          PropertySpec(id: "battery.charging", group: .battery, label: "Charging", type: .bool, volatile: true),
                          PropertySpec(id: "power.auto_off_minutes", group: .power, label: "Auto off", access: .readWrite, type: .number,
                                       min: 1, max: 30, step: 1, unit: .minutes, persistence: .daemon),
                      ]),
        DeviceSummary(id: stripId, kind: .ledStrip, vendor: "Orlum", name: "Desk strip", location: stripId, serial: "strip0",
                      zones: [ZoneSummary(name: "Left", shape: .linear, ledCount: 30, resizable: ResizableRange(min: 1, max: 300)),
                              ZoneSummary(name: "Right", shape: .linear, ledCount: 30, resizable: ResizableRange(min: 1, max: 300))],
                      modes: ["Direct"], caps: Caps(direct: true, perLed: true, resizableZones: true)),
        DeviceSummary(id: deniedId, kind: .keyboard, vendor: "Logitech", name: "G513 Keyboard", location: "IOService:/AppleARMPE/USB/1-2",
                      status: .accessDenied,
                      hint: "allow Orlum in System Settings › Privacy & Security › Input Monitoring",
                      zones: [ZoneSummary(name: "Keys", shape: .matrix, ledCount: 112)], modes: ["Direct", "Static"],
                      caps: Caps(direct: true, perLed: true), experimental: true, driver: "logitech"),
    ]

    public static let propertyValues: [String: [String: ParamValue]] = [
        mouseId: ["pointer.dpi": .number(1600), "pointer.polling_rate_hz": .string("1000"), "battery.level": .number(67),
                  "battery.charging": .bool(false), "power.auto_off_minutes": .number(10)],
    ]

    private static func number(_ key: String, _ label: String, _ def: Double, _ lo: Double, _ hi: Double, _ step: Double, unit: String? = nil) -> ParamSpec {
        ParamSpec(key: key, label: label, defaultValue: .number(def), kind: .number(min: lo, max: hi, step: step, unit: unit))
    }

    public static let effects: [EffectInfo] = [
        EffectInfo(id: "static", name: "Static", description: "One colour", animated: false,
                   params: [ParamSpec(key: "color", label: "Color", defaultValue: .color("#ffffff"), kind: .color)]),
        EffectInfo(id: "breathing", name: "Breathing", description: "Fades in and out", params: [
            ParamSpec(key: "color", label: "Color", defaultValue: .color("#ffffff"), kind: .color),
            number("period_s", "Period", 4, 0.5, 30, 0.1, unit: "s"),
            number("min_level", "Minimum Level", 0, 0, 1, 0.01),
        ]),
        EffectInfo(id: "rainbow-wave", name: "Rainbow Wave", description: "A moving rainbow", params: [
            number("period_s", "Period", 5, 0.5, 60, 0.1, unit: "s"),
            number("wavelength", "Wavelength", 1, 0.1, 4, 0.05),
            ParamSpec(key: "direction", label: "Direction", defaultValue: .string("right"), kind: .enumeration(options: ["left", "right", "up", "down"])),
        ]),
        EffectInfo(id: "gradient", name: "Gradient", description: "Colours blend", params: [
            ParamSpec(key: "colors", label: "Colors", defaultValue: .colorList(["#ff0000", "#0000ff"]), kind: .colorList(minLength: 2, maxLength: 8)),
            ParamSpec(key: "direction", label: "Direction", defaultValue: .string("horizontal"), kind: .enumeration(options: ["horizontal", "vertical"])),
            number("speed", "Speed", 0, 0, 2, 0.05),
        ]),
        EffectInfo(id: "fire", name: "Fire", description: "Flames", params: [
            ParamSpec(key: "colors", label: "Colors", defaultValue: .colorList(["#ff1500", "#ff6a00", "#ffc23a"]), kind: .colorList(minLength: 2, maxLength: 8)),
            number("period_s", "Period", 1.5, 0.5, 10, 0.1, unit: "s"),
            number("height", "Height", 0.7, 0.1, 1, 0.05),
        ]),
        EffectInfo(id: "strobe", name: "Strobe", description: "Flashes (an effect the app has no words for)", params: [
            ParamSpec(key: "color", label: "Color", defaultValue: .color("#ffffff"), kind: .color),
            ParamSpec(key: "random_colors", label: "Random colours", description: "A new colour on every flash", defaultValue: .bool(false), kind: .bool),
            number("rate_hz", "Flash rate", 2, 0.5, 10, 0.5, unit: "hz"),
        ]),
    ]

    public static let profiles: [ProfileSummary] = [
        ProfileSummary(name: "evening", modified: "2026-12-17T20:00:00Z", deviceCount: 3, valid: true, displayName: "Evening", icon: "moon",
                       order: 10, preview: ProfilePreview(colors: ["#ff7a00", "#ff3fa4", "#8a2be2"], lightsOn: true)),
        ProfileSummary(name: "work", modified: "2026-12-16T08:00:00Z", deviceCount: 3, valid: true, displayName: "Work", icon: "work",
                       order: 20, preview: ProfilePreview(colors: ["#fff1dc"], lightsOn: true)),
        ProfileSummary(name: "gaming", modified: "2026-12-15T22:00:00Z", deviceCount: 3, valid: true,
                       preview: ProfilePreview(colors: ["#ff0000", "#00d04a", "#1f5bff"], lightsOn: true,
                                               look: ProfileLook(source: .effect(id: "rainbow-wave", params: [:]), brightness: 1))),
    ]

    public static let readyMade: [ReadyMadeProfile] = [
        ReadyMadeProfile(name: "fireplace", displayName: "Fireplace", description: "Warm flames that flicker", icon: "fire",
                         source: .effect(id: "fire", params: [:]), brightness: 0.8),
        ReadyMadeProfile(name: "ocean", displayName: "Ocean", description: "Slow blues and teals", icon: "water",
                         source: .effect(id: "gradient", params: ["colors": .colorList(["#00c2c7", "#1f5bff"])]), brightness: 0.7),
        ReadyMadeProfile(name: "reading", displayName: "Reading", description: "Calm warm white", icon: "sun",
                         source: .staticColors(["#fff1dc"]), brightness: 0.6),
    ]
}
