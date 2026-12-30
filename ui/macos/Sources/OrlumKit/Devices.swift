// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation

/// What a device's lighting can do.
public struct Caps: Sendable, Hashable, Codable {
    public var direct: Bool
    public var perLed: Bool
    public var hardwareBrightness: Bool
    public var resizableZones: Bool
    public var saveToFlash: Bool
    public var hardwareModes: Bool
    public var outputFormat: OutputFormat

    public init(direct: Bool = false, perLed: Bool = false, hardwareBrightness: Bool = false, resizableZones: Bool = false,
                saveToFlash: Bool = false, hardwareModes: Bool = false, outputFormat: OutputFormat = .rgb) {
        self.direct = direct
        self.perLed = perLed
        self.hardwareBrightness = hardwareBrightness
        self.resizableZones = resizableZones
        self.saveToFlash = saveToFlash
        self.hardwareModes = hardwareModes
        self.outputFormat = outputFormat
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        direct = try c.decodeIfPresent(Bool.self, forKey: .direct) ?? false
        perLed = try c.decodeIfPresent(Bool.self, forKey: .perLed) ?? false
        hardwareBrightness = try c.decodeIfPresent(Bool.self, forKey: .hardwareBrightness) ?? false
        resizableZones = try c.decodeIfPresent(Bool.self, forKey: .resizableZones) ?? false
        saveToFlash = try c.decodeIfPresent(Bool.self, forKey: .saveToFlash) ?? false
        hardwareModes = try c.decodeIfPresent(Bool.self, forKey: .hardwareModes) ?? false
        outputFormat = try c.decodeIfPresent(OutputFormat.self, forKey: .outputFormat) ?? .rgb
    }

    private enum CodingKeys: String, CodingKey {
        case direct
        case perLed = "per_led"
        case hardwareBrightness = "hardware_brightness"
        case resizableZones = "resizable_zones"
        case saveToFlash = "save_to_flash"
        case hardwareModes = "hardware_modes"
        case outputFormat = "output_format"
    }
}

/// A zone's resize bounds.
public struct ResizableRange: Sendable, Hashable, Codable {
    public var min: Int
    public var max: Int

    public init(min: Int, max: Int) {
        self.min = min
        self.max = max
    }
}

/// One zone of a device.
public struct ZoneSummary: Sendable, Hashable, Codable, Identifiable {
    public var name: String
    public var shape: ZoneShape
    public var ledCount: Int
    public var resizable: ResizableRange?

    public var id: String { name }

    public init(name: String, shape: ZoneShape = .linear, ledCount: Int, resizable: ResizableRange? = nil) {
        self.name = name
        self.shape = shape
        self.ledCount = ledCount
        self.resizable = resizable
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        name = try c.decode(String.self, forKey: .name)
        shape = try c.decodeIfPresent(ZoneShape.self, forKey: .shape) ?? .linear
        ledCount = try c.decodeIfPresent(Int.self, forKey: .ledCount) ?? 0
        resizable = try c.decodeIfPresent(ResizableRange.self, forKey: .resizable)
    }

    private enum CodingKeys: String, CodingKey {
        case name, shape, resizable
        case ledCount = "led_count"
    }
}

/// One allowed value of an enum property.
public struct PropertyOption: Sendable, Hashable, Codable, Identifiable {
    public var value: String
    public var label: String

    public var id: String { value }

    public init(value: String, label: String) {
        self.value = value
        self.label = label
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        // The value may come as a number from a lenient daemon; keep it as text.
        if let s = try? c.decode(String.self, forKey: .value) {
            value = s
        } else {
            value = try c.decode(ParamValue.self, forKey: .value).description
        }
        label = try c.decodeIfPresent(String.self, forKey: .label) ?? value
    }

    private enum CodingKeys: String, CodingKey { case value, label }
}

/// The descriptor of one non-lighting property (battery, DPI, ...).
public struct PropertySpec: Sendable, Hashable, Codable, Identifiable {
    public var id: String
    public var group: PropertyGroup
    public var label: String
    public var access: PropertyAccess
    public var type: PropertyType
    public var min: Double?
    public var max: Double?
    public var step: Double?
    public var unit: PropertyUnit?
    public var options: [PropertyOption]
    /// True for readings that change on their own (sensors, battery).
    public var volatile: Bool
    public var persistence: PropertyPersistence
    public var hint: String?

    public init(id: String, group: PropertyGroup, label: String, access: PropertyAccess = .read, type: PropertyType,
                min: Double? = nil, max: Double? = nil, step: Double? = nil, unit: PropertyUnit? = nil,
                options: [PropertyOption] = [], volatile: Bool = false, persistence: PropertyPersistence = .none,
                hint: String? = nil) {
        self.id = id
        self.group = group
        self.label = label
        self.access = access
        self.type = type
        self.min = min
        self.max = max
        self.step = step
        self.unit = unit
        self.options = options
        self.volatile = volatile
        self.persistence = persistence
        self.hint = hint
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        group = try c.decodeIfPresent(PropertyGroup.self, forKey: .group) ?? .unknown("")
        label = try c.decodeIfPresent(String.self, forKey: .label) ?? id
        access = try c.decodeIfPresent(PropertyAccess.self, forKey: .access) ?? .read
        type = try c.decodeIfPresent(PropertyType.self, forKey: .type) ?? .unknown("")
        min = try c.decodeIfPresent(Double.self, forKey: .min)
        max = try c.decodeIfPresent(Double.self, forKey: .max)
        step = try c.decodeIfPresent(Double.self, forKey: .step)
        unit = try c.decodeIfPresent(PropertyUnit.self, forKey: .unit)
        options = try c.decodeIfPresent([PropertyOption].self, forKey: .options) ?? []
        volatile = try c.decodeIfPresent(Bool.self, forKey: .volatile) ?? false
        persistence = try c.decodeIfPresent(PropertyPersistence.self, forKey: .persistence) ?? .none
        hint = try c.decodeIfPresent(String.self, forKey: .hint)
    }

    private enum CodingKeys: String, CodingKey {
        case id, group, label, access, type, min, max, step, unit, options, volatile, persistence, hint
    }

    /// True when the property can be changed (`read_write`).
    public var isWritable: Bool { access == .readWrite }
}

/// A connected device as `devices.list` and the `device.*` notifications describe it.
public struct DeviceSummary: Sendable, Hashable, Codable, Identifiable {
    public var id: String
    public var kind: DeviceKind
    public var vendor: String
    public var name: String
    public var location: String
    public var serial: String?
    public var status: DeviceStatus
    /// The daemon's hint for a device that needs attention.
    public var hint: String?
    public var zones: [ZoneSummary]
    /// Hardware mode names.
    public var modes: [String]
    public var caps: Caps
    public var minFrameIntervalMs: Int?
    public var keepaliveIntervalMs: Int?
    /// Driver-supplied stable model key.
    public var model: String?
    public var firmwareVersion: String?
    public var properties: [PropertySpec]
    /// Its driver has not been confirmed on real hardware.
    public var experimental: Bool
    /// The driver's name, as `drivers.set` takes it.
    public var driver: String?
    /// The driver is switched off.
    public var switchedOff: Bool

    public init(id: String, kind: DeviceKind, vendor: String = "", name: String, location: String = "",
                serial: String? = nil, status: DeviceStatus = .ok, hint: String? = nil, zones: [ZoneSummary] = [],
                modes: [String] = [], caps: Caps = Caps(), minFrameIntervalMs: Int? = 16,
                keepaliveIntervalMs: Int? = nil, model: String? = nil, firmwareVersion: String? = nil,
                properties: [PropertySpec] = [], experimental: Bool = false, driver: String? = nil,
                switchedOff: Bool = false) {
        self.id = id
        self.kind = kind
        self.vendor = vendor
        self.name = name
        self.location = location
        self.serial = serial
        self.status = status
        self.hint = hint
        self.zones = zones
        self.modes = modes
        self.caps = caps
        self.minFrameIntervalMs = minFrameIntervalMs
        self.keepaliveIntervalMs = keepaliveIntervalMs
        self.model = model
        self.firmwareVersion = firmwareVersion
        self.properties = properties
        self.experimental = experimental
        self.driver = driver
        self.switchedOff = switchedOff
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        kind = try c.decodeIfPresent(DeviceKind.self, forKey: .kind) ?? .other
        vendor = try c.decodeIfPresent(String.self, forKey: .vendor) ?? ""
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? id
        location = try c.decodeIfPresent(String.self, forKey: .location) ?? ""
        serial = try c.decodeIfPresent(String.self, forKey: .serial)
        status = try c.decodeIfPresent(DeviceStatus.self, forKey: .status) ?? .ok
        hint = try c.decodeIfPresent(String.self, forKey: .hint)
        zones = try c.decodeIfPresent([ZoneSummary].self, forKey: .zones) ?? []
        modes = try c.decodeIfPresent([String].self, forKey: .modes) ?? []
        caps = try c.decodeIfPresent(Caps.self, forKey: .caps) ?? Caps()
        minFrameIntervalMs = try c.decodeIfPresent(Int.self, forKey: .minFrameIntervalMs)
        keepaliveIntervalMs = try c.decodeIfPresent(Int.self, forKey: .keepaliveIntervalMs)
        model = try c.decodeIfPresent(String.self, forKey: .model)
        firmwareVersion = try c.decodeIfPresent(String.self, forKey: .firmwareVersion)
        properties = try c.decodeIfPresent([PropertySpec].self, forKey: .properties) ?? []
        experimental = try c.decodeIfPresent(Bool.self, forKey: .experimental) ?? false
        driver = try c.decodeIfPresent(String.self, forKey: .driver)
        switchedOff = try c.decodeIfPresent(Bool.self, forKey: .switchedOff) ?? false
    }

    private enum CodingKeys: String, CodingKey {
        case id, kind, vendor, name, location, serial, status, hint, zones, modes, caps, model, properties
        case experimental, driver
        case minFrameIntervalMs = "min_frame_interval_ms"
        case keepaliveIntervalMs = "keepalive_interval_ms"
        case firmwareVersion = "firmware_version"
        case switchedOff = "switched_off"
    }

    /// True when the device has lights (at least one zone).
    public var hasLights: Bool { !zones.isEmpty }

    /// The number of lights over every zone.
    public var ledCount: Int { zones.reduce(0) { $0 + $1.ledCount } }
}

/// The position of a light inside its zone.
public struct LedPosition: Sendable, Hashable, Codable {
    public var x: Double
    public var y: Double

    public init(x: Double, y: Double) {
        self.x = x
        self.y = y
    }
}

/// One light of a zone.
public struct Led: Sendable, Hashable, Codable {
    public var name: String
    public var localPos: LedPosition?

    public init(name: String, localPos: LedPosition? = nil) {
        self.name = name
        self.localPos = localPos
    }

    private enum CodingKeys: String, CodingKey {
        case name
        case localPos = "local_pos"
    }
}

/// The lights of one zone (`devices.get` `zone_leds`).
public struct ZoneLeds: Sendable, Hashable, Codable {
    public var zone: String
    public var leds: [Led]

    public init(zone: String, leds: [Led]) {
        self.zone = zone
        self.leds = leds
    }
}

/// Full device details (`devices.get`): the summary plus hardware mode schemas and light lists.
public struct DeviceDetail: Sendable, Hashable, Codable, Identifiable {
    public var summary: DeviceSummary
    public var modeParams: [ModeInfo]
    public var zoneLeds: [ZoneLeds]

    public var id: String { summary.id }

    public init(summary: DeviceSummary, modeParams: [ModeInfo] = [], zoneLeds: [ZoneLeds] = []) {
        self.summary = summary
        self.modeParams = modeParams
        self.zoneLeds = zoneLeds
    }

    public init(from decoder: any Decoder) throws {
        summary = try DeviceSummary(from: decoder)
        let c = try decoder.container(keyedBy: CodingKeys.self)
        modeParams = try c.decodeIfPresent([ModeInfo].self, forKey: .modeParams) ?? []
        zoneLeds = try c.decodeIfPresent([ZoneLeds].self, forKey: .zoneLeds) ?? []
    }

    public func encode(to encoder: any Encoder) throws {
        try summary.encode(to: encoder)
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(modeParams, forKey: .modeParams)
        try c.encode(zoneLeds, forKey: .zoneLeds)
    }

    private enum CodingKeys: String, CodingKey {
        case modeParams = "mode_params"
        case zoneLeds = "zone_leds"
    }
}

/// Result of `devices.rescan`.
public struct RescanResult: Sendable, Hashable, Codable {
    public var added: [String]
    public var removed: [String]
    public var opening: [String]

    public init(added: [String] = [], removed: [String] = [], opening: [String] = []) {
        self.added = added
        self.removed = removed
        self.opening = opening
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        added = try c.decodeIfPresent([String].self, forKey: .added) ?? []
        removed = try c.decodeIfPresent([String].self, forKey: .removed) ?? []
        opening = try c.decodeIfPresent([String].self, forKey: .opening) ?? []
    }

    private enum CodingKeys: String, CodingKey { case added, removed, opening }
}

/// A value read earlier (`properties.get` `last`).
public struct LastReading: Sendable, Hashable, Codable {
    public var value: ParamValue
    /// RFC 3339 time it was read.
    public var at: String

    public init(value: ParamValue, at: String) {
        self.value = value
        self.at = at
    }
}

/// One device's property values (`properties.get`).
public struct DeviceProperties: Sendable, Hashable, Codable, Identifiable {
    public var id: String
    public var values: [String: ParamValue]
    /// Ids that could not be read right now.
    public var unavailable: [String]
    /// The last value of `unavailable` ids read since the daemon started.
    public var last: [String: LastReading]

    public init(id: String, values: [String: ParamValue], unavailable: [String] = [], last: [String: LastReading] = [:]) {
        self.id = id
        self.values = values
        self.unavailable = unavailable
        self.last = last
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        values = try c.decodeIfPresent([String: ParamValue].self, forKey: .values) ?? [:]
        unavailable = try c.decodeIfPresent([String].self, forKey: .unavailable) ?? []
        last = try c.decodeIfPresent([String: LastReading].self, forKey: .last) ?? [:]
    }

    private enum CodingKeys: String, CodingKey { case id, values, unavailable, last }
}
