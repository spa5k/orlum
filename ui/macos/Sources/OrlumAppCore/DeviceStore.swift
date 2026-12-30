// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Observation
import OrlumKit

/// A device as the views show it: the daemon's summary with its current lighting state.
public struct DeviceItem: Sendable, Equatable, Identifiable {
    /// The daemon's description.
    public var summary: DeviceSummary
    /// What it shows now; nil while Orlum does not manage it.
    public var source: Source?
    /// Desired-state brightness, 0 to 1.
    public var brightness: Double
    /// The last `device.error` message, cleared when the device changes.
    public var lastError: String?

    public init(summary: DeviceSummary, source: Source? = nil, brightness: Double = 1, lastError: String? = nil) {
        self.summary = summary
        self.source = source
        self.brightness = brightness
        self.lastError = lastError
    }

    public var id: String { summary.id }
    /// The name to show.
    public var name: String { DeviceWords.name(of: summary) }
    public var kind: DeviceKind { summary.kind }
    public var status: DeviceStatus { summary.status }
    /// True when the device has lights.
    public var hasLights: Bool { summary.hasLights }
    /// True for a wireless device that is only asleep.
    public var isAsleep: Bool { DeviceWords.isAsleep(status: summary.status, kind: summary.kind, id: summary.id) }
    /// The SF Symbol of its kind.
    public var symbol: String { KindWords.symbol(summary.kind) }
    /// "Mouse", "Graphics card".
    public var kindTitle: String { KindWords.title(summary.kind) }
    /// The line under its name in the sidebar.
    public var row: DeviceRowWords { DeviceWords.row(for: summary) }
    /// The header words when it is not working; nil when it is.
    public var statusWords: DeviceStatusWords? { DeviceWords.status(for: summary) }
    /// True when its lights are on (a device Orlum never set shows its own lights).
    public var lightsOn: Bool { hasLights && source != .off }
    /// The colour when every light shows the same static colour (lower case), else nil.
    public var staticColor: String? { source?.uniformColor }

    /// ``source`` with a one-colour static list collapsed to one colour (the daemon lists one colour per light).
    public var look: Source? { source?.collapsed }
}

/// The connected devices, kept live by the `device.*` and `state.changed` notifications.
@MainActor
@Observable
public final class DeviceStore {
    @ObservationIgnored private let api: any OrlumAPI

    /// The devices, sorted by kind (``KindWords/order(_:)``), then in the daemon's order.
    public private(set) var devices: [DeviceItem] = []
    /// Full details loaded with ``loadDetail(id:)``.
    public private(set) var details: [String: DeviceDetail] = [:]
    /// The loaded profile; nil once the lights changed after it ("Custom").
    public private(set) var activeProfile: String?
    /// True once the first list arrived.
    public private(set) var isLoaded = false
    /// The last error of a load.
    public private(set) var lastError: OrlumError?

    /// Creates a store that reads from `api`.
    public init(api: any OrlumAPI) {
        self.api = api
    }

    /// The device with `id`.
    public func device(id: String) -> DeviceItem? { devices.first { $0.id == id } }

    /// The devices with lights.
    public var lightingDevices: [DeviceItem] { devices.filter(\.hasLights) }

    /// True while a device with lights is known (the Lighting page exists only then).
    public var hasLights: Bool { devices.contains { $0.hasLights } }

    /// The kinds that have lights, in list order.
    public var lightingKinds: [DeviceKind] {
        var kinds: [DeviceKind] = []
        for d in lightingDevices where !kinds.contains(d.kind) { kinds.append(d.kind) }
        return kinds
    }

    /// Devices that need the person's help.
    public var needsAttention: [AttentionItem] {
        devices.compactMap { OverviewWords.deviceItem(name: $0.name, status: $0.status, asleep: $0.isAsleep, deviceId: $0.id) }
    }

    /// Loads the list and the lighting state.
    public func reload() async {
        do {
            async let list = api.listDevices(selector: nil)
            async let state = api.state(selector: nil)
            let (summaries, snapshot) = try await (list, state)
            let looks = Dictionary(snapshot.devices.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
            devices = Self.sorted(summaries.map { s in
                let st = looks[s.id]
                return DeviceItem(summary: s, source: st?.source, brightness: st?.brightness ?? 1)
            })
            activeProfile = snapshot.activeProfile
            details = details.filter { id, _ in devices.contains { $0.id == id } }
            isLoaded = true
            lastError = nil
        } catch let error as OrlumError {
            lastError = error
        } catch {
            lastError = .internalError("\(error)")
        }
    }

    /// Loads only `state.get` (after a profile load, for example).
    public func reloadState() async {
        guard let snapshot = try? await api.state(selector: nil) else { return }
        for st in snapshot.devices {
            update(id: st.id) { $0.source = st.source; $0.brightness = st.brightness }
        }
        activeProfile = snapshot.activeProfile
    }

    /// Loads (or reloads) a device's full details: its hardware modes and lights.
    @discardableResult
    public func loadDetail(id: String) async -> DeviceDetail? {
        do {
            let detail = try await api.device(id: id)
            details[id] = detail
            update(id: id) { $0.summary = detail.summary }
            return detail
        } catch {
            return details[id]
        }
    }

    /// Applies a notification.
    public func apply(_ notification: OrlumNotification) {
        switch notification {
        case .deviceAdded(let s), .deviceChanged(let s):
            if let i = devices.firstIndex(where: { $0.id == s.id }) {
                devices[i].summary = s
                devices[i].lastError = nil
                if details[s.id] != nil { details[s.id]?.summary = s }
            } else {
                devices = Self.sorted(devices + [DeviceItem(summary: s)])
            }
        case .deviceRemoved(let id):
            devices.removeAll { $0.id == id }
            details[id] = nil
        case .deviceError(let id, _, let message):
            update(id: id) { $0.lastError = message }
        case .stateChanged(let id, let source, let brightness):
            update(id: id) { $0.source = source; $0.brightness = brightness }
        case .profileChanged(let name, let action):
            if action == .loaded { activeProfile = name } else if action == .deleted, activeProfile == name { activeProfile = nil }
        case .propertyChanged:
            break
        }
    }

    /// Marks that the lights changed outside a profile (the daemon clears `active_profile` then).
    func clearActiveProfile() { activeProfile = nil }

    /// Sets the active profile (after `profiles.load`).
    func setActiveProfile(_ name: String?) { activeProfile = name }

    private func update(id: String, _ change: (inout DeviceItem) -> Void) {
        guard let i = devices.firstIndex(where: { $0.id == id }) else { return }
        change(&devices[i])
    }

    private static func sorted(_ items: [DeviceItem]) -> [DeviceItem] {
        items.enumerated().sorted { a, b in
            let ka = KindWords.order(a.element.kind), kb = KindWords.order(b.element.kind)
            return ka != kb ? ka < kb : a.offset < b.offset
        }.map(\.element)
    }
}
