// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import OrlumKit

/// Profile names, order and words (ported from `ProfileWords` and `ProfileService`).
public enum ProfileWords {
    /// Gap between the `order` values written (10, 20, 30, ...).
    public static let orderStep = 10
    /// Longest display name.
    public static let displayNameMax = 48

    /// True for a valid profile name: 1 to 64 of `a-z 0-9 - _`, starting with a letter or digit.
    public static func isValidName(_ name: String) -> Bool {
        let u = Array(name.utf8)
        guard (1...64).contains(u.count) else { return false }
        func alnum(_ c: UInt8) -> Bool { (0x61...0x7a).contains(c) || (0x30...0x39).contains(c) }
        return alnum(u[0]) && u.allSatisfy { alnum($0) || $0 == 0x2d || $0 == 0x5f }
    }

    /// A valid, unused profile name for a typed name: "Movie night" → `movie-night` (`movie-night-2` when taken).
    public static func name(for displayName: String, taken: [String] = []) -> String {
        var slug = ""
        for ch in displayName.trimmingCharacters(in: .whitespaces).lowercased() {
            if ch.isASCII, ch.isLetter || ch.isNumber {
                slug.append(ch)
            } else if ch == " " || ch == "-" || ch == "_", !slug.isEmpty, slug.last != "-" {
                slug.append("-")
            }
        }
        slug = trimDashes(slug)
        if slug.count > 48 { slug = trimDashes(String(slug.prefix(48))) }
        if slug.isEmpty { slug = "profile" }
        let set = Set(taken.map { $0.lowercased() })
        var name = slug
        var i = 2
        while set.contains(name) {
            name = "\(slug)-\(i)"
            i += 1
        }
        return name
    }

    private static func trimDashes(_ s: String) -> String {
        var t = Substring(s)
        while t.first == "-" { t = t.dropFirst() }
        while t.last == "-" { t = t.dropLast() }
        return String(t)
    }

    /// Profiles in display order: `order` ascending (unset last), then title; invalid ones left out.
    public static func ordered(_ profiles: [ProfileSummary]) -> [ProfileSummary] {
        profiles.filter { $0.valid != false }.sorted { a, b in
            let oa = a.order ?? Int.max, ob = b.order ?? Int.max
            if oa != ob { return oa < ob }
            return a.title.localizedCaseInsensitiveCompare(b.title) == .orderedAscending
        }
    }

    /// The names with `name` moved `delta` places; nil when it is missing or would move past an end.
    public static func move(_ names: [String], _ name: String, by delta: Int) -> [String]? {
        guard let from = names.firstIndex(of: name) else { return nil }
        let to = from + delta
        guard to >= 0, to < names.count else { return nil }
        var list = names
        list.remove(at: from)
        list.insert(name, at: to)
        return list
    }

    /// The `order` each profile must get so the list reads as `names`, only for those whose order differs.
    public static func orderChanges(_ names: [String], current: [String: Int?]) -> [(name: String, order: Int)] {
        names.enumerated().compactMap { i, name in
            let order = (i + 1) * orderStep
            if let now = current[name], now == order { return nil }
            return (name, order)
        }
    }

    /// The name of the profile whose title is `typed`, ignoring case and spaces at the ends, leaving out `except`.
    public static func sameName(_ typed: String, in profiles: [ProfileSummary], except: String? = nil) -> String? {
        let t = typed.trimmingCharacters(in: .whitespaces)
        guard !t.isEmpty else { return nil }
        return profiles.first {
            $0.name != except && ($0.title.compare(t, options: .caseInsensitive) == .orderedSame
                || $0.name.compare(t, options: .caseInsensitive) == .orderedSame)
        }?.name
    }

    /// What to say when a profile went on but not on every device: "Not on Aula F75", "Not on 3 devices".
    public static func notOn(_ failedDevices: [String]) -> String {
        switch failedDevices.count {
        case 0: ""
        case 1: "Not on \(failedDevices[0])"
        case 2: "Not on \(failedDevices[0]) or \(failedDevices[1])"
        default: "Not on \(failedDevices.count) devices"
        }
    }

    /// Checks a display name: 1 to 48 characters after trimming, no control characters. Returns the trimmed name.
    public static func checkDisplayName(_ value: String) -> String? {
        let t = value.trimmingCharacters(in: .whitespacesAndNewlines)
        guard (1...displayNameMax).contains(t.count),
              !t.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) }) else { return nil }
        return t
    }

    /// The SF Symbol for a profile icon id; unknown ids use the profile symbol.
    public static func symbol(_ icon: String?) -> String {
        switch icon {
        case "power": "power"
        case "work": "briefcase"
        case "moon": "moon"
        case "sun": "sun.max"
        case "game": "gamecontroller"
        case "film": "film"
        case "music": "music.note"
        case "focus": "scope"
        case "party": "party.popper"
        case "sleep": "bed.double"
        case "heart": "heart"
        case "fire": "flame"
        case "water": "drop"
        case "star": "star"
        case "leaf": "leaf"
        case "cloud": "cloud"
        default: "sparkles"
        }
    }
}
