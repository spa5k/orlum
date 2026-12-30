// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import OrlumKit

/// What a search result is.
public enum SearchKind: Sendable, Equatable {
    case page, section, setting, device, profile
}

/// One thing search can find.
public struct SearchItem: Sendable, Equatable, Identifiable {
    /// What the result list shows ("Pointer speed").
    public var title: String
    /// Where it is ("Aula F75"), nil for a page.
    public var subtitle: String?
    /// Words people may type instead.
    public var synonyms: [String]
    /// The page it opens.
    public var destination: Destination
    /// A section on that page to scroll to.
    public var section: String?
    public var kind: SearchKind
    /// SF Symbol.
    public var symbol: String

    public var id: String { "\(title)|\(subtitle ?? "")|\(destination)|\(section ?? "")" }

    public init(title: String, subtitle: String? = nil, synonyms: [String] = [], destination: Destination, section: String? = nil,
                kind: SearchKind, symbol: String) {
        self.title = title
        self.subtitle = subtitle
        self.synonyms = synonyms
        self.destination = destination
        self.section = section
        self.kind = kind
        self.symbol = symbol
    }
}

/// The sidebar search (ported from the Windows `SearchIndex`): an index of the pages, their settings and each
/// connected device's settings, queried by case-insensitive substring over titles and synonyms, best first.
public enum SearchIndex {
    /// Most results shown at once.
    public static let maxResults = 8

    private static let pageSynonyms: [Destination: [String]] = [
        .overview: ["start", "home", "status", "summary"],
        .lighting: ["rgb", "lights", "led", "colour", "color", "effects", "brightness", "sync"],
        .profiles: ["scenes", "looks", "presets", "moods", "saved lighting"],
        .general: ["options", "preferences", "menu bar", "login", "startup"],
        .service: ["service", "daemon", "diagnostics", "logs", "socket", "who changed my lights", "warnings", "rescan"],
        .about: ["version", "licence", "license", "source code"],
    ]

    /// Settings of the fixed pages: (page, section, title, synonyms).
    private static let fixedSettings: [(Destination, String, String, [String])] = [
        (.overview, "all-lights", "All lights", ["lights on", "lights off", "switch", "power"]),
        (.overview, "brightness", "Brightness", ["dim", "bright", "brightness"]),
        (.overview, "profile", "Current profile", ["profile", "scene", "look"]),
        (.lighting, "colour", "Colour", ["color", "colour", "hue", "rgb"]),
        (.lighting, "effects", "Effects", ["style", "rainbow", "breathing", "animation"]),
        (.lighting, "brightness", "Brightness", ["dim", "bright"]),
        (.profiles, "profiles", "Your profiles", ["scenes", "reorder", "rename", "new profile", "save"]),
        (.profiles, "ready-made", "Ready-made profiles", ["add a profile", "fireplace", "ocean", "northern lights", "themes"]),
        (.general, "login", "Open at login", ["autostart", "startup", "launch at login", "login items"]),
        (.general, "menu-bar", "Show in menu bar", ["menu bar", "status item", "tray"]),
        (.service, "rescan", "Look for devices", ["rescan", "scan", "refresh", "detect", "find devices"]),
        (.service, "conflicts", "Other apps getting in the way", ["conflicts", "openrgb", "vendor app", "other lighting apps"]),
        (.service, "changes", "Who changed my lights", ["history", "last changes", "attribution"]),
        (.service, "turn-off", "Turn Off Orlum", ["stop", "quit service", "disable"]),
        (.about, "licence", "Licence", ["gpl", "license", "open source"]),
    ]

    /// Builds the index from the devices (with their property descriptors), the effects and the profiles.
    public static func build(devices: [DeviceItem], effects: [EffectInfo] = [], profiles: [ProfileSummary] = [],
                             propertiesSupported: Bool = true) -> [SearchItem] {
        let hasLights = devices.contains(where: \.hasLights)
        var items: [SearchItem] = []
        for section in NavigationModel.sidebar(devices: [], connected: true) {
            for page in section.items where page.destination != .lighting {
                items.append(SearchItem(title: page.title, synonyms: pageSynonyms[page.destination] ?? [],
                                        destination: page.destination, kind: .page, symbol: page.symbol))
            }
        }
        if hasLights {
            items.append(SearchItem(title: "Lighting", synonyms: pageSynonyms[.lighting] ?? [], destination: .lighting,
                                    kind: .page, symbol: "lightbulb.led"))
        }
        for (page, section, title, synonyms) in fixedSettings where page != .lighting || hasLights {
            items.append(SearchItem(title: title, subtitle: NavigationModel.title(page, devices: devices), synonyms: synonyms,
                                    destination: page, section: section, kind: .setting, symbol: "gearshape"))
        }
        if hasLights {
            for effect in EffectWords.sorted(effects) {
                items.append(SearchItem(title: EffectWords.name(effect.id, effects: effects), subtitle: "Lighting",
                                        synonyms: [effect.id, effect.name], destination: .lighting, section: "effects",
                                        kind: .setting, symbol: "wand.and.stars"))
            }
        }
        for d in devices {
            let page = Destination.device(d.id)
            items.append(SearchItem(title: d.name, subtitle: "Devices", synonyms: [d.summary.vendor, d.kindTitle],
                                    destination: page, kind: .device, symbol: d.symbol))
            guard d.status == .ok else { continue }
            if d.hasLights {
                items.append(SearchItem(title: "Brightness", subtitle: d.name, synonyms: ["dim", "bright"],
                                        destination: page, section: "lighting", kind: .setting, symbol: "sun.max"))
                items.append(SearchItem(title: "Colour", subtitle: d.name, synonyms: ["color", "rgb", "led", "lights"],
                                        destination: page, section: "lighting", kind: .setting, symbol: "paintpalette"))
                items.append(SearchItem(title: "Lighting", subtitle: d.name, synonyms: ["effect", "lights", "rgb"],
                                        destination: page, section: "lighting", kind: .section, symbol: "lightbulb"))
            }
            for section in DeviceSectionPlanner.sections(for: d.summary, propertiesSupported: propertiesSupported) where section.kind != .lighting {
                items.append(SearchItem(title: section.title, subtitle: d.name, synonyms: [],
                                        destination: page, section: section.kind.rawValue, kind: .section, symbol: d.symbol))
                for spec in section.properties {
                    let title = PropertyWords.describe(spec, kind: d.kind).title
                    items.append(SearchItem(title: title, subtitle: d.name, synonyms: PropertyWords.synonyms(spec.id) + [spec.label],
                                            destination: page, section: section.kind.rawValue, kind: .setting, symbol: "slider.horizontal.3"))
                }
            }
        }
        for p in profiles {
            items.append(SearchItem(title: p.title, subtitle: "Profiles", synonyms: [p.name], destination: .profiles,
                                    section: "profile:\(p.name)", kind: .profile, symbol: ProfileWords.symbol(p.icon)))
        }
        return items
    }

    /// The best matches for `text`, at most `max`. Settings win over the section they are in.
    public static func query(_ items: [SearchItem], _ text: String, max: Int = maxResults) -> [SearchItem] {
        let q = text.trimmingCharacters(in: .whitespaces).lowercased()
        guard !q.isEmpty else { return [] }
        let scored = items.enumerated().compactMap { i, item in score(item, q).map { ($0, i, item) } }
            .sorted { $0.0 != $1.0 ? $0.0 < $1.0 : $0.1 < $1.1 }
            .map(\.2)
        var seen = Set<String>()
        var result: [SearchItem] = []
        for item in scored {
            let key = "\(item.title.lowercased())|\(item.subtitle?.lowercased() ?? "")"
            guard seen.insert(key).inserted else { continue }
            result.append(item)
            if result.count == max { break }
        }
        return result
    }

    /// The pages that have a match, for filtering the sidebar while typing.
    public static func destinations(_ items: [SearchItem], _ text: String) -> [Destination] {
        var out: [Destination] = []
        for item in query(items, text, max: .max) where !out.contains(item.destination) { out.append(item.destination) }
        return out
    }

    private static func score(_ item: SearchItem, _ q: String) -> Int? {
        let title = item.title.lowercased()
        if title == q { return 0 }
        if title.hasPrefix(q) { return 1 }
        if title.split(whereSeparator: { $0 == " " || $0 == "-" || $0 == "&" }).contains(where: { $0.hasPrefix(q) }) { return 2 }
        if title.contains(q) { return 3 }
        var best: Int?
        for syn in item.synonyms {
            let s = syn.lowercased()
            let score: Int? = s == q ? 4 : s.hasPrefix(q) ? 5 : s.contains(q) ? 6 : (s.count >= 3 && q.contains(s)) ? 7 : nil
            if let score, score < (best ?? .max) { best = score }
        }
        if let best { return best }
        if q.count >= 3, item.subtitle?.lowercased().contains(q) == true { return 9 }
        return nil
    }
}
