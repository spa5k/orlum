// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import OrlumKit

/// Names, nouns, SF Symbols and order of the device kinds (ported from the Windows app's `NavigationModel`).
public enum KindWords {
    /// Kinds with the most to set up, listed first.
    public static let leadingKinds: [DeviceKind] = [.mouse, .keyboard, .headset, .microphone, .gpu, .motherboard]

    /// The position of a kind in device lists: ``leadingKinds``, then the daemon's kind order, then unknown kinds.
    public static func order(_ kind: DeviceKind) -> Int {
        if let i = leadingKinds.firstIndex(of: kind) { return i }
        if let at = DeviceKind.allCases.firstIndex(of: kind) { return leadingKinds.count + at }
        return leadingKinds.count + DeviceKind.allCases.count
    }

    /// The name of a kind as titles show it: "Mouse", "Graphics card", "Light strip".
    public static func title(_ kind: DeviceKind) -> String {
        switch kind {
        case .mouse: "Mouse"
        case .keyboard: "Keyboard"
        case .headset: "Headset"
        case .microphone: "Microphone"
        case .gpu: "Graphics card"
        case .motherboard: "Motherboard"
        case .dram: "Memory"
        case .mousepad: "Mouse pad"
        case .cooler: "Cooler"
        case .fanHub: "Fan controller"
        case .ledStrip: "Light strip"
        case .light: "Lights"
        case .speaker: "Speakers"
        case .system: "This Mac"
        case .other: "Other devices"
        case .unknown(let raw): Words.readable(raw, fallback: "Device")
        }
    }

    /// The plural for the Lighting page's kind picker: "Keyboards", "Mice", "Light strips".
    public static func plural(_ kind: DeviceKind) -> String {
        switch kind {
        case .mouse: "Mice"
        case .keyboard: "Keyboards"
        case .headset: "Headsets"
        case .microphone: "Microphones"
        case .gpu: "Graphics cards"
        case .motherboard: "Motherboards"
        case .dram: "Memory"
        case .mousepad: "Mouse pads"
        case .cooler: "Coolers"
        case .fanHub: "Fan controllers"
        case .ledStrip: "Light strips"
        case .light: "Lights"
        case .speaker: "Speakers"
        case .system: "This Mac"
        case .other: "Other devices"
        case .unknown(let raw): Words.readable(raw, fallback: "Devices")
        }
    }

    /// Lower-case noun for sentences: "the mouse", "the graphics card".
    public static func noun(_ kind: DeviceKind) -> String {
        switch kind {
        case .gpu: "graphics card"
        case .dram: "memory"
        case .light: "light"
        case .speaker: "speaker"
        case .other, .system: "device"
        default: title(kind).lowercased()
        }
    }

    /// The SF Symbol for a kind.
    public static func symbol(_ kind: DeviceKind) -> String {
        switch kind {
        case .keyboard: "keyboard"
        case .mouse: "computermouse"
        case .mousepad: "rectangle.and.hand.point.up.left"
        case .headset: "headphones"
        case .microphone: "mic"
        case .speaker: "hifispeaker"
        case .ledStrip: "light.strip.2"
        case .light: "lightbulb"
        case .dram: "memorychip"
        case .gpu: "rectangle.3.group"
        case .motherboard: "cpu"
        case .cooler: "fan"
        case .fanHub: "fan"
        case .system: "desktopcomputer"
        case .other, .unknown: "cube"
        }
    }

    /// Kinds that sit inside the computer, which nobody unplugs.
    public static func isInside(_ kind: DeviceKind) -> Bool {
        switch kind {
        case .motherboard, .dram, .gpu, .cooler, .fanHub, .system: true
        default: false
        }
    }
}

/// How a device's line should look.
public enum DeviceTone: Sendable, Equatable {
    /// Working: nothing to say beyond what it is.
    case normal
    /// Asleep, switched off or not connected: calm, not a problem.
    case resting
    /// Something is wrong and the person can fix it.
    case problem
}

/// The line under a device's name, and its tone.
public struct DeviceRowWords: Sendable, Equatable {
    public var line: String?
    public var tone: DeviceTone

    public init(line: String?, tone: DeviceTone) {
        self.line = line
        self.tone = tone
    }
}

/// What is wrong with a device and what to do about it.
public struct DeviceTrouble: Sendable, Equatable {
    public var what: String
    public var fix: String

    public init(what: String, fix: String) {
        self.what = what
        self.fix = fix
    }

    /// "Not responding. Unplug it and plug it back in."
    public var sentence: String { "\(what). \(fix)" }
}

/// The header of a device page that is not working: a title, what to do, and the daemon's hint.
public struct DeviceStatusWords: Sendable, Equatable {
    public var title: String
    public var message: String
    /// The daemon's own hint (for example the Input Monitoring hint for `access_denied`).
    public var hint: String?
    /// A short badge for lists ("Asleep, move it").
    public var badge: String?

    public init(title: String, message: String, hint: String?, badge: String? = nil) {
        self.title = title
        self.message = message
        self.hint = hint
        self.badge = badge
    }
}

/// Words for devices (ported from `DeviceWording`, `DeviceListWording` and `DeviceSectionPlanner`'s status texts).
public enum DeviceWords {
    /// True for a wireless device that is only asleep: `offline` HID keyboards, mice and headsets, whose receiver answers.
    public static func isAsleep(status: DeviceStatus, kind: DeviceKind, id: String) -> Bool {
        status == .offline && id.hasPrefix("hid:") && [.keyboard, .mouse, .headset].contains(kind)
    }

    /// The badge of an asleep device, saying how to wake it.
    public static func asleepWords(_ kind: DeviceKind) -> String {
        switch kind {
        case .keyboard: "Asleep, press a key"
        case .mouse: "Asleep, move it"
        default: offWords(kind)
        }
    }

    /// "Headset off".
    public static func offWords(_ kind: DeviceKind) -> String {
        Words.capitalized(KindWords.noun(kind)) + " off"
    }

    /// A name fit to show: an id or a bus path is not a name.
    public static func displayName(_ name: String, kind: DeviceKind) -> String {
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        if trimmed.isEmpty || trimmed.localizedCaseInsensitiveContains("PCIROOT") || trimmed.contains("\\\\?\\")
            || trimmed.hasPrefix("hid:") || trimmed.hasPrefix("IOService:") {
            return kind == .other ? "Unknown device" : KindWords.title(kind)
        }
        return trimmed
    }

    /// The one name the app uses: the product's name when the exact model is known, unless the device's own name
    /// already contains it; a remark in brackets at the end ("(2.4G receiver)") is left out.
    public static func friendlyName(own: String, product: String?) -> String {
        if let product, !product.isEmpty, !own.localizedCaseInsensitiveContains(product) {
            return product
        }
        if own.hasSuffix(")"), let range = own.range(of: " (", options: .backwards), range.lowerBound > own.startIndex {
            return String(own[..<range.lowerBound])
        }
        return own
    }

    /// The name a device is shown with.
    public static func name(of device: DeviceSummary) -> String {
        friendlyName(own: displayName(device.name, kind: device.kind), product: nil)
    }

    /// How long ago, in words: "just now", "5 min ago", "2 h ago", "3 d ago".
    public static func age(_ at: Date, now: Date = Date()) -> String {
        let s = now.timeIntervalSince(at)
        if s < 60 { return "just now" }
        if s < 3600 { return "\(Int(s / 60)) min ago" }
        if s < 86400 { return "\(Int(s / 3600)) h ago" }
        return "\(Int(s / 86400)) d ago"
    }

    /// What is wrong with a device in `status` and what to do.
    public static func trouble(kind: DeviceKind, status: DeviceStatus) -> DeviceTrouble {
        let inside = KindWords.isInside(kind)
        switch status {
        case .offline:
            return DeviceTrouble(what: "Not connected",
                                 fix: inside ? "Restart your Mac if it stays like this."
                                     : "Check its cable or receiver, and that it's switched on.")
        case .busy:
            return DeviceTrouble(what: "Another app is using it", fix: "Close other lighting apps, then look again.")
        case .accessDenied:
            return DeviceTrouble(what: "Orlum needs permission",
                                 fix: "Allow Orlum in System Settings › Privacy & Security › Input Monitoring.")
        case .unsupported:
            return DeviceTrouble(what: "Orlum can't control it yet", fix: "Support for it can be added later.")
        case .ok:
            return DeviceTrouble(what: "Working", fix: "Nothing to do.")
        case .error, .unknown:
            return DeviceTrouble(what: "Not responding",
                                 fix: inside ? "Restart your Mac to try again." : "Unplug it and plug it back in.")
        }
    }

    /// The line under a device's name in the sidebar and lists, and its tone.
    public static func row(for device: DeviceSummary, canControl: Bool = true) -> DeviceRowWords {
        let kind = device.kind
        if device.switchedOff && device.status == .unsupported {
            return DeviceRowWords(line: "Switched off", tone: .resting)
        }
        if isAsleep(status: device.status, kind: kind, id: device.id) {
            return DeviceRowWords(line: asleepWords(kind), tone: .resting)
        }
        if device.status == .unsupported || (device.status == .ok && !canControl) {
            return DeviceRowWords(line: "Orlum can't control it yet", tone: .resting)
        }
        if device.status != .ok {
            let t = trouble(kind: kind, status: device.status)
            return DeviceRowWords(line: t.sentence, tone: device.status == .offline ? .resting : .problem)
        }
        let name = self.name(of: device)
        let noun = KindWords.noun(kind)
        let saysKind = name.localizedCaseInsensitiveContains(noun)
            || name.localizedCaseInsensitiveContains(KindWords.title(kind))
            || (kind == .ledStrip && name.localizedCaseInsensitiveContains("strip"))
        return DeviceRowWords(line: saysKind ? nil : KindWords.title(kind), tone: .normal)
    }

    /// The header words of a device that is not `ok`; nil for a working device.
    public static func status(for device: DeviceSummary) -> DeviceStatusWords? {
        let kind = device.kind
        if isAsleep(status: device.status, kind: kind, id: device.id) {
            let badge = asleepWords(kind)
            switch kind {
            case .keyboard:
                return DeviceStatusWords(title: "Asleep", message: "The keyboard is asleep. Press a key to wake it.", hint: nil, badge: badge)
            case .mouse:
                return DeviceStatusWords(title: "Asleep", message: "The mouse is asleep. Move it to wake it.", hint: nil, badge: badge)
            default:
                return DeviceStatusWords(title: badge, message: "The receiver is connected. Turn the \(KindWords.noun(kind)) on to use it.",
                                         hint: nil, badge: badge)
            }
        }
        let noun = KindWords.noun(kind)
        switch device.status {
        case .ok:
            return nil
        case .offline:
            return DeviceStatusWords(title: "Offline",
                                     message: "This \(noun) isn't connected right now. Plug it in or turn it on, and this page comes back by itself.",
                                     hint: device.hint)
        case .busy:
            return DeviceStatusWords(title: "In use by another app",
                                     message: "Another app is controlling this \(noun), often the maker's own lighting app. Close that app and Orlum takes over again.",
                                     hint: device.hint)
        case .accessDenied:
            return DeviceStatusWords(title: "Permission needed",
                                     message: "macOS didn't let Orlum open this \(noun).",
                                     hint: device.hint ?? "Allow Orlum in System Settings › Privacy & Security › Input Monitoring.")
        case .unsupported:
            return DeviceStatusWords(title: "Not supported yet", message: "Orlum can see this \(noun) but can't control it yet.",
                                     hint: device.hint)
        case .error, .unknown:
            return DeviceStatusWords(title: "Not responding",
                                     message: "This \(noun) stopped answering Orlum. Unplug it and plug it back in. If that doesn't help, restart your Mac.",
                                     hint: device.hint)
        }
    }

    /// "Working", "Offline", ... in one word, for the About This Device list.
    public static func statusTitle(_ status: DeviceStatus) -> String {
        switch status {
        case .ok: "Working"
        case .offline: "Offline"
        case .busy: "In use by another app"
        case .accessDenied: "Permission needed"
        case .unsupported: "Not supported yet"
        case .error: "Not responding"
        case .unknown(let raw): Words.readable(raw, fallback: "Unknown")
        }
    }

    /// The result of looking again, in one sentence.
    public static func rescanResult(added: Int, opening: Int, removed: Int, total: Int, needsHelp: Int = 0) -> String {
        var parts: [String] = []
        if added > 0 { parts.append(added == 1 ? "found 1 new device" : "found \(added) new devices") }
        if opening > 0 { parts.append(opening == 1 ? "1 device is still starting up" : "\(opening) devices are still starting up") }
        if removed > 0 { parts.append(removed == 1 ? "1 device is no longer connected" : "\(removed) devices are no longer connected") }
        if parts.isEmpty {
            return total == 0 || needsHelp > 0 ? "Nothing new was found." : "Nothing new was found. Everything connected is listed."
        }
        return Words.capitalized(parts.joined(separator: ", ")) + "."
    }

    /// "1 light", "300 lights".
    public static func lights(_ count: Int) -> String { count == 1 ? "1 light" : "\(count) lights" }
}

/// Small text helpers.
public enum Words {
    /// "counter_clockwise" → "Counter clockwise".
    public static func readable(_ raw: String, fallback: String? = nil) -> String {
        let s = raw.replacingOccurrences(of: "_", with: " ").replacingOccurrences(of: "-", with: " ")
            .trimmingCharacters(in: .whitespaces)
        if s.isEmpty { return fallback ?? raw }
        return capitalized(s)
    }

    /// The text with its first letter in upper case.
    public static func capitalized(_ s: String) -> String {
        guard let first = s.first else { return s }
        return first.uppercased() + s.dropFirst()
    }

    /// "a", "a and b", "a, b and c".
    public static func list(_ items: [String]) -> String {
        switch items.count {
        case 0: ""
        case 1: items[0]
        default: items.dropLast().joined(separator: ", ") + " and " + (items.last ?? "")
        }
    }
}
