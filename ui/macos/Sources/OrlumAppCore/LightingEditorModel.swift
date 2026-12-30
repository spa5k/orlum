// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import OrlumKit

/// The kind of look the lighting editor offers: its mode choice.
public enum LightingMode: String, Sendable, CaseIterable, Identifiable {
    case off, colour, effect, deviceMode

    public var id: String { rawValue }

    /// "Off", "Colour", "Effect", "Device mode".
    public var title: String {
        switch self {
        case .off: "Off"
        case .colour: "Colour"
        case .effect: "Effect"
        case .deviceMode: "Device mode"
        }
    }
}

/// What a lighting target shows, taken apart for the editor's controls.
public struct LightingLook: Sendable, Equatable {
    /// The mode; nil when the devices show different looks, or Orlum did not set them.
    public var mode: LightingMode?
    /// The one colour (lower case `#rrggbb`) in colour mode; nil for several colours.
    public var colour: String?
    /// The effect in effect mode.
    public var effectId: String?
    /// The effect's params as the daemon reports them.
    public var effectParams: [String: ParamValue]
    /// The hardware mode in device mode.
    public var modeName: String?
    /// The hardware mode's settings.
    public var modeSettings: ModeSettings

    public init(mode: LightingMode?, colour: String? = nil, effectId: String? = nil, effectParams: [String: ParamValue] = [:],
                modeName: String? = nil, modeSettings: ModeSettings = ModeSettings()) {
        self.mode = mode
        self.colour = colour
        self.effectId = effectId
        self.effectParams = effectParams
        self.modeName = modeName
        self.modeSettings = modeSettings
    }

    /// Takes a source apart. The `static` effect counts as a colour: the editor offers colours apart from effects.
    public static func of(_ source: Source?) -> LightingLook {
        switch source {
        case nil, .external?, .unknown?:
            return LightingLook(mode: nil)
        case .off?:
            return LightingLook(mode: .off)
        case .staticColors?:
            return LightingLook(mode: .colour, colour: source?.uniformColor)
        case .effect(let id, let params)? where id == LightingEditorWords.staticEffect:
            return LightingLook(mode: .colour, colour: params["color"]?.text.flatMap(Hex.normalized))
        case .effect(let id, let params)?:
            return LightingLook(mode: .effect, effectId: id, effectParams: params)
        case .hardwareMode(let name, let params)?:
            return LightingLook(mode: .deviceMode, modeName: name, modeSettings: params)
        }
    }

    /// The colour to keep when switching to another mode: the colour, else the effect's own `color`.
    public var anyColour: String? {
        colour ?? effectParams["color"]?.text.flatMap(Hex.normalized) ?? modeSettings.colors.first.flatMap(Hex.normalized)
    }
}

/// Words of the lighting editor.
public enum LightingEditorWords {
    /// The effect that is one steady colour; the editor shows it as colour mode.
    public static let staticEffect = "static"
    /// The effect chosen when someone switches to Effect without one.
    public static let firstEffect = "rainbow-wave"

    /// What a target is called in accessibility labels and captions: "all lights", "keyboards", "Desk strip",
    /// "Logo of Virtual Mouse".
    public static func targetName(_ target: LightingTarget, devices: [DeviceItem]) -> String {
        switch target {
        case .all: "all lights"
        case .kind(let k): KindWords.plural(k).lowercased()
        case .device(let id): devices.first { $0.id == id }?.name ?? "this device"
        case .zone(let id, let zone): "\(zone) of \(devices.first { $0.id == id }?.name ?? "this device")"
        }
    }

    /// The line under the mode choice when the target shows no single look; nil when it does.
    public static func mixedLine(_ look: LightingLook, source: Source?, count: Int) -> String? {
        guard look.mode == nil else { return nil }
        if count > 1 { return "Different looks. Choose one to use it on every device." }
        if source == .external { return "Another app set these lights." }
        return "Orlum hasn't set these lights yet. Choose a look."
    }
}

public extension DeviceItem {
    /// The colours of one zone's lights from a static source, in light order; empty otherwise.
    func colours(inZone zone: String) -> [String] {
        guard case .staticColors(let colors)? = source else { return [] }
        var offset = 0
        for z in summary.zones {
            if z.name == zone { return Array(colors.dropFirst(offset).prefix(z.ledCount)).map { $0.lowercased() } }
            offset += z.ledCount
        }
        return []
    }

    /// The hardware modes a person can choose (the daemon's `Direct` is Orlum's own and left out).
    var hardwareModes: [String] {
        guard summary.caps.hardwareModes else { return [] }
        return summary.modes.filter { $0.caseInsensitiveCompare("Direct") != .orderedSame }
    }
}

public extension LightingController {
    /// What a target shows, for the editor. A zone shows its own colour.
    func look(for target: LightingTarget) -> LightingLook {
        if case .zone(_, let zone) = target {
            let colours = devices(for: target).first?.colours(inZone: zone) ?? []
            let unique = Set(colours)
            return LightingLook(mode: .colour, colour: unique.count == 1 ? unique.first : nil)
        }
        return LightingLook.of(source(for: target))
    }

    /// The modes the editor offers for a target: a zone takes only colours; effects need a device that takes
    /// direct frames; device modes are offered for one device with hardware modes.
    func modes(for target: LightingTarget) -> [LightingMode] {
        if case .zone = target { return [.colour] }
        let items = devices(for: target)
        var modes: [LightingMode] = [.off, .colour]
        if items.contains(where: { $0.summary.caps.direct }) { modes.append(.effect) }
        if case .device = target, let d = items.first, !d.hardwareModes.isEmpty { modes.append(.deviceMode) }
        return modes
    }

    /// Switches a target to `mode`, keeping its colour where it can: Off turns it off; Colour shows the current or
    /// the warm white colour; Effect starts the first effect with that colour; Device mode chooses the first mode.
    func choose(_ mode: LightingMode, for target: LightingTarget, catalog: EffectCatalog) async {
        let current = look(for: target)
        guard current.mode != mode else { return }
        let colour = current.anyColour
        switch mode {
        case .off:
            await turnOff(target)
        case .colour:
            await setColor(colour ?? Self.defaultColor, for: target)
        case .effect:
            let choices = catalog.effects.filter { $0.id != LightingEditorWords.staticEffect }
            guard let effect = choices.first(where: { $0.id == LightingEditorWords.firstEffect }) ?? choices.first else { return }
            await setEffect(effect.id, params: catalog.startingParams(effect.id, colour: colour), for: target)
        case .deviceMode:
            guard case .device = target, let name = devices(for: target).first?.hardwareModes.first else { return }
            await setMode(name, for: target)
        }
    }
}

public extension EffectCatalog {
    /// The effects the editor lists (the `static` effect is colour mode).
    var choices: [(title: String, effects: [EffectInfo])] {
        grouped.compactMap { g in
            let list = g.effects.filter { $0.id != LightingEditorWords.staticEffect }
            return list.isEmpty ? nil : (g.title, list)
        }
    }

    /// An effect's params: its defaults with the reported values on top.
    func params(_ id: String, current: [String: ParamValue]) -> [String: ParamValue] {
        guard let effect = effect(id) else { return current }
        return EffectWords.defaults(effect).merging(current) { _, now in now }
    }
}

/// The state of "Open at login" in words.
public enum LoginItemState: Sendable, Equatable {
    /// Off. `SMAppService` also reports an app that was never registered as "not found", which is off too.
    case enabled, requiresApproval, disabled
    /// The app runs from a build folder, not as `Orlum.app`, so macOS cannot open it at login.
    case notBundled

    /// True while the switch shows on.
    public var isOn: Bool { self == .enabled || self == .requiresApproval }
    /// True when the switch can be used.
    public var canChange: Bool { self != .notBundled }

    /// The caption under the switch; nil when there is nothing to add.
    public var caption: String? {
        switch self {
        case .enabled, .disabled: nil
        case .requiresApproval: "Allow Orlum in System Settings › General › Login Items to finish."
        case .notBundled: "Only available when Orlum runs as Orlum.app. This copy runs from a build folder."
        }
    }
}
