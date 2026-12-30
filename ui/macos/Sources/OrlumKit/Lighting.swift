// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation

/// An effect parameter or property value: untagged JSON (a bool, a number, a `#rrggbb` colour, a list of
/// colours, or an option string).
public enum ParamValue: Sendable, Hashable, Codable, CustomStringConvertible {
    case bool(Bool)
    case number(Double)
    /// A `#rrggbb` colour (lower case when it came from the daemon).
    case color(String)
    case colorList([String])
    /// An option value (enum), or any other string.
    case string(String)

    public init(from decoder: any Decoder) throws {
        let c = try decoder.singleValueContainer()
        if let b = try? c.decode(Bool.self) {
            self = .bool(b)
        } else if let d = try? c.decode(Double.self) {
            self = .number(d)
        } else if let s = try? c.decode(String.self) {
            self = Hex.isStrictHex6(s) ? .color(s) : .string(s)
        } else {
            self = .colorList(try c.decode([String].self))
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var c = encoder.singleValueContainer()
        switch self {
        case .bool(let b): try c.encode(b)
        case .number(let d): try c.encode(d)
        case .color(let s), .string(let s): try c.encode(s)
        case .colorList(let l): try c.encode(l)
        }
    }

    /// The number, if this is one.
    public var number: Double? {
        if case .number(let d) = self { return d }
        return nil
    }

    /// The bool, if this is one.
    public var bool: Bool? {
        if case .bool(let b) = self { return b }
        return nil
    }

    /// The text of a string, colour or option value.
    public var text: String? {
        switch self {
        case .color(let s), .string(let s): s
        default: nil
        }
    }

    public var description: String {
        switch self {
        case .bool(let b): String(b)
        case .number(let d): d.rounded() == d ? String(Int64(d)) : String(d)
        case .color(let s), .string(let s): s
        case .colorList(let l): l.joined(separator: ", ")
        }
    }
}

/// Inclusive bounds as the daemon serialises a Rust `RangeInclusive`: `{"start": a, "end": b}`.
public struct RangeSpec: Sendable, Hashable, Codable {
    public var start: Int
    public var end: Int

    public init(start: Int, end: Int) {
        self.start = start
        self.end = end
    }
}

/// The parameters a hardware mode accepts.
public struct ModeParams: Sendable, Hashable, Codable {
    public var speed: RangeSpec?
    public var brightness: RangeSpec?
    /// How many colours the mode takes (`0...0` for none).
    public var colors: RangeSpec?
    public var directions: [Direction]

    public init(speed: RangeSpec? = nil, brightness: RangeSpec? = nil, colors: RangeSpec? = nil, directions: [Direction] = []) {
        self.speed = speed
        self.brightness = brightness
        self.colors = colors
        self.directions = directions
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        speed = try c.decodeIfPresent(RangeSpec.self, forKey: .speed)
        brightness = try c.decodeIfPresent(RangeSpec.self, forKey: .brightness)
        colors = try c.decodeIfPresent(RangeSpec.self, forKey: .colors)
        directions = try c.decodeIfPresent([Direction].self, forKey: .directions) ?? []
    }

    private enum CodingKeys: String, CodingKey { case speed, brightness, colors, directions }
}

/// One hardware mode of a device with its parameter schema (`devices.get` `mode_params`).
public struct ModeInfo: Sendable, Hashable, Codable {
    public var name: String
    public var params: ModeParams

    public init(name: String, params: ModeParams = ModeParams()) {
        self.name = name
        self.params = params
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        name = try c.decode(String.self, forKey: .name)
        params = try c.decodeIfPresent(ModeParams.self, forKey: .params) ?? ModeParams()
    }

    private enum CodingKeys: String, CodingKey { case name, params }
}

/// Settings for a hardware mode (`state.set_mode` `params`).
public struct ModeSettings: Sendable, Hashable, Codable {
    public var speed: Int?
    public var brightness: Int?
    public var colors: [String]
    public var direction: Direction?

    public init(speed: Int? = nil, brightness: Int? = nil, colors: [String] = [], direction: Direction? = nil) {
        self.speed = speed
        self.brightness = brightness
        self.colors = colors
        self.direction = direction
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        speed = try c.decodeIfPresent(Int.self, forKey: .speed)
        brightness = try c.decodeIfPresent(Int.self, forKey: .brightness)
        colors = try c.decodeIfPresent([String].self, forKey: .colors) ?? []
        direction = try c.decodeIfPresent(Direction.self, forKey: .direction)
    }

    public func encode(to encoder: any Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encodeIfPresent(speed, forKey: .speed)
        try c.encodeIfPresent(brightness, forKey: .brightness)
        if !colors.isEmpty { try c.encode(colors, forKey: .colors) }
        try c.encodeIfPresent(direction, forKey: .direction)
    }

    /// True when no setting is given.
    public var isEmpty: Bool { speed == nil && brightness == nil && colors.isEmpty && direction == nil }

    private enum CodingKeys: String, CodingKey { case speed, brightness, colors, direction }
}

/// What a device shows, internally tagged by `kind`. A `null` source (unmanaged) is `Source?.none`.
public enum Source: Sendable, Hashable, Codable {
    case off
    /// One colour for every light, or one per light.
    case staticColors([String])
    case hardwareMode(name: String, params: ModeSettings)
    case effect(id: String, params: [String: ParamValue])
    /// Driven by something outside Orlum.
    case external
    /// A kind from a newer daemon.
    case unknown(kind: String)

    private enum CodingKeys: String, CodingKey {
        case kind, colors, params
        case modeName = "mode_name"
        case effectId = "effect_id"
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let kind = try c.decode(String.self, forKey: .kind)
        switch kind {
        case "off": self = .off
        case "static": self = .staticColors(try c.decodeIfPresent([String].self, forKey: .colors) ?? [])
        case "hardware_mode":
            self = .hardwareMode(name: try c.decode(String.self, forKey: .modeName),
                                 params: try c.decodeIfPresent(ModeSettings.self, forKey: .params) ?? ModeSettings())
        case "effect":
            self = .effect(id: try c.decode(String.self, forKey: .effectId),
                           params: try c.decodeIfPresent([String: ParamValue].self, forKey: .params) ?? [:])
        case "external": self = .external
        default: self = .unknown(kind: kind)
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .off: try c.encode("off", forKey: .kind)
        case .staticColors(let colors):
            try c.encode("static", forKey: .kind)
            try c.encode(colors, forKey: .colors)
        case .hardwareMode(let name, let params):
            try c.encode("hardware_mode", forKey: .kind)
            try c.encode(name, forKey: .modeName)
            try c.encode(params, forKey: .params)
        case .effect(let id, let params):
            try c.encode("effect", forKey: .kind)
            try c.encode(id, forKey: .effectId)
            try c.encode(params, forKey: .params)
        case .external: try c.encode("external", forKey: .kind)
        case .unknown(let kind): try c.encode(kind, forKey: .kind)
        }
    }

    /// The wire `kind`.
    public var kind: String {
        switch self {
        case .off: "off"
        case .staticColors: "static"
        case .hardwareMode: "hardware_mode"
        case .effect: "effect"
        case .external: "external"
        case .unknown(let k): k
        }
    }

    /// True for `off`.
    public var isOff: Bool { self == .off }

    /// The one colour of a static source whose lights all show the same colour (lower case); nil otherwise.
    ///
    /// The daemon reports a static source with one colour per light (`state.get`, `state.changed`), even after
    /// `state.set_color` with one colour.
    public var uniformColor: String? {
        guard case .staticColors(let colors) = self, let first = colors.first?.lowercased() else { return nil }
        return colors.allSatisfy { $0.lowercased() == first } ? first : nil
    }

    /// The source with a static one-colour list collapsed to a single colour, so devices with different numbers of
    /// lights compare equal when they show the same colour.
    public var collapsed: Source {
        if let c = uniformColor { return .staticColors([c]) }
        return self
    }
}

/// The type and bounds of an effect parameter (the wire `type` and its fields).
public enum ParamKind: Sendable, Hashable {
    case bool
    case number(min: Double, max: Double, step: Double, unit: String?)
    case color
    case colorList(minLength: Int, maxLength: Int)
    case enumeration(options: [String])
    /// A type from a newer daemon.
    case unknown(String)
}

/// A self-describing effect parameter.
public struct ParamSpec: Sendable, Hashable, Codable, Identifiable {
    public var key: String
    public var label: String
    public var description: String?
    public var defaultValue: ParamValue
    public var kind: ParamKind

    public var id: String { key }

    public init(key: String, label: String, description: String? = nil, defaultValue: ParamValue, kind: ParamKind) {
        self.key = key
        self.label = label
        self.description = description
        self.defaultValue = defaultValue
        self.kind = kind
    }

    private enum CodingKeys: String, CodingKey {
        case key, label, description, type, min, max, step, unit, options
        case defaultValue = "default"
        case minLen = "min_len"
        case maxLen = "max_len"
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        key = try c.decode(String.self, forKey: .key)
        label = try c.decodeIfPresent(String.self, forKey: .label) ?? ""
        description = try c.decodeIfPresent(String.self, forKey: .description)
        defaultValue = try c.decode(ParamValue.self, forKey: .defaultValue)
        let type = try c.decode(String.self, forKey: .type)
        switch type {
        case "bool": kind = .bool
        case "color": kind = .color
        case "color_list":
            kind = .colorList(minLength: try c.decodeIfPresent(Int.self, forKey: .minLen) ?? 1,
                              maxLength: try c.decodeIfPresent(Int.self, forKey: .maxLen) ?? 8)
        case "number":
            kind = .number(min: try c.decodeIfPresent(Double.self, forKey: .min) ?? 0,
                           max: try c.decodeIfPresent(Double.self, forKey: .max) ?? 1,
                           step: try c.decodeIfPresent(Double.self, forKey: .step) ?? 0.01,
                           unit: try c.decodeIfPresent(String.self, forKey: .unit))
        case "enum": kind = .enumeration(options: try c.decodeIfPresent([String].self, forKey: .options) ?? [])
        default: kind = .unknown(type)
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(key, forKey: .key)
        try c.encode(label, forKey: .label)
        try c.encodeIfPresent(description, forKey: .description)
        try c.encode(defaultValue, forKey: .defaultValue)
        switch kind {
        case .bool: try c.encode("bool", forKey: .type)
        case .color: try c.encode("color", forKey: .type)
        case .colorList(let minLength, let maxLength):
            try c.encode("color_list", forKey: .type)
            try c.encode(minLength, forKey: .minLen)
            try c.encode(maxLength, forKey: .maxLen)
        case .number(let min, let max, let step, let unit):
            try c.encode("number", forKey: .type)
            try c.encode(min, forKey: .min)
            try c.encode(max, forKey: .max)
            try c.encode(step, forKey: .step)
            try c.encodeIfPresent(unit, forKey: .unit)
        case .enumeration(let options):
            try c.encode("enum", forKey: .type)
            try c.encode(options, forKey: .options)
        case .unknown(let t): try c.encode(t, forKey: .type)
        }
    }
}

/// A built-in software effect (`effects.list`).
public struct EffectInfo: Sendable, Hashable, Codable, Identifiable {
    public var id: String
    public var name: String
    public var description: String
    public var animated: Bool
    public var params: [ParamSpec]

    public init(id: String, name: String, description: String = "", animated: Bool = true, params: [ParamSpec] = []) {
        self.id = id
        self.name = name
        self.description = description
        self.animated = animated
        self.params = params
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? id
        description = try c.decodeIfPresent(String.self, forKey: .description) ?? ""
        animated = try c.decodeIfPresent(Bool.self, forKey: .animated) ?? true
        params = try c.decodeIfPresent([ParamSpec].self, forKey: .params) ?? []
    }

    private enum CodingKeys: String, CodingKey { case id, name, description, animated, params }
}

/// One device's lighting state (`state.get`).
public struct DeviceState: Sendable, Hashable, Codable, Identifiable {
    public var id: String
    /// What it shows; nil while Orlum does not manage it.
    public var source: Source?
    /// Desired-state brightness, 0 to 1.
    public var brightness: Double
    public var status: DeviceStatus

    public init(id: String, source: Source?, brightness: Double = 1, status: DeviceStatus = .ok) {
        self.id = id
        self.source = source
        self.brightness = brightness
        self.status = status
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        source = try c.decodeIfPresent(Source.self, forKey: .source)
        brightness = try c.decodeIfPresent(Double.self, forKey: .brightness) ?? 1
        status = try c.decodeIfPresent(DeviceStatus.self, forKey: .status) ?? .ok
    }

    private enum CodingKeys: String, CodingKey { case id, source, brightness, status }
}

/// Result of `state.get`.
public struct StateSnapshot: Sendable, Hashable, Codable {
    public var devices: [DeviceState]
    /// The loaded profile; nil once the lights changed after it ("Custom").
    public var activeProfile: String?

    public init(devices: [DeviceState], activeProfile: String? = nil) {
        self.devices = devices
        self.activeProfile = activeProfile
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        devices = try c.decodeIfPresent([DeviceState].self, forKey: .devices) ?? []
        activeProfile = try c.decodeIfPresent(String.self, forKey: .activeProfile)
    }

    private enum CodingKeys: String, CodingKey {
        case devices
        case activeProfile = "active_profile"
    }
}

/// One device's outcome in a ``MutationResult``.
public struct DeviceOutcome: Sendable, Hashable, Codable, Identifiable {
    public var id: String
    public var outcome: Outcome
    public var code: ErrorCode?
    public var message: String?

    public init(id: String, outcome: Outcome, code: ErrorCode? = nil, message: String? = nil) {
        self.id = id
        self.outcome = outcome
        self.code = code
        self.message = message
    }
}

/// Result of every `state.*` mutation, `profiles.load` and `properties.set`.
public struct MutationResult: Sendable, Hashable, Codable {
    public var devices: [DeviceOutcome]

    public init(devices: [DeviceOutcome] = []) {
        self.devices = devices
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        devices = try c.decodeIfPresent([DeviceOutcome].self, forKey: .devices) ?? []
    }

    private enum CodingKeys: String, CodingKey { case devices }

    /// The devices whose outcome is `failed`.
    public var failures: [DeviceOutcome] { devices.filter { $0.outcome == .failed } }

    /// True when some device took the change (`applied` or `deferred`).
    public var anyTookEffect: Bool { devices.contains { $0.outcome == .applied || $0.outcome == .deferred } }
}

/// Hex colour helpers.
public enum Hex {
    /// True for `#` followed by exactly six hex digits (the daemon's strict colour form).
    public static func isStrictHex6(_ s: String) -> Bool {
        let u = Array(s.utf8)
        guard u.count == 7, u[0] == 0x23 else { return false }
        return u.dropFirst().allSatisfy { isHexDigit($0) }
    }

    /// Red, green and blue (0 to 255) of `#rgb`, `#rrggbb` or `rrggbb`; nil for anything else.
    public static func components(_ s: String) -> (r: UInt8, g: UInt8, b: UInt8)? {
        var t = s.trimmingCharacters(in: .whitespaces)
        if t.hasPrefix("#") { t.removeFirst() }
        let u = Array(t.utf8)
        guard u.allSatisfy(isHexDigit) else { return nil }
        if u.count == 3 {
            let v = u.map { hexValue($0) * 17 }
            return (UInt8(v[0]), UInt8(v[1]), UInt8(v[2]))
        }
        guard u.count == 6 else { return nil }
        let r = hexValue(u[0]) * 16 + hexValue(u[1])
        let g = hexValue(u[2]) * 16 + hexValue(u[3])
        let b = hexValue(u[4]) * 16 + hexValue(u[5])
        return (UInt8(r), UInt8(g), UInt8(b))
    }

    /// `#rrggbb` in lower case.
    public static func string(r: UInt8, g: UInt8, b: UInt8) -> String {
        String(format: "#%02x%02x%02x", r, g, b)
    }

    /// `#rrggbb` for colour channels from 0 to 1 (clamped).
    public static func string(red: Double, green: Double, blue: Double) -> String {
        func c(_ v: Double) -> UInt8 { UInt8((min(max(v, 0), 1) * 255).rounded()) }
        return string(r: c(red), g: c(green), b: c(blue))
    }

    /// Lower-case `#rrggbb` for any accepted hex form; nil when it is not one.
    public static func normalized(_ s: String) -> String? {
        components(s).map { string(r: $0.r, g: $0.g, b: $0.b) }
    }

    private static func isHexDigit(_ c: UInt8) -> Bool {
        (0x30...0x39).contains(c) || (0x41...0x46).contains(c) || (0x61...0x66).contains(c)
    }

    private static func hexValue(_ c: UInt8) -> Int {
        switch c {
        case 0x30...0x39: Int(c - 0x30)
        case 0x41...0x46: Int(c - 0x41 + 10)
        default: Int(c - 0x61 + 10)
        }
    }
}
