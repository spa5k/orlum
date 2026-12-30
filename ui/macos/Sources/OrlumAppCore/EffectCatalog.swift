// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Observation
import OrlumKit

/// One effect setting with the app's words, for building its control from the daemon's ``ParamSpec``.
public struct EffectSetting: Sendable, Equatable, Identifiable {
    public var spec: ParamSpec
    public var title: String
    public var caption: String?
    /// True for a speed, which shows as a slow-to-fast slider (``EffectSpeed``).
    public var isSpeed: Bool

    public var id: String { spec.key }

    public init(spec: ParamSpec) {
        self.spec = spec
        let words = EffectWords.setting(spec)
        title = words.title
        caption = words.description
        isSpeed = EffectSpeed.isSpeed(spec)
    }

    /// The option labels of an enum setting, as (value, label).
    public var options: [(value: String, label: String)] {
        if case .enumeration(let opts) = spec.kind { return opts.map { ($0, EffectWords.option($0)) } }
        return []
    }
}

/// The daemon's effects with the app's names, captions and setting labels.
@MainActor
@Observable
public final class EffectCatalog {
    @ObservationIgnored private let api: any OrlumAPI

    /// The effects in list order.
    public private(set) var effects: [EffectInfo] = []

    /// Creates a catalog that reads from `api`.
    public init(api: any OrlumAPI) {
        self.api = api
    }

    /// Loads `effects.list`.
    public func reload() async {
        if let list = try? await api.effects() { effects = EffectWords.sorted(list) }
    }

    /// The effect with `id`.
    public func effect(_ id: String) -> EffectInfo? { effects.first { $0.id == id } }

    /// The effect's name.
    public func name(_ id: String) -> String { EffectWords.name(id, effects: effects) }

    /// The effect's one-line caption.
    public func caption(_ id: String) -> String { EffectWords.caption(id, effects: effects) }

    /// The effect's settings with the app's words.
    public func settings(_ id: String) -> [EffectSetting] { effect(id)?.params.map(EffectSetting.init) ?? [] }

    /// The effects in groups ("Simple", "Nature", "Moving", then "More" for ones the app does not know).
    public var grouped: [(title: String, effects: [EffectInfo])] {
        var result: [(String, [EffectInfo])] = EffectWords.groups.compactMap { g in
            let list = g.ids.compactMap { id in effects.first { $0.id == id } }
            return list.isEmpty ? nil : (g.title, list)
        }
        let rest = effects.filter { EffectWords.group($0.id) == nil }
        if !rest.isEmpty { result.append(("More", rest)) }
        return result
    }

    /// The params to start `id` with: its defaults, with `colour` put in the colour setting unless the effect has
    /// colours of its own.
    public func startingParams(_ id: String, colour: String?) -> [String: ParamValue] {
        guard let effect = effect(id) else { return [:] }
        var params = EffectWords.defaults(effect)
        if let colour, !EffectWords.hasOwnColours(id), effect.params.contains(where: { $0.key == "color" }) {
            params["color"] = .color(colour)
        }
        return params
    }
}
