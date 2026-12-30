// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation

/// A string enum on the wire that keeps values it does not know as `unknown(String)` instead of failing.
public protocol WireEnum: Codable, Hashable, Sendable, CustomStringConvertible {
    /// Creates the value for a wire string; unknown strings become the `unknown` case.
    init(wireName: String)
    /// The wire string.
    var wireName: String { get }
}

extension WireEnum {
    public init(from decoder: any Decoder) throws {
        self.init(wireName: try decoder.singleValueContainer().decode(String.self))
    }

    public func encode(to encoder: any Encoder) throws {
        var c = encoder.singleValueContainer()
        try c.encode(wireName)
    }

    public var description: String { wireName }
}

/// Device kinds (`kind:` selector values).
public enum DeviceKind: WireEnum, CaseIterable {
    case motherboard, dram, gpu, keyboard, mouse, mousepad, headset, cooler, fanHub, ledStrip, light, speaker
    case microphone, system, other
    /// A kind from a newer daemon.
    case unknown(String)

    /// The known kinds in the daemon's order.
    public static let allCases: [DeviceKind] = [
        .motherboard, .dram, .gpu, .keyboard, .mouse, .mousepad, .headset, .cooler, .fanHub, .ledStrip, .light,
        .speaker, .microphone, .system, .other,
    ]

    public init(wireName: String) {
        self = Self.allCases.first { $0.wireName == wireName } ?? .unknown(wireName)
    }

    public var wireName: String {
        switch self {
        case .motherboard: "motherboard"
        case .dram: "dram"
        case .gpu: "gpu"
        case .keyboard: "keyboard"
        case .mouse: "mouse"
        case .mousepad: "mousepad"
        case .headset: "headset"
        case .cooler: "cooler"
        case .fanHub: "fan_hub"
        case .ledStrip: "led_strip"
        case .light: "light"
        case .speaker: "speaker"
        case .microphone: "microphone"
        case .system: "system"
        case .other: "other"
        case .unknown(let s): s
        }
    }
}

/// A device's connection state.
public enum DeviceStatus: WireEnum {
    case ok, offline, busy, accessDenied, unsupported, error
    /// A status from a newer daemon.
    case unknown(String)

    public init(wireName: String) {
        switch wireName {
        case "ok": self = .ok
        case "offline": self = .offline
        case "busy": self = .busy
        case "access_denied": self = .accessDenied
        case "unsupported": self = .unsupported
        case "error": self = .error
        default: self = .unknown(wireName)
        }
    }

    public var wireName: String {
        switch self {
        case .ok: "ok"
        case .offline: "offline"
        case .busy: "busy"
        case .accessDenied: "access_denied"
        case .unsupported: "unsupported"
        case .error: "error"
        case .unknown(let s): s
        }
    }
}

/// The layout of a zone.
public enum ZoneShape: WireEnum {
    case single, linear, matrix
    case unknown(String)

    public init(wireName: String) {
        switch wireName {
        case "single": self = .single
        case "linear": self = .linear
        case "matrix": self = .matrix
        default: self = .unknown(wireName)
        }
    }

    public var wireName: String {
        switch self {
        case .single: "single"
        case .linear: "linear"
        case .matrix: "matrix"
        case .unknown(let s): s
        }
    }
}

/// A device's colour output format.
public enum OutputFormat: WireEnum {
    case rgb, rgbw
    case unknown(String)

    public init(wireName: String) {
        switch wireName {
        case "rgb": self = .rgb
        case "rgbw": self = .rgbw
        default: self = .unknown(wireName)
        }
    }

    public var wireName: String {
        switch self {
        case .rgb: "rgb"
        case .rgbw: "rgbw"
        case .unknown(let s): s
        }
    }
}

/// The per-device outcome of a mutation.
public enum Outcome: WireEnum {
    case applied, deferred, skipped, absent, failed
    case unknown(String)

    public init(wireName: String) {
        switch wireName {
        case "applied": self = .applied
        case "deferred": self = .deferred
        case "skipped": self = .skipped
        case "absent": self = .absent
        case "failed": self = .failed
        default: self = .unknown(wireName)
        }
    }

    public var wireName: String {
        switch self {
        case .applied: "applied"
        case .deferred: "deferred"
        case .skipped: "skipped"
        case .absent: "absent"
        case .failed: "failed"
        case .unknown(let s): s
        }
    }
}

/// What happened to a profile, in `profile.changed`.
public enum ProfileAction: WireEnum {
    case loaded, saved, deleted, updated
    case unknown(String)

    public init(wireName: String) {
        switch wireName {
        case "loaded": self = .loaded
        case "saved": self = .saved
        case "deleted": self = .deleted
        case "updated": self = .updated
        default: self = .unknown(wireName)
        }
    }

    public var wireName: String {
        switch self {
        case .loaded: "loaded"
        case .saved: "saved"
        case .deleted: "deleted"
        case .updated: "updated"
        case .unknown(let s): s
        }
    }
}

/// The group a device property belongs to.
public enum PropertyGroup: WireEnum, CaseIterable {
    case battery, connection, pointer, buttons, audio, microphone, power, fans, sensors
    case unknown(String)

    public static let allCases: [PropertyGroup] = [
        .battery, .connection, .pointer, .buttons, .audio, .microphone, .power, .fans, .sensors,
    ]

    public init(wireName: String) {
        self = Self.allCases.first { $0.wireName == wireName } ?? .unknown(wireName)
    }

    public var wireName: String {
        switch self {
        case .battery: "battery"
        case .connection: "connection"
        case .pointer: "pointer"
        case .buttons: "buttons"
        case .audio: "audio"
        case .microphone: "microphone"
        case .power: "power"
        case .fans: "fans"
        case .sensors: "sensors"
        case .unknown(let s): s
        }
    }
}

/// Whether a property can be changed.
public enum PropertyAccess: WireEnum {
    case read, readWrite
    case unknown(String)

    public init(wireName: String) {
        switch wireName {
        case "read": self = .read
        case "read_write": self = .readWrite
        default: self = .unknown(wireName)
        }
    }

    public var wireName: String {
        switch self {
        case .read: "read"
        case .readWrite: "read_write"
        case .unknown(let s): s
        }
    }
}

/// The value type of a property.
public enum PropertyType: WireEnum {
    case bool, number, enumeration
    case unknown(String)

    public init(wireName: String) {
        switch wireName {
        case "bool": self = .bool
        case "number": self = .number
        case "enum": self = .enumeration
        default: self = .unknown(wireName)
        }
    }

    public var wireName: String {
        switch self {
        case .bool: "bool"
        case .number: "number"
        case .enumeration: "enum"
        case .unknown(let s): s
        }
    }
}

/// The unit of a number property.
public enum PropertyUnit: WireEnum {
    case percent, celsius, rpm, hz, dpi, db, minutes
    case unknown(String)

    public init(wireName: String) {
        switch wireName {
        case "percent": self = .percent
        case "celsius": self = .celsius
        case "rpm": self = .rpm
        case "hz": self = .hz
        case "dpi": self = .dpi
        case "db": self = .db
        case "minutes": self = .minutes
        default: self = .unknown(wireName)
        }
    }

    public var wireName: String {
        switch self {
        case .percent: "percent"
        case .celsius: "celsius"
        case .rpm: "rpm"
        case .hz: "hz"
        case .dpi: "dpi"
        case .db: "db"
        case .minutes: "minutes"
        case .unknown(let s): s
        }
    }

    /// The short suffix shown after a value: `%`, `°C`, `rpm`, `Hz`, `dpi`, `dB`, `min`.
    public var suffix: String {
        switch self {
        case .percent: "%"
        case .celsius: "°C"
        case .rpm: "rpm"
        case .hz: "Hz"
        case .dpi: "dpi"
        case .db: "dB"
        case .minutes: "min"
        case .unknown: ""
        }
    }
}

/// Where a written property value is kept.
public enum PropertyPersistence: WireEnum {
    case device, daemon, none
    case unknown(String)

    public init(wireName: String) {
        switch wireName {
        case "device": self = .device
        case "daemon": self = .daemon
        case "none": self = .none
        default: self = .unknown(wireName)
        }
    }

    public var wireName: String {
        switch self {
        case .device: "device"
        case .daemon: "daemon"
        case .none: "none"
        case .unknown(let s): s
        }
    }
}

/// A direction of a hardware mode or effect.
public enum Direction: WireEnum {
    case left, right, up, down, horizontal, vertical, clockwise, counterClockwise, inward, outward
    case unknown(String)

    public init(wireName: String) {
        switch wireName {
        case "left": self = .left
        case "right": self = .right
        case "up": self = .up
        case "down": self = .down
        case "horizontal": self = .horizontal
        case "vertical": self = .vertical
        case "clockwise": self = .clockwise
        case "counter_clockwise": self = .counterClockwise
        case "inward": self = .inward
        case "outward": self = .outward
        default: self = .unknown(wireName)
        }
    }

    public var wireName: String {
        switch self {
        case .left: "left"
        case .right: "right"
        case .up: "up"
        case .down: "down"
        case .horizontal: "horizontal"
        case .vertical: "vertical"
        case .clockwise: "clockwise"
        case .counterClockwise: "counter_clockwise"
        case .inward: "inward"
        case .outward: "outward"
        case .unknown(let s): s
        }
    }
}

/// The kind of client in `daemon.hello` and `daemon.status`.
public enum ClientKind: WireEnum {
    case ui, cli, mcp, bridge, other
    case unknown(String)

    public init(wireName: String) {
        switch wireName {
        case "ui": self = .ui
        case "cli": self = .cli
        case "mcp": self = .mcp
        case "bridge": self = .bridge
        case "other": self = .other
        default: self = .unknown(wireName)
        }
    }

    public var wireName: String {
        switch self {
        case .ui: "ui"
        case .cli: "cli"
        case .mcp: "mcp"
        case .bridge: "bridge"
        case .other: "other"
        case .unknown(let s): s
        }
    }
}
