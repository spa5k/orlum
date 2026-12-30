// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Observation
import OrlumKit

/// What a lighting change applies to.
public enum LightingTarget: Sendable, Hashable {
    /// Every light (`all`).
    case all
    /// Every device of a kind (`kind:<kind>`).
    case kind(DeviceKind)
    /// One device (its id).
    case device(String)
    /// One zone of one device (`zone:<id>/<zone>`). Only colours can target a zone.
    case zone(deviceId: String, zone: String)

    /// The selector the daemon takes.
    public var selector: String {
        switch self {
        case .all: "all"
        case .kind(let k): "kind:\(k.wireName)"
        case .device(let id): id
        case .zone(let id, let zone): "zone:\(id)/\(Self.quoteIfNeeded(zone))"
        }
    }

    /// Zone names with a comma, a quote, a backslash or blanks at the ends need quotes.
    static func quoteIfNeeded(_ zone: String) -> String {
        let needs = zone.contains(",") || zone.contains("\"") || zone.contains("\\")
            || zone != zone.trimmingCharacters(in: .whitespaces)
        guard needs else { return zone }
        return "\"" + zone.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"") + "\""
    }

    /// The device a target names, if it names one.
    public var deviceId: String? {
        switch self {
        case .device(let id), .zone(let id, _): id
        default: nil
        }
    }
}

/// A device that did not take a change, for display.
public struct DeviceFailure: Sendable, Equatable, Identifiable {
    public var deviceId: String
    /// The device's name.
    public var name: String
    /// What went wrong.
    public var message: String
    public var code: ErrorCode?

    public var id: String { deviceId }

    public init(deviceId: String, name: String, message: String, code: ErrorCode?) {
        self.deviceId = deviceId
        self.name = name
        self.message = message
        self.code = code
    }
}

/// Changes the lights: off, colour, effect, hardware mode, brightness, for any ``LightingTarget``.
///
/// Drags (``dragColor(_:for:)``, ``dragBrightness(_:for:)``, ``dragEffect(_:params:for:)``) go through a latest-wins
/// throttle (about 30 ms apart, last value always sent). Per-device failures land in ``failures``; a call that fails
/// as a whole lands in ``lastError``. Nothing here throws, so a view can fire and forget.
@MainActor
@Observable
public final class LightingController {
    /// The warm white the lights come on in when nothing was remembered.
    public static let defaultColor = "#fff1dc"
    /// The brightness they come on at then.
    public static let defaultBrightness = 0.7

    @ObservationIgnored private let api: any OrlumAPI
    @ObservationIgnored private let devices: DeviceStore
    @ObservationIgnored private let settings: AppSettings
    @ObservationIgnored private lazy var throttles = ThrottleGroup(interval: throttleInterval) { [weak self] error in
        self?.record(error)
    }
    @ObservationIgnored private let throttleInterval: Duration

    /// Devices that did not take the last change (empty when all did).
    public private(set) var failures: [DeviceFailure] = []
    /// The last change that failed as a whole.
    public private(set) var lastError: OrlumError?
    /// True while a master-switch change runs.
    public private(set) var isSwitching = false
    /// Each device's look before its own switch turned it off, for this session.
    @ObservationIgnored private var deviceBeforeOff: [String: RememberedLook] = [:]

    /// Creates a controller.
    public init(api: any OrlumAPI, devices: DeviceStore, settings: AppSettings, throttleInterval: Duration = .milliseconds(30)) {
        self.api = api
        self.devices = devices
        self.settings = settings
        self.throttleInterval = throttleInterval
    }

    /// Clears ``failures`` and ``lastError``.
    public func dismissErrors() {
        failures = []
        lastError = nil
    }

    // MARK: Reading what a target shows

    /// The devices a target covers.
    public func devices(for target: LightingTarget) -> [DeviceItem] {
        switch target {
        case .all: devices.lightingDevices
        case .kind(let k): devices.lightingDevices.filter { $0.kind == k }
        case .device(let id), .zone(let id, _): devices.device(id: id).map { [$0] } ?? []
        }
    }

    /// What a target shows: the common source when every device shows the same, else nil. A static source that
    /// shows one colour is collapsed to that colour (``Source/collapsed``).
    public func source(for target: LightingTarget) -> Source? {
        let items = devices(for: target)
        guard let first = items.first?.look else { return nil }
        return items.allSatisfy { $0.look == first } ? first : nil
    }

    /// The brightness of a target (the first device's).
    public func brightness(for target: LightingTarget) -> Double {
        devices(for: target).first?.brightness ?? 1
    }

    // MARK: Changes that apply at once

    /// Turns a target's lights off (`state.off`).
    public func turnOff(_ target: LightingTarget) async {
        await perform { try await self.api.off(selector: self.wholeDevice(target).selector, wait: nil) }
    }

    /// Sets one colour (`state.set_color`). `brightness` nil keeps the current one.
    public func setColor(_ color: String, for target: LightingTarget, brightness: Double? = nil) async {
        throttles.throttle(Self.key("color", target)).cancelPending()
        await perform { try await self.api.setColor(selector: target.selector, color: color, brightness: brightness, wait: nil) }
    }

    /// Runs an effect with `params` (`state.set_effect`); missing params take their defaults.
    public func setEffect(_ effectId: String, params: [String: ParamValue] = [:], for target: LightingTarget,
                          brightness: Double? = nil) async {
        throttles.throttle(Self.key("effect", target)).cancelPending()
        let target = wholeDevice(target)
        await perform {
            try await self.api.setEffect(selector: target.selector, effectId: effectId, params: params.isEmpty ? nil : params,
                                         brightness: brightness, wait: nil)
        }
    }

    /// Chooses a hardware mode (`state.set_mode`).
    public func setMode(_ modeName: String, params: ModeSettings? = nil, for target: LightingTarget, brightness: Double? = nil) async {
        let target = wholeDevice(target)
        throttles.throttle(Self.key("mode", target)).cancelPending()
        await perform {
            try await self.api.setMode(selector: target.selector, modeName: modeName,
                                       params: (params?.isEmpty ?? true) ? nil : params, brightness: brightness, wait: nil)
        }
    }

    /// Shows `source` on `target` at `brightness` (a colour, an effect or a mode); `off` turns it off.
    public func apply(_ source: Source, to target: LightingTarget, brightness: Double?) async {
        switch source {
        case .off: await turnOff(target)
        case .staticColors(let colors):
            await setColor(colors.first ?? Self.defaultColor, for: target, brightness: brightness)
        case .effect(let id, let params): await setEffect(id, params: params, for: target, brightness: brightness)
        case .hardwareMode(let name, let params): await setMode(name, params: params, for: target, brightness: brightness)
        case .external, .unknown: break
        }
    }

    /// Sets the brightness by showing each device's current look again at `brightness`.
    public func setBrightness(_ brightness: Double, for target: LightingTarget) async {
        let value = min(max(brightness, 0), 1)
        let target = wholeDevice(target)
        if let common = source(for: target), common != .off, !Self.isMultiColour(common) {
            await apply(common, to: target, brightness: value)
            return
        }
        for item in devices(for: target) {
            let look = item.source ?? .staticColors([Self.defaultColor])
            guard look != .off else { continue }
            await apply(RememberedLook(source: look, brightness: value), toDevice: item.id)
        }
    }

    private static func isMultiColour(_ source: Source) -> Bool {
        if case .staticColors(let colors) = source { return Set(colors.map { $0.lowercased() }).count > 1 }
        return false
    }

    // MARK: Drags

    /// A colour drag: sent at a bounded rate, the last colour always.
    public func dragColor(_ color: String, for target: LightingTarget, brightness: Double? = nil) {
        throttles.post(Self.key("color", target)) { [weak self] in
            guard let self else { return }
            let r = try await self.api.setColor(selector: target.selector, color: color, brightness: brightness, wait: nil)
            self.record(r)
        }
    }

    /// A brightness drag.
    public func dragBrightness(_ brightness: Double, for target: LightingTarget) {
        throttles.post(Self.key("brightness", target)) { [weak self] in
            await self?.setBrightness(brightness, for: target)
        }
    }

    /// An effect-setting drag (a speed slider, a colour well of an effect).
    public func dragEffect(_ effectId: String, params: [String: ParamValue], for target: LightingTarget, brightness: Double? = nil) {
        let target = wholeDevice(target)
        throttles.post(Self.key("effect", target)) { [weak self] in
            guard let self else { return }
            let r = try await self.api.setEffect(selector: target.selector, effectId: effectId, params: params,
                                                 brightness: brightness, wait: nil)
            self.record(r)
        }
    }

    /// A hardware-mode setting drag (its speed slider, a colour well).
    public func dragMode(_ modeName: String, params: ModeSettings, for target: LightingTarget) {
        let target = wholeDevice(target)
        throttles.post(Self.key("mode", target)) { [weak self] in
            guard let self else { return }
            let r = try await self.api.setMode(selector: target.selector, modeName: modeName,
                                               params: params.isEmpty ? nil : params, brightness: nil, wait: nil)
            self.record(r)
        }
    }

    /// Waits until every drag has been sent (tests).
    public func settle() async { await throttles.settle() }

    // MARK: All lights (ported from MasterLights)

    /// True when some device has lights (the switch is offered only then).
    public var allLightsAvailable: Bool { devices.hasLights }

    /// On when any lighting device is not off.
    public var allLightsOn: Bool { devices.lightingDevices.contains { $0.source != .off } }

    /// Turns every light off (remembering what they showed) or back on (what they showed, else warm white).
    public func setAllLights(_ on: Bool) async {
        isSwitching = true
        defer { isSwitching = false }
        if on { await allOn() } else { await allOff() }
    }

    private func allOff() async {
        var looks: [String: RememberedLook] = [:]
        for d in devices.lightingDevices {
            if let s = d.source, s != .off { looks[d.id] = RememberedLook(source: s, brightness: d.brightness) }
        }
        if !looks.isEmpty || devices.activeProfile != nil {
            settings.rememberedLighting = RememberedLighting(activeProfile: devices.activeProfile, devices: looks)
        }
        await perform { try await self.api.off(selector: "all", wait: nil) }
    }

    private func allOn() async {
        let remembered = settings.rememberedLighting
        let ok: Bool
        if let profile = remembered?.activeProfile {
            ok = await perform { try await self.api.loadProfile(name: profile, wait: true) }
        } else if let looks = remembered?.devices, !looks.isEmpty {
            var any = false
            for (id, look) in looks.sorted(by: { $0.key < $1.key }) where devices.device(id: id) != nil {
                any = await apply(look, toDevice: id) || any
            }
            ok = any || lastError == nil
        } else {
            ok = await perform {
                try await self.api.setColor(selector: "all", color: Self.defaultColor, brightness: Self.defaultBrightness, wait: nil)
            }
        }
        if ok { settings.rememberedLighting = nil }
    }

    /// Turns one device's lights off (remembering its look) or back on (that look, else warm white).
    public func setDeviceLights(_ deviceId: String, on: Bool) async {
        if !on {
            if let d = devices.device(id: deviceId), let s = d.source, s != .off {
                deviceBeforeOff[deviceId] = RememberedLook(source: s, brightness: d.brightness)
            }
            await turnOff(.device(deviceId))
        } else if let before = deviceBeforeOff.removeValue(forKey: deviceId) {
            _ = await apply(before, toDevice: deviceId)
        } else {
            await setColor(Self.defaultColor, for: .device(deviceId), brightness: Self.defaultBrightness)
        }
    }

    @discardableResult
    private func apply(_ look: RememberedLook, toDevice id: String) async -> Bool {
        let target = LightingTarget.device(id)
        switch look.source {
        case .staticColors(let colors) where Set(colors.map { $0.lowercased() }).count > 1:
            return await restorePerLed(colors, deviceId: id, brightness: look.brightness)
        case .off, .external, .unknown:
            return false
        default:
            await apply(look.source, to: target, brightness: look.brightness)
            return lastError == nil
        }
    }

    /// One call sets one colour: each zone gets its most used one, then the lights that differ, by name.
    private func restorePerLed(_ colors: [String], deviceId: String, brightness: Double) async -> Bool {
        guard let detail = await devices.loadDetail(id: deviceId) else { return false }
        var offset = 0
        var ok = false
        for zone in detail.summary.zones {
            let slice = Array(colors.dropFirst(offset).prefix(zone.ledCount)).map { $0.lowercased() }
            offset += zone.ledCount
            guard !slice.isEmpty else { continue }
            var counts: [String: [Int]] = [:]
            for (i, c) in slice.enumerated() { counts[c, default: []].append(i) }
            let byUse = counts.sorted { $0.value.count != $1.value.count ? $0.value.count > $1.value.count : $0.key < $1.key }
            guard let main = byUse.first else { continue }
            ok = await perform {
                try await self.api.setColor(selector: LightingTarget.zone(deviceId: deviceId, zone: zone.name).selector,
                                            color: main.key, brightness: brightness, wait: nil)
            } || ok
            let names = detail.zoneLeds.first { $0.zone == zone.name }?.leds ?? []
            for (color, leds) in byUse.dropFirst() where leds.allSatisfy({ $0 < names.count }) {
                let selector = leds.map { "led:\(deviceId)/\(LightingTarget.quoteIfNeeded(zone.name))/\(LightingTarget.quoteIfNeeded(names[$0].name))" }
                    .joined(separator: ",")
                _ = await perform { try await self.api.setColor(selector: selector, color: color, brightness: brightness, wait: nil) }
            }
        }
        return ok
    }

    // MARK: Plumbing

    /// Zones take only colours; other changes go to the whole device.
    private func wholeDevice(_ target: LightingTarget) -> LightingTarget {
        if case .zone(let id, _) = target { return .device(id) }
        return target
    }

    private static func key(_ what: String, _ target: LightingTarget) -> String { "\(what):\(target.selector)" }

    @discardableResult
    private func perform(_ call: @escaping @MainActor () async throws -> MutationResult) async -> Bool {
        do {
            let r = try await call()
            record(r)
            lastError = nil
            return r.anyTookEffect || r.devices.isEmpty
        } catch {
            record(error)
            return false
        }
    }

    private func record(_ result: MutationResult) {
        failures = result.failures.map { f in
            DeviceFailure(deviceId: f.id, name: devices.device(id: f.id)?.name ?? f.id,
                          message: f.message ?? "It did not respond.", code: f.code)
        }
    }

    private func record(_ error: any Error) {
        lastError = (error as? OrlumError) ?? .internalError("\(error)")
    }
}
