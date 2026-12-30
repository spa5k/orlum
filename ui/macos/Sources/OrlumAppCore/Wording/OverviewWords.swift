// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import OrlumKit

/// Something on Overview's "Needs attention" list.
public struct AttentionItem: Sendable, Equatable, Identifiable {
    /// What is wrong ("Aula F75 isn't responding").
    public var title: String
    /// What to do about it.
    public var detail: String
    /// The button's words, or nil.
    public var action: String?
    /// The device it is about, if any.
    public var deviceId: String?

    public var id: String { (deviceId ?? "") + "|" + title }

    public init(title: String, detail: String, action: String?, deviceId: String? = nil) {
        self.title = title
        self.detail = detail
        self.action = action
        self.deviceId = deviceId
    }
}

/// The words of the Overview page (ported from `HomeWords`).
public enum OverviewWords {
    /// A battery below this (percent) needs charging soon.
    public static let lowBattery: Double = 15

    /// "3 devices · everything is working", "1 device · 1 thing needs attention", "Welcome to Orlum".
    public static func statusLine(devices: Int, needsAttention: Int) -> String {
        if devices == 0 { return "Welcome to Orlum" }
        let count = devices == 1 ? "1 device" : "\(devices) devices"
        switch needsAttention {
        case 0: return "\(count) · everything is working"
        case 1: return "\(count) · 1 thing needs attention"
        default: return "\(count) · \(needsAttention) things need attention"
        }
    }

    /// "1 device", "3 devices"; nil when unknown.
    public static func devices(_ count: Int?) -> String? {
        guard let count else { return nil }
        return count == 1 ? "1 device" : "\(count) devices"
    }

    /// True when a battery needs charging soon: below ``lowBattery`` and not charging.
    public static func isLowBattery(level: Double?, charging: Bool?) -> Bool {
        guard let level else { return false }
        return level < lowBattery && charging != true
    }

    /// A battery that is running out.
    public static func lowBatteryItem(name: String, level: Double, deviceId: String? = nil) -> AttentionItem {
        AttentionItem(title: "\(name) battery is low (\(Int(level.rounded()))%)", detail: "Plug it in to charge it soon.",
                      action: nil, deviceId: deviceId)
    }

    /// A device that is not working, or nil when it needs nothing (working, asleep, or not supported).
    public static func deviceItem(name: String, status: DeviceStatus, asleep: Bool, deviceId: String? = nil) -> AttentionItem? {
        if asleep { return nil }
        switch status {
        case .ok, .unsupported:
            return nil
        case .busy:
            return AttentionItem(title: "\(name) is in use by another app", detail: "Close the other lighting app, then try again.",
                                 action: "Try Again", deviceId: deviceId)
        case .accessDenied:
            return AttentionItem(title: "\(name) needs permission", detail: "Open it to see how to let Orlum use it.",
                                 action: "Open", deviceId: deviceId)
        case .offline:
            return AttentionItem(title: "\(name) can't be reached", detail: "Check that it is plugged in and switched on, then try again.",
                                 action: "Try Again", deviceId: deviceId)
        case .error, .unknown:
            return AttentionItem(title: "\(name) isn't responding", detail: "Unplug it and plug it back in, then try again.",
                                 action: "Try Again", deviceId: deviceId)
        }
    }

    /// Other lighting apps that are running.
    public static func conflictItem(apps: [String]) -> AttentionItem? {
        guard !apps.isEmpty else { return nil }
        let names: String = switch apps.count {
        case 1: apps[0]
        case 2: "\(apps[0]) and \(apps[1])"
        default: "\(apps[0]), \(apps[1]) and \(apps.count - 2) more"
        }
        return AttentionItem(title: apps.count == 1 ? "\(names) is running" : "\(names) are running",
                             detail: "Another lighting app can change your lights too. Close it to keep your look.",
                             action: "Show Me")
    }

    /// The lights summary: a title that says what is on and a line that says where.
    ///
    /// - Parameters:
    ///   - looks: the look of every device whose lights are on (``LookWords/describe(_:effects:)``); empty when off.
    ///   - lit: how many devices have lights.
    ///   - profile: the title of the profile that is on, or nil.
    public static func lights(looks: [String], lit: Int, profile: String?) -> (title: String, line: String) {
        if looks.isEmpty { return ("Lights off", "") }
        var distinct: [String] = []
        for l in looks where !distinct.contains(l) { distinct.append(l) }
        let what = distinct.count == 1 ? distinct[0] : "Different looks"
        let place: String = lit <= 1 ? ""
            : looks.count >= lit ? (lit == 2 ? "on both devices" : "on all \(lit) devices")
            : "on \(looks.count) of \(lit) devices"
        if let profile { return (profile, place.isEmpty ? what : "\(what) \(place)") }
        return (what, Words.capitalized(place))
    }
}

/// What a source looks like, in words.
public enum LookWords {
    /// "Off", "Red", "Rainbow wave", "Breathing", "Custom colours", "Hardware: Wave", "Not set by Orlum".
    public static func describe(_ source: Source?, effects: [EffectInfo] = []) -> String {
        switch source {
        case nil: return "Not set by Orlum"
        case .off?: return "Off"
        case .staticColors(let colors)?:
            var unique: [String] = []
            for c in colors.map({ $0.lowercased() }) where !unique.contains(c) { unique.append(c) }
            if unique.count == 1, let name = ColourNames.name(of: unique[0]) { return name }
            return unique.count == 1 ? "One colour" : "Several colours"
        case .effect(let id, _)?: return EffectWords.name(id, effects: effects)
        case .hardwareMode(let name, _)?: return "\(name) (built in)"
        case .external?: return "Set by another app"
        case .unknown?: return "Something new"
        }
    }
}

/// Names of the quick colours and a rough name for any colour.
public enum ColourNames {
    /// The quick colours offered across the app (ported from `QuickColours.Standard`).
    public static let standard: [(name: String, hex: String)] = [
        ("Warm white", "#fff1dc"), ("Red", "#ff0000"), ("Orange", "#ff7a00"), ("Green", "#00d04a"), ("Blue", "#1f5bff"),
        ("Purple", "#8a2be2"),
    ]

    /// The Lighting page's wider set, warm to cool (ported from `QuickColours.Wide`).
    public static let wide: [(name: String, hex: String)] = [
        ("Warm white", "#fff1dc"), ("Orange", "#ff7a00"), ("Red", "#ff0000"), ("Pink", "#ff3fa4"), ("Purple", "#8a2be2"),
        ("Blue", "#1f5bff"), ("Teal", "#00c2c7"), ("Green", "#00d04a"),
    ]

    /// A name for `hex`: a quick colour's name, white, black, or the nearest hue word; nil for a bad colour.
    public static func name(of hex: String) -> String? {
        guard let norm = Hex.normalized(hex) else { return nil }
        if let quick = wide.first(where: { $0.hex == norm }) ?? standard.first(where: { $0.hex == norm }) { return quick.name }
        guard let c = Hex.components(norm) else { return nil }
        let r = Double(c.r) / 255, g = Double(c.g) / 255, b = Double(c.b) / 255
        let maxV = max(r, g, b), minV = min(r, g, b)
        if maxV < 0.08 { return "Black" }
        if maxV - minV < 0.12 { return maxV > 0.85 ? "White" : "Grey" }
        var hue: Double
        let d = maxV - minV
        if maxV == r { hue = (g - b) / d } else if maxV == g { hue = (b - r) / d + 2 } else { hue = (r - g) / d + 4 }
        hue *= 60
        if hue < 0 { hue += 360 }
        switch hue {
        case ..<15: return "Red"
        case ..<45: return "Orange"
        case ..<70: return "Yellow"
        case ..<160: return "Green"
        case ..<200: return "Teal"
        case ..<255: return "Blue"
        case ..<290: return "Purple"
        case ..<335: return "Pink"
        default: return "Red"
        }
    }
}
