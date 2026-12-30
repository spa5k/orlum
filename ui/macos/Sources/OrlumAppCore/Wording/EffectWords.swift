// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import OrlumKit

/// Plain words for effects and their settings (ported from the Windows app's `EffectWords`): "Rainbow wave",
/// "Speed", "How dark it gets". The daemon's labels are used for effects and settings the app does not know.
public enum EffectWords {
    /// The built-in effects in list order, in groups.
    public static let groups: [(title: String, ids: [String])] = [
        ("Simple", ["static", "gradient", "breathing", "heartbeat", "color-fade", "spectrum-cycle"]),
        ("Nature", ["candle", "fire", "aurora", "rain", "twinkle", "ripple"]),
        ("Moving", ["rainbow-wave", "comet", "scanner", "stripes", "color-wipe", "confetti"]),
    ]

    /// The built-in effects in list order.
    public static let order: [String] = groups.flatMap(\.ids)

    /// The heading an effect is listed under; nil for one the app does not know.
    public static func group(_ id: String) -> String? { groups.first { $0.ids.contains(id) }?.title }

    /// Name and one-line caption of a built-in effect; nil for others.
    public static func known(_ id: String) -> (name: String, caption: String)? {
        switch id {
        case "static": ("Solid colour", "One steady colour")
        case "breathing": ("Breathing", "Fades in and out")
        case "rainbow-wave": ("Rainbow wave", "Colours run along the lights")
        case "spectrum-cycle": ("Colour cycle", "All lights change colour together")
        case "gradient": ("Colour blend", "Colours blend from one end to the other")
        case "color-fade": ("Colour fade", "All lights fade through the colours you choose")
        case "heartbeat": ("Heartbeat", "Two quick beats, then a rest")
        case "candle": ("Candle", "A soft, uneven flicker")
        case "fire": ("Fire", "Flames that rise from the bottom")
        case "aurora": ("Aurora", "Colours drift slowly, like northern lights")
        case "rain": ("Rain", "Drops fall down the lights")
        case "twinkle": ("Twinkle", "Single lights shine up like stars")
        case "ripple": ("Ripple", "Rings spread from the middle")
        case "comet": ("Comet", "A bright dot with a tail flies past")
        case "scanner": ("Scanner", "A glow sweeps back and forth")
        case "stripes": ("Stripes", "Bands of colour move along the lights")
        case "color-wipe": ("Colour wipe", "Each colour pushes the last one out")
        case "confetti": ("Confetti", "Single lights pop up in different colours")
        default: nil
        }
    }

    /// True for an effect that looks right only in its own colours (fire, aurora): choosing it starts with those.
    public static func hasOwnColours(_ id: String) -> Bool {
        group(id) == "Nature" || ["color-fade", "stripes", "color-wipe", "confetti", "scanner", "heartbeat"].contains(id)
    }

    /// An effect's name: ours, else the daemon's, else readable id.
    public static func name(_ id: String, effects: [EffectInfo] = []) -> String {
        if let k = known(id) { return k.name }
        if let n = effects.first(where: { $0.id == id })?.name, !n.isEmpty { return n }
        return Words.readable(id)
    }

    /// An effect's caption: ours, else the daemon's description.
    public static func caption(_ id: String, effects: [EffectInfo] = []) -> String {
        known(id)?.caption ?? effects.first { $0.id == id }?.description ?? ""
    }

    /// The effects in list order (``order``, then the rest as the daemon lists them).
    public static func sorted(_ effects: [EffectInfo]) -> [EffectInfo] {
        effects.enumerated().sorted { a, b in
            let ia = order.firstIndex(of: a.element.id) ?? order.count
            let ib = order.firstIndex(of: b.element.id) ?? order.count
            return ia != ib ? ia < ib : a.offset < b.offset
        }.map(\.element)
    }

    /// Title and optional description of one effect setting.
    public static func setting(_ spec: ParamSpec) -> (title: String, description: String?) {
        switch spec.key {
        case "color": ("Colour", nil)
        case "colors": ("Colours", nil)
        case "background": ("Background", "The lights in between")
        case EffectSpeed.periodKey, EffectSpeed.frequencyKey: ("Speed", nil)
        case "min_level": ("How dark it gets", "The dimmest the lights go")
        case "wavelength": ("Rainbow width", "Narrow shows more colours at once")
        case "direction": ("Direction", nil)
        case "tail": ("Tail", "How long the light behind it is")
        case "width": ("Width", nil)
        case "height": ("Flame height", "How far up the flames reach")
        case "density": ("How many", "The share of lights that are lit at once")
        default: (spec.label.isEmpty ? Words.readable(spec.key) : spec.label, spec.description)
        }
    }

    /// An option of an effect setting in plain words.
    public static func option(_ value: String) -> String {
        switch value {
        case "left": "To the left"
        case "right": "To the right"
        case "up": "Upwards"
        case "down": "Downwards"
        case "horizontal": "Left to right"
        case "vertical": "Top to bottom"
        default: Words.readable(value)
        }
    }

    /// The default values of an effect's settings.
    public static func defaults(_ effect: EffectInfo) -> [String: ParamValue] {
        Dictionary(uniqueKeysWithValues: effect.params.map { ($0.key, $0.defaultValue) })
    }
}

/// A speed slider (0 slow to 100 fast) over the two ways effects store speed: seconds per cycle (`period_s`, smaller
/// is faster) and cycles per second (`speed`, where 0 stands still). Ported from `EffectSpeed`.
public enum EffectSpeed {
    public static let periodKey = "period_s"
    public static let frequencyKey = "speed"
    /// The ends of the slider are this many times slower and faster than the default.
    private static let spread = 4.0
    /// Fastest scroll offered.
    private static let maxFrequency = 0.5

    /// True for a setting that is a speed.
    public static func isSpeed(_ spec: ParamSpec) -> Bool {
        if case .number = spec.kind { return spec.key == periodKey || spec.key == frequencyKey }
        return false
    }

    /// The setting's value at a slider position; the middle is the default for a period.
    public static func value(at position: Double, for spec: ParamSpec) -> Double {
        let t = min(max(position, 0), 100) / 100
        let (lo, hi) = bounds(spec)
        let value = spec.key == periodKey
            ? defaultPeriod(spec) * pow(spread, 1 - 2 * t)
            : t * min(maxFrequency, hi ?? maxFrequency)
        let rounded = (value * 1000).rounded() / 1000
        return min(max(rounded, lo ?? -.greatestFiniteMagnitude), hi ?? .greatestFiniteMagnitude)
    }

    /// The slider position of a value.
    public static func position(of value: Double, for spec: ParamSpec) -> Double {
        let (_, hi) = bounds(spec)
        let t: Double
        if spec.key != periodKey {
            t = value / min(maxFrequency, hi ?? maxFrequency)
        } else if value <= 0 {
            t = 1
        } else {
            t = (1 - log(value / defaultPeriod(spec)) / log(spread)) / 2
        }
        return (min(max(t, 0), 1) * 100).rounded()
    }

    /// The position in words.
    public static func describe(_ position: Double, for spec: ParamSpec) -> String {
        if position <= 0 && spec.key == frequencyKey { return "Still" }
        if position < 20 { return "Very slow" }
        if position < 42 { return "Slow" }
        if position <= 58 { return "Medium" }
        if position <= 80 { return "Fast" }
        return "Very fast"
    }

    private static func bounds(_ spec: ParamSpec) -> (Double?, Double?) {
        if case .number(let lo, let hi, _, _) = spec.kind { return (lo, hi) }
        return (nil, nil)
    }

    private static func defaultPeriod(_ spec: ParamSpec) -> Double {
        if let d = spec.defaultValue.number, d > 0 { return d }
        return 5
    }
}
