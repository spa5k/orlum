// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Observation
import OrlumKit

/// What the lights showed before "All lights" turned them off.
public struct RememberedLighting: Sendable, Equatable, Codable {
    /// The profile that was on, if any.
    public var activeProfile: String?
    /// Each lit device's source and brightness.
    public var devices: [String: RememberedLook]

    public init(activeProfile: String?, devices: [String: RememberedLook]) {
        self.activeProfile = activeProfile
        self.devices = devices
    }
}

/// One device's look.
public struct RememberedLook: Sendable, Equatable, Codable {
    public var source: Source
    public var brightness: Double

    public init(source: Source, brightness: Double) {
        self.source = source
        self.brightness = brightness
    }
}

/// The app's own settings, kept in `UserDefaults` (inject a suite for tests and previews).
///
/// "Open at login" is not stored here: the views read and set it with `SMAppService.mainApp`.
@MainActor
@Observable
public final class AppSettings {
    @ObservationIgnored private let defaults: UserDefaults

    private enum Key {
        static let showInMenuBar = "showInMenuBar"
        static let rememberedLighting = "rememberedLighting"
    }

    /// Show the menu bar item (default true).
    public var showInMenuBar: Bool {
        didSet { defaults.set(showInMenuBar, forKey: Key.showInMenuBar) }
    }

    /// What "All lights" turned off, to bring it back.
    public var rememberedLighting: RememberedLighting? {
        didSet {
            if let rememberedLighting, let data = try? JSONEncoder().encode(rememberedLighting) {
                defaults.set(data, forKey: Key.rememberedLighting)
            } else {
                defaults.removeObject(forKey: Key.rememberedLighting)
            }
        }
    }

    /// Settings in `defaults` (`.standard` for the app).
    public init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        showInMenuBar = defaults.object(forKey: Key.showInMenuBar) as? Bool ?? true
        rememberedLighting = defaults.data(forKey: Key.rememberedLighting)
            .flatMap { try? JSONDecoder().decode(RememberedLighting.self, from: $0) }
    }

    /// Settings in a fresh, private suite (previews and tests).
    public static func inMemory() -> AppSettings {
        let name = "orlum.preview.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: name) ?? .standard
        defaults.removePersistentDomain(forName: name)
        return AppSettings(defaults: defaults)
    }
}
