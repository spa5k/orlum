// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Observation
import OrlumKit

/// What saving a profile came to.
public enum ProfileSaveOutcome: Sendable, Equatable {
    /// Saved under this name.
    case saved(name: String)
    /// A profile with that name exists: ask, then call ``ProfileStore/save(displayName:icon:overwrite:)`` again with
    /// `overwrite: true`.
    case exists(name: String)
    /// It failed; see ``ProfileStore/lastError``.
    case failed
}

/// What loading a profile came to.
public struct ProfileLoadOutcome: Sendable, Equatable {
    /// True when the call went through.
    public var succeeded: Bool
    /// Devices that did not take it.
    public var failures: [DeviceFailure]

    public init(succeeded: Bool, failures: [DeviceFailure]) {
        self.succeeded = succeeded
        self.failures = failures
    }

    /// "Not on Aula F75", or "" when every device took it.
    public var notOnText: String { ProfileWords.notOn(failures.map(\.name)) }
}

/// Saved and ready-made profiles, kept live by `profile.changed`.
@MainActor
@Observable
public final class ProfileStore {
    @ObservationIgnored private let api: any OrlumAPI
    @ObservationIgnored private let devices: DeviceStore
    @ObservationIgnored private let capabilities: @MainActor () -> Set<String>

    /// Saved profiles in display order.
    public private(set) var profiles: [ProfileSummary] = []
    /// Profiles that do not load (shown apart).
    public private(set) var invalidProfiles: [ProfileSummary] = []
    /// The ready-made profiles, in the daemon's order.
    public private(set) var readyMade: [ReadyMadeProfile] = []
    /// The last error.
    public private(set) var lastError: OrlumError?
    /// The name of the profile being loaded, while it loads.
    public private(set) var loading: String?

    /// Creates a store. `capabilities` returns the daemon's current capabilities.
    public init(api: any OrlumAPI, devices: DeviceStore, capabilities: @escaping @MainActor () -> Set<String> = { [] }) {
        self.api = api
        self.devices = devices
        self.capabilities = capabilities
    }

    /// The name of the profile that is on; nil means "Custom".
    public var activeProfile: String? { devices.activeProfile }

    /// The active profile's summary.
    public var active: ProfileSummary? { activeProfile.flatMap { name in profiles.first { $0.name == name } } }

    /// "Evening", or "Custom" when the lights changed since the last load.
    public var activeTitle: String { active?.title ?? activeProfile ?? "Custom" }

    /// True for the profile that is on.
    public func isActive(_ name: String) -> Bool { activeProfile == name }

    /// Up to `max` preview colours of a profile (`#rrggbb`).
    public func previewColors(_ profile: ProfileSummary, max: Int = 8) -> [String] {
        Array((profile.preview?.colors ?? []).prefix(max))
    }

    /// Ready-made profiles not saved yet.
    public var readyMadeNotAdded: [ReadyMadeProfile] {
        readyMade.filter { r in !profiles.contains { $0.name == r.name } }
    }

    /// Loads the profile list and, when the daemon has them, the ready-made profiles.
    public func reload() async {
        do {
            let all = try await api.profiles()
            profiles = ProfileWords.ordered(all)
            invalidProfiles = all.filter { $0.valid == false }
            lastError = nil
        } catch {
            record(error)
        }
        if capabilities().contains(Capability.readyMadeProfiles), let list = try? await api.readyMadeProfiles() {
            readyMade = list
        }
    }

    /// Loads a profile. Devices that are not connected are not failures.
    @discardableResult
    public func load(_ name: String) async -> ProfileLoadOutcome {
        loading = name
        defer { loading = nil }
        do {
            let r = try await api.loadProfile(name: name, wait: true)
            devices.setActiveProfile(name)
            lastError = nil
            let failures = r.failures.map { f in
                DeviceFailure(deviceId: f.id, name: devices.device(id: f.id)?.name ?? f.id,
                              message: f.message ?? "It did not respond.", code: f.code)
            }
            return ProfileLoadOutcome(succeeded: true, failures: failures)
        } catch {
            record(error)
            return ProfileLoadOutcome(succeeded: false, failures: [])
        }
    }

    /// Saves the current lights under a display name.
    ///
    /// Without `overwrite`, a profile that already has that name gives ``ProfileSaveOutcome/exists(name:)`` and
    /// nothing is written; the view asks, then calls again with `overwrite: true`, which replaces that profile.
    public func save(displayName: String, icon: String? = nil, overwrite: Bool = false) async -> ProfileSaveOutcome {
        guard let title = ProfileWords.checkDisplayName(displayName) else {
            lastError = OrlumError(code: .invalidParams, message: "A profile name needs 1 to 48 characters.")
            return .failed
        }
        let existing = ProfileWords.sameName(title, in: profiles + invalidProfiles)
        if let existing, !overwrite { return .exists(name: existing) }
        let name = existing ?? ProfileWords.name(for: title, taken: (profiles + invalidProfiles).map(\.name))
        let meta = capabilities().contains(Capability.profileMeta)
        do {
            let r = try await api.saveProfile(name: name, overwrite: overwrite, selector: nil,
                                              displayName: meta ? title : nil, icon: meta ? icon : nil, order: nil)
            lastError = nil
            await reload()
            return .saved(name: r.name)
        } catch let error as OrlumError where error.code == .alreadyExists {
            return .exists(name: name)
        } catch {
            record(error)
            return .failed
        }
    }

    /// Gives a profile a new display name (`profiles.set_meta`).
    @discardableResult
    public func rename(_ name: String, to displayName: String) async -> Bool {
        guard let title = ProfileWords.checkDisplayName(displayName) else {
            lastError = OrlumError(code: .invalidParams, message: "A profile name needs 1 to 48 characters.")
            return false
        }
        return await updateMeta(name, displayName: .set(title))
    }

    /// Changes a profile's icon.
    @discardableResult
    public func setIcon(_ name: String, icon: String?) async -> Bool {
        await updateMeta(name, icon: icon.map { .set($0) } ?? .clear)
    }

    /// Moves a profile `delta` places in the list (writes `order` for the profiles that change).
    @discardableResult
    public func move(_ name: String, by delta: Int) async -> Bool {
        guard let names = ProfileWords.move(profiles.map(\.name), name, by: delta) else { return false }
        let current = Dictionary(uniqueKeysWithValues: profiles.map { ($0.name, $0.order) })
        for change in ProfileWords.orderChanges(names, current: current) {
            guard await updateMeta(change.name, order: .set(change.order), reload: false) else { return false }
        }
        await reload()
        return true
    }

    /// Deletes a profile. Ask first.
    @discardableResult
    public func delete(_ name: String) async -> Bool {
        do {
            try await api.deleteProfile(name: name)
            profiles.removeAll { $0.name == name }
            invalidProfiles.removeAll { $0.name == name }
            lastError = nil
            return true
        } catch {
            record(error)
            return false
        }
    }

    /// Adds ready-made profiles; the lights do not change. Returns how many were added, nil on failure.
    @discardableResult
    public func addReadyMade(_ names: [String]) async -> Int? {
        do {
            let r = try await api.addProfiles(names: names, overwrite: false)
            lastError = nil
            await reload()
            return r.created.count
        } catch {
            record(error)
            return nil
        }
    }

    /// Applies `profile.changed`.
    public func apply(_ notification: OrlumNotification) async {
        guard case .profileChanged(let name, let action) = notification else { return }
        switch action {
        case .deleted:
            profiles.removeAll { $0.name == name }
            invalidProfiles.removeAll { $0.name == name }
        case .loaded:
            break
        default:
            await reload()
        }
    }

    /// Clears ``lastError``.
    public func dismissError() { lastError = nil }

    private func updateMeta(_ name: String, displayName: MetaField<String> = .unchanged, icon: MetaField<String> = .unchanged,
                            order: MetaField<Int> = .unchanged, reload: Bool = true) async -> Bool {
        do {
            let updated = try await api.setProfileMeta(name: name, displayName: displayName, icon: icon, order: order)
            if let i = profiles.firstIndex(where: { $0.name == name }) { profiles[i] = updated }
            if reload { profiles = ProfileWords.ordered(profiles) }
            lastError = nil
            return true
        } catch {
            record(error)
            return false
        }
    }

    private func record(_ error: any Error) {
        lastError = (error as? OrlumError) ?? .internalError("\(error)")
    }
}
