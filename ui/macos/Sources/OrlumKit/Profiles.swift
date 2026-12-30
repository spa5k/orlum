// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation

/// A look with its brightness (`ProfilePreview.look`).
public struct ProfileLook: Sendable, Hashable, Codable {
    public var source: Source
    public var brightness: Double

    public init(source: Source, brightness: Double) {
        self.source = source
        self.brightness = brightness
    }
}

/// The daemon's colour preview of a saved profile.
public struct ProfilePreview: Sendable, Hashable, Codable {
    /// 1 to 16 `#rrggbb` colours with brightness applied.
    public var colors: [String]
    public var lightsOn: Bool
    /// What every lit device shows, when they all show the same.
    public var look: ProfileLook?

    public init(colors: [String], lightsOn: Bool = true, look: ProfileLook? = nil) {
        self.colors = colors
        self.lightsOn = lightsOn
        self.look = look
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        colors = try c.decodeIfPresent([String].self, forKey: .colors) ?? []
        lightsOn = try c.decodeIfPresent(Bool.self, forKey: .lightsOn) ?? true
        look = try? c.decodeIfPresent(ProfileLook.self, forKey: .look)
    }

    private enum CodingKeys: String, CodingKey {
        case colors, look
        case lightsOn = "lights_on"
    }
}

/// One saved profile (`profiles.list`, `profiles.set_meta`).
public struct ProfileSummary: Sendable, Hashable, Codable, Identifiable {
    /// The file name: 1 to 64 of `a-z 0-9 - _`.
    public var name: String
    /// RFC 3339 modification time.
    public var modified: String
    public var deviceCount: Int?
    public var valid: Bool?
    public var error: String?
    public var displayName: String?
    /// One of ``ProfileIcon/all``; unknown ids fall back to `scene`.
    public var icon: String?
    public var order: Int?
    public var preview: ProfilePreview?

    public var id: String { name }

    public init(name: String, modified: String = "", deviceCount: Int? = nil, valid: Bool? = true, error: String? = nil,
                displayName: String? = nil, icon: String? = nil, order: Int? = nil, preview: ProfilePreview? = nil) {
        self.name = name
        self.modified = modified
        self.deviceCount = deviceCount
        self.valid = valid
        self.error = error
        self.displayName = displayName
        self.icon = icon
        self.order = order
        self.preview = preview
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        name = try c.decode(String.self, forKey: .name)
        modified = try c.decodeIfPresent(String.self, forKey: .modified) ?? ""
        deviceCount = try c.decodeIfPresent(Int.self, forKey: .deviceCount)
        valid = try c.decodeIfPresent(Bool.self, forKey: .valid)
        error = try c.decodeIfPresent(String.self, forKey: .error)
        displayName = try c.decodeIfPresent(String.self, forKey: .displayName)
        icon = try c.decodeIfPresent(String.self, forKey: .icon)
        order = try c.decodeIfPresent(Int.self, forKey: .order)
        preview = try? c.decodeIfPresent(ProfilePreview.self, forKey: .preview)
    }

    private enum CodingKeys: String, CodingKey {
        case name, modified, valid, error, icon, order, preview
        case deviceCount = "device_count"
        case displayName = "display_name"
    }

    /// The name people see: the display name, else the file name.
    public var title: String {
        if let d = displayName?.trimmingCharacters(in: .whitespaces), !d.isEmpty { return d }
        return name
    }
}

/// A look that comes with Orlum (`profiles.ready_made`).
public struct ReadyMadeProfile: Sendable, Hashable, Codable, Identifiable {
    public var name: String
    public var displayName: String
    public var description: String
    public var icon: String
    public var source: Source
    public var brightness: Double

    public var id: String { name }

    public init(name: String, displayName: String, description: String, icon: String, source: Source, brightness: Double) {
        self.name = name
        self.displayName = displayName
        self.description = description
        self.icon = icon
        self.source = source
        self.brightness = brightness
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        name = try c.decode(String.self, forKey: .name)
        displayName = try c.decodeIfPresent(String.self, forKey: .displayName) ?? name
        description = try c.decodeIfPresent(String.self, forKey: .description) ?? ""
        icon = try c.decodeIfPresent(String.self, forKey: .icon) ?? ProfileIcon.scene
        source = (try? c.decodeIfPresent(Source.self, forKey: .source)) ?? .unknown(kind: "")
        brightness = try c.decodeIfPresent(Double.self, forKey: .brightness) ?? 1
    }

    private enum CodingKeys: String, CodingKey {
        case name, description, icon, source, brightness
        case displayName = "display_name"
    }
}

/// Result of `profiles.save`.
public struct ProfileSaveResult: Sendable, Hashable, Codable {
    public var name: String
    public var overwritten: Bool

    public init(name: String, overwritten: Bool) {
        self.name = name
        self.overwritten = overwritten
    }
}

/// Result of `profiles.add`.
public struct ProfileAddResult: Sendable, Hashable, Codable {
    public var created: [String]
    /// Left alone because a profile of that name exists.
    public var skipped: [String]

    public init(created: [String], skipped: [String] = []) {
        self.created = created
        self.skipped = skipped
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        created = try c.decodeIfPresent([String].self, forKey: .created) ?? []
        skipped = try c.decodeIfPresent([String].self, forKey: .skipped) ?? []
    }

    private enum CodingKeys: String, CodingKey { case created, skipped }
}

/// A three-state metadata field of `profiles.set_meta`: leave it, clear it, or set it.
public enum MetaField<Value: Sendable & Hashable & Encodable>: Sendable, Hashable {
    case unchanged
    case clear
    case set(Value)
}

/// Profile icon ids.
public enum ProfileIcon {
    public static let scene = "scene"
    /// Every icon id the daemon accepts.
    public static let all = [
        "scene", "power", "work", "moon", "sun", "game", "film", "music", "focus", "party", "sleep", "heart",
        "fire", "water", "star", "leaf", "cloud",
    ]
}
