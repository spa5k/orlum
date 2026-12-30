// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Observation
import OrlumKit

/// One property of one device as the views show it.
public struct PropertyEntry: Sendable, Equatable, Identifiable {
    public var spec: PropertySpec
    /// The current value (optimistic while a write is pending); nil when unread or unavailable.
    public var value: ParamValue?
    /// True when the daemon could not read it now.
    public var isUnavailable: Bool
    /// The value read earlier, when it cannot be read now.
    public var last: LastReading?
    /// The app's title.
    public var title: String
    /// The app's caption.
    public var caption: String?

    public var id: String { spec.id }

    public init(spec: PropertySpec, kind: DeviceKind, value: ParamValue? = nil, isUnavailable: Bool = false, last: LastReading? = nil) {
        self.spec = spec
        self.value = value
        self.isUnavailable = isUnavailable
        self.last = last
        let words = PropertyWords.describe(spec, kind: kind)
        title = words.title
        caption = words.caption
    }

    /// True for a read-only value, shown as text rather than a control.
    public var isReadOnly: Bool { !spec.isWritable }

    /// The value as text ("1600 dpi", "67%", "On").
    public var displayValue: String { PropertyWords.format(value, spec: spec) }

    /// What to show for a reading: the value, else the last one with its age ("67% · 5 min ago"), else nil.
    public func reading(now: Date = Date()) -> String? {
        if value != nil { return displayValue }
        if let last, let at = DiagnosticsWords.date(last.at) {
            return "\(PropertyWords.format(last.value, spec: spec)) · \(DeviceWords.age(at, now: now))"
        }
        return nil
    }
}

/// A device page section with its entries, for the views.
public struct PropertySection: Sendable, Equatable, Identifiable {
    public var kind: DeviceSectionKind
    public var title: String
    public var entries: [PropertyEntry]

    public var id: String { kind.rawValue }

    public init(kind: DeviceSectionKind, title: String, entries: [PropertyEntry]) {
        self.kind = kind
        self.title = title
        self.entries = entries
    }
}

/// Device properties: descriptors from the device list, values from `properties.get`, live through
/// `property.changed`, written with `properties.set` (sliders through the drag throttle).
@MainActor
@Observable
public final class PropertyStore {
    @ObservationIgnored private let api: any OrlumAPI
    @ObservationIgnored private let devices: DeviceStore
    @ObservationIgnored private let throttleInterval: Duration
    @ObservationIgnored private lazy var throttles = ThrottleGroup(interval: throttleInterval) { [weak self] error in
        self?.lastError = (error as? OrlumError) ?? .internalError("\(error)")
    }
    /// Values confirmed by the daemon, to put back when a write is rejected.
    @ObservationIgnored private var confirmed: [String: [String: ParamValue]] = [:]

    /// Values per device id, then property id.
    public private(set) var values: [String: [String: ParamValue]] = [:]
    /// Property ids that could not be read, per device.
    public private(set) var unavailable: [String: Set<String>] = [:]
    /// Earlier readings of unavailable ids, per device.
    public private(set) var last: [String: [String: LastReading]] = [:]
    /// The last failed write or read.
    public private(set) var lastError: OrlumError?

    /// Creates a store.
    public init(api: any OrlumAPI, devices: DeviceStore, throttleInterval: Duration = .milliseconds(30)) {
        self.api = api
        self.devices = devices
        self.throttleInterval = throttleInterval
    }

    /// The descriptors of a device's properties.
    public func specs(_ deviceId: String) -> [PropertySpec] { devices.device(id: deviceId)?.summary.properties ?? [] }

    /// One property's entry.
    public func entry(_ deviceId: String, _ propertyId: String) -> PropertyEntry? {
        guard let device = devices.device(id: deviceId),
              let spec = device.summary.properties.first(where: { $0.id == propertyId }) else { return nil }
        return makeEntry(spec, device: device)
    }

    /// The property sections of a device page, in a stable order (Lighting is left to the lighting editor and
    /// appears here with no entries, at its place in the order).
    public func sections(_ deviceId: String, propertiesSupported: Bool = true) -> [PropertySection] {
        guard let device = devices.device(id: deviceId) else { return [] }
        return DeviceSectionPlanner.sections(for: device.summary, propertiesSupported: propertiesSupported,
                                             values: values[deviceId] ?? [:], unavailable: unavailable[deviceId] ?? [])
            .map { s in PropertySection(kind: s.kind, title: s.title, entries: s.properties.map { makeEntry($0, device: device) }) }
    }

    /// Reads a device's values (`properties.get`).
    public func load(_ deviceId: String) async {
        guard !specs(deviceId).isEmpty else { return }
        do {
            let result = try await api.properties(selector: deviceId, ids: nil)
            for d in result { store(d) }
            lastError = nil
        } catch {
            lastError = (error as? OrlumError) ?? .internalError("\(error)")
        }
    }

    /// Reads every device's values.
    public func loadAll() async {
        guard devices.devices.contains(where: { !$0.summary.properties.isEmpty }) else { return }
        if let result = try? await api.properties(selector: nil, ids: nil) {
            for d in result { store(d) }
        }
    }

    /// Writes a value now (switches, pickers).
    public func set(_ deviceId: String, _ propertyId: String, to value: ParamValue) async {
        throttles.throttle(Self.key(deviceId, propertyId)).cancelPending()
        setLocal(deviceId, propertyId, value)
        await write(deviceId, propertyId, value)
    }

    /// A slider drag: shown at once, sent at a bounded rate, the last value always.
    public func drag(_ deviceId: String, _ propertyId: String, to value: ParamValue) {
        setLocal(deviceId, propertyId, value)
        throttles.post(Self.key(deviceId, propertyId)) { [weak self] in
            await self?.write(deviceId, propertyId, value)
        }
    }

    /// Waits until every drag has been sent (tests).
    public func settle() async { await throttles.settle() }

    /// Applies `property.changed`; drops a removed device's values.
    public func apply(_ notification: OrlumNotification) {
        switch notification {
        case .propertyChanged(let id, let changed):
            for (k, v) in changed {
                values[id, default: [:]][k] = v
                confirmed[id, default: [:]][k] = v
                unavailable[id]?.remove(k)
            }
        case .deviceRemoved(let id):
            values[id] = nil
            confirmed[id] = nil
            unavailable[id] = nil
            last[id] = nil
        default:
            break
        }
    }

    /// Clears ``lastError``.
    public func dismissError() { lastError = nil }

    private func write(_ deviceId: String, _ propertyId: String, _ value: ParamValue) async {
        do {
            let r = try await api.setProperties(selector: deviceId, values: [propertyId: value])
            if let failure = r.failures.first {
                revert(deviceId, propertyId)
                lastError = OrlumError(code: failure.code ?? .deviceIO, message: failure.message ?? "The device did not take it.")
            } else {
                confirmed[deviceId, default: [:]][propertyId] = value
                lastError = nil
            }
        } catch {
            revert(deviceId, propertyId)
            lastError = (error as? OrlumError) ?? .internalError("\(error)")
        }
    }

    private func setLocal(_ deviceId: String, _ propertyId: String, _ value: ParamValue) {
        values[deviceId, default: [:]][propertyId] = value
    }

    private func revert(_ deviceId: String, _ propertyId: String) {
        values[deviceId, default: [:]][propertyId] = confirmed[deviceId]?[propertyId]
    }

    private func store(_ d: DeviceProperties) {
        let device = devices.device(id: d.id)
        var v = values[d.id] ?? [:]
        for (k, value) in d.values { v[k] = value }
        for k in d.unavailable {
            // Live readings (battery, link) are not shown as current once they can't be read; settings and sensors keep theirs.
            let spec = device?.summary.properties.first { $0.id == k }
            let keeps = spec.map { $0.isWritable || $0.group == .sensors || $0.group == .fans } ?? false
            if !keeps { v[k] = nil }
        }
        values[d.id] = v
        confirmed[d.id] = v
        unavailable[d.id] = Set(d.unavailable)
        last[d.id] = d.last
    }

    private func makeEntry(_ spec: PropertySpec, device: DeviceItem) -> PropertyEntry {
        PropertyEntry(spec: spec, kind: device.kind, value: values[device.id]?[spec.id],
                      isUnavailable: unavailable[device.id]?.contains(spec.id) ?? false, last: last[device.id]?[spec.id])
    }

    private static func key(_ deviceId: String, _ propertyId: String) -> String { "\(deviceId)/\(propertyId)" }
}
