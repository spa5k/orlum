// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import OrlumKit

/// A section of a device page.
public enum DeviceSectionKind: String, Sendable, Equatable, CaseIterable {
    case lighting, battery, connection, pointer, buttons, audio, microphone, power, sensors, fans, other
    /// The read-only battery, connection and pointer readings of a device without lights.
    case status
}

/// One section of a device page with the properties it shows (empty for Lighting).
public struct DeviceSection: Sendable, Equatable, Identifiable {
    public var kind: DeviceSectionKind
    public var title: String
    public var properties: [PropertySpec]

    public var id: String { kind.rawValue }

    public init(kind: DeviceSectionKind, title: String, properties: [PropertySpec]) {
        self.kind = kind
        self.title = title
        self.properties = properties
    }
}

/// Which sections a device page shows, in which order (ported from `DeviceSectionPlanner`).
public enum DeviceSectionPlanner {
    private static let defaultOrder: [DeviceSectionKind] = [.lighting, .battery, .connection, .pointer, .buttons, .audio, .microphone, .power, .sensors, .fans, .other]
    private static let mouseOrder: [DeviceSectionKind] = [.buttons, .pointer, .battery, .connection, .power, .lighting, .audio, .microphone, .sensors, .fans, .other]
    private static let headsetOrder: [DeviceSectionKind] = [.battery, .connection, .audio, .microphone, .power, .lighting, .buttons, .pointer, .sensors, .fans, .other]
    private static let microphoneOrder: [DeviceSectionKind] = [.microphone, .audio, .battery, .connection, .power, .lighting, .buttons, .pointer, .sensors, .fans, .other]
    private static let gpuOrder: [DeviceSectionKind] = [.sensors, .fans, .lighting, .power, .battery, .connection, .pointer, .buttons, .audio, .microphone, .other]
    private static let coolingOrder: [DeviceSectionKind] = [.lighting, .sensors, .fans, .power, .battery, .connection, .pointer, .buttons, .audio, .microphone, .other]
    private static let systemOrder: [DeviceSectionKind] = [.sensors, .fans, .power, .lighting, .battery, .connection, .pointer, .buttons, .audio, .microphone, .other]

    /// The sections of a working device's page; empty for a device that is not `ok` (its header says why).
    ///
    /// Writable properties always show. Sensor and fan readings that are unavailable with no value are left out;
    /// battery, connection and pointer readings always show.
    public static func sections(for device: DeviceSummary, propertiesSupported: Bool = true,
                                values: [String: ParamValue] = [:], unavailable: Set<String> = []) -> [DeviceSection] {
        guard device.status == .ok else { return [] }
        let hasLighting = device.hasLights
        var grouped: [DeviceSectionKind: [PropertySpec]] = [:]
        var readings: [PropertySpec] = []
        if propertiesSupported {
            for spec in device.properties {
                if !spec.isWritable && unavailable.contains(spec.id) && !isStatusReading(spec.group) && values[spec.id] == nil {
                    continue
                }
                if !hasLighting && !spec.isWritable && isStatusReading(spec.group) {
                    readings.append(spec)
                    continue
                }
                grouped[section(for: spec.group), default: []].append(spec)
            }
        }
        var result: [DeviceSection] = []
        if !readings.isEmpty { result.append(DeviceSection(kind: .status, title: title(.status, kind: device.kind), properties: readings)) }
        for kind in order(for: device.kind) {
            if kind == .lighting {
                if hasLighting { result.append(DeviceSection(kind: .lighting, title: title(.lighting, kind: device.kind), properties: [])) }
            } else if let props = grouped[kind], !props.isEmpty {
                result.append(DeviceSection(kind: kind, title: title(kind, kind: device.kind), properties: props))
            }
        }
        return result
    }

    /// The section a property group goes to.
    public static func section(for group: PropertyGroup) -> DeviceSectionKind {
        switch group {
        case .battery: .battery
        case .connection: .connection
        case .pointer: .pointer
        case .buttons: .buttons
        case .audio: .audio
        case .microphone: .microphone
        case .power: .power
        case .sensors: .sensors
        case .fans: .fans
        case .unknown: .other
        }
    }

    /// A section's title.
    public static func title(_ section: DeviceSectionKind, kind: DeviceKind = .other) -> String {
        switch section {
        case .lighting: "Lighting"
        case .battery: "Battery"
        case .connection: "Connection"
        case .pointer: "Pointer"
        case .buttons: "Buttons"
        case .audio: "Sound"
        case .microphone: "Microphone"
        case .power: kind == .mouse ? "Sleep" : "Power"
        case .sensors: "Readings"
        case .fans: "Fans"
        case .other: "Other Settings"
        case .status: "Status"
        }
    }

    private static func isStatusReading(_ group: PropertyGroup) -> Bool {
        group == .battery || group == .connection || group == .pointer
    }

    private static func order(for kind: DeviceKind) -> [DeviceSectionKind] {
        switch kind {
        case .mouse: mouseOrder
        case .headset: headsetOrder
        case .microphone: microphoneOrder
        case .gpu: gpuOrder
        case .motherboard, .cooler, .fanHub: coolingOrder
        case .system: systemOrder
        default: defaultOrder
        }
    }
}

/// Words for device properties: titles, captions and values.
public enum PropertyWords {
    /// The app's title for a property, with an optional caption; the daemon's label for ids the app does not know.
    public static func describe(_ spec: PropertySpec, kind: DeviceKind) -> (title: String, caption: String?) {
        switch spec.id {
        case "pointer.dpi": ("Pointer speed", nil)
        case "pointer.polling_rate_hz": ("Smoothness", "Smoother movement uses a little more battery.")
        case "connection.type": ("Connected by", nil)
        case "connection.link": ("Wireless link", nil)
        case "battery.level": ("Battery", nil)
        case "battery.charging": ("Charging", nil)
        case "audio.sidetone": ("Hear my voice", nil)
        case "audio.sidetone_level": ("How loud", nil)
        case "audio.eq_preset": ("Sound style", nil)
        case "mic.gain": ("Microphone volume", nil)
        case "mic.mute": ("Mute microphone", nil)
        case "mic.monitor": ("Hear my voice", "Play your microphone through the headset.")
        case "power.auto_off_minutes": (kind == .mouse ? "Go to sleep when not used" : "Turn off when not used", nil)
        default: (spec.label.trimmingCharacters(in: .whitespaces).isEmpty ? spec.id : spec.label, spec.hint)
        }
    }

    /// A value as text: "On", "1600 dpi", "48%", "48 °C", an option's label.
    public static func format(_ value: ParamValue?, spec: PropertySpec) -> String {
        guard let value else { return "" }
        switch value {
        case .bool(let b): return b ? "On" : "Off"
        case .number(let d): return format(number: d, unit: spec.unit)
        case .string(let s), .color(let s): return spec.options.first { $0.value == s }?.label ?? s
        case .colorList(let l): return l.joined(separator: ", ")
        }
    }

    /// A number with its unit: `%` and `°C` follow the number directly, other units after a space.
    public static func format(number: Double, unit: PropertyUnit?) -> String {
        let text: String = (number.rounded() == number && abs(number) < 1e15)
            ? String(Int64(number))
            : String(format: "%.1f", number)
        guard let unit, !unit.suffix.isEmpty else { return text }
        switch unit {
        case .percent: return "\(text)%"
        case .celsius: return "\(text)\u{00A0}°C"
        default: return "\(text) \(unit.suffix)"
        }
    }

    /// The words people may type to find a property.
    public static func synonyms(_ id: String) -> [String] {
        switch id {
        case "pointer.dpi": return ["dpi", "cpi", "sensitivity", "mouse speed"]
        case "pointer.polling_rate_hz": return ["polling rate", "report rate", "hz", "response time"]
        case "battery.level": return ["battery", "charge", "power left"]
        case "audio.sidetone", "audio.sidetone_level": return ["sidetone", "hear my voice", "hear myself"]
        case "audio.eq_preset": return ["equalizer", "eq", "sound style", "preset"]
        case "mic.gain": return ["mic volume", "gain", "microphone level"]
        case "mic.mute": return ["mute", "mic off"]
        case "mic.monitor": return ["hear myself", "monitoring"]
        case "power.auto_off_minutes": return ["sleep", "auto off", "timeout", "standby"]
        default:
            if id.hasPrefix("buttons.") { return ["remap", "button mapping", "keybinding"] }
            if id.hasPrefix("audio.eq.band") { return ["equalizer", "eq", "bass", "treble"] }
            if id.hasPrefix("temp.") { return ["temperature", "heat", "degrees"] }
            if id.hasPrefix("load.") { return ["usage", "load", "busy"] }
            if id.hasPrefix("fan.") { return ["fan", "rpm", "cooling"] }
            if id.hasPrefix("connection.") { return ["wireless", "connection", "signal"] }
            return []
        }
    }
}

/// Plain words for temperatures and loads (ported from `ReadingWords`).
public enum ReadingWords {
    /// A temperature in a word.
    public static func temperature(_ celsius: Double) -> String {
        switch celsius {
        case ..<50: "Cool"
        case ..<75: "Warm"
        case ..<88: "Hot"
        default: "Very hot"
        }
    }

    /// A load in a word.
    public static func load(_ percent: Double) -> String {
        switch percent {
        case ..<10: "Nearly idle"
        case ..<50: "Light work"
        case ..<85: "Busy"
        default: "Working hard"
        }
    }
}
