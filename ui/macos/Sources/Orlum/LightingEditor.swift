// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import OrlumAppCore
import OrlumKit
import SwiftUI

/// The one lighting editor, used on device pages and on the Lighting page (design D16): a mode choice, the colour,
/// the effect and its settings, the device's own modes and the brightness. Every choice applies at once; drags go
/// through the controller's throttle. Everything shown comes from the daemon's state, so changes made elsewhere show.
struct LightingEditor: View {
    /// `.all`, `.kind` or `.device`; zones are chosen inside the editor.
    var target: LightingTarget
    var title: String = "Lighting"

    @Environment(AppModel.self) private var model
    @State private var zone: String?

    var body: some View {
        let target = effectiveTarget
        let lighting = model.lighting
        let look = lighting.look(for: target)
        let modes = lighting.modes(for: target)
        let name = LightingEditorWords.targetName(target, devices: model.devices.devices)

        Section {
            if let device, device.summary.zones.count > 1 {
                Picker(selection: $zone) {
                    Text("Whole \(KindWords.noun(device.kind))").tag(String?.none)
                    Divider()
                    ForEach(device.summary.zones) { z in
                        Text(z.name).tag(Optional(z.name))
                    }
                } label: {
                    RowLabel(title: "Apply to", caption: zone == nil ? nil : "One part takes a colour only.")
                }
                .accessibilityLabel("Part of \(device.name) to change")
            }

            if modes.count > 1 {
                LabeledContent {
                    Picker("Lights of \(name)", selection: Binding<LightingMode?>(get: { look.mode }, set: { mode in
                        guard let mode else { return }
                        Task { await lighting.choose(mode, for: target, catalog: model.effects) }
                    })) {
                        ForEach(modes) { mode in
                            Text(mode.title).tag(Optional(mode))
                        }
                    }
                    .labelsHidden()
                    .pickerStyle(.segmented)
                    .fixedSize()
                } label: {
                    RowLabel(title: "Lights", caption: LightingEditorWords.mixedLine(look, source: lighting.source(for: target),
                                                                                    count: lighting.devices(for: target).count))
                }
            }

            switch look.mode {
            case .colour?:
                ColourRow(target: target, colour: look.colour, name: name)
            case .effect?:
                if let id = look.effectId { EffectRows(target: target, effectId: id, current: look.effectParams, name: name) }
            case .deviceMode?:
                if case .device(let id) = target { DeviceModeRows(deviceId: id, look: look, name: name) }
            case .off?, nil:
                EmptyView()
            }

            if look.mode != .off, zone == nil {
                LabeledContent {
                    LiveSlider(value: lighting.brightness(for: target), range: 0...1, step: 0.01, label: "Brightness of \(name)",
                               onDrag: { lighting.dragBrightness($0, for: target) }, valueText: Formatting.percent)
                } label: {
                    Text("Brightness")
                }
                .disabled(look.mode == nil && lighting.devices(for: target).allSatisfy { $0.source == nil })
                .id("brightness")
            }

            failures
        } header: {
            Text(title)
        }
        .id("lighting")
        .onChange(of: device?.summary.zones.map(\.name) ?? []) { _, names in
            if let z = zone, !names.contains(z) { zone = nil }
        }
        .task(id: target.deviceId) {
            if let id = target.deviceId { await model.devices.loadDetail(id: id) }
        }
    }

    private var device: DeviceItem? {
        if case .device(let id) = target { return model.devices.device(id: id) }
        return nil
    }

    private var effectiveTarget: LightingTarget {
        if case .device(let id) = target, let zone { return .zone(deviceId: id, zone: zone) }
        return target
    }

    @ViewBuilder private var failures: some View {
        let lighting = model.lighting
        let ids = Set(lighting.devices(for: target).map(\.id))
        let mine = lighting.failures.filter { ids.contains($0.deviceId) }
        if let error = lighting.lastError {
            InlineProblem(title: "That didn't work", message: error.hint.map { "\(error.message). \($0)" } ?? error.message) {
                lighting.dismissErrors()
            }
        } else if !mine.isEmpty {
            InlineProblem(title: ProfileWords.notOn(mine.map(\.name)),
                          message: mine.map { "\($0.name): \($0.message)" }.joined(separator: "\n")) {
                lighting.dismissErrors()
            }
        }
    }
}

// MARK: Colour

/// The colour well and the quick colours.
private struct ColourRow: View {
    var target: LightingTarget
    var colour: String?
    var name: String
    @Environment(AppModel.self) private var model

    var body: some View {
        LabeledContent {
            HStack(spacing: 6) {
                ForEach(ColourNames.wide, id: \.hex) { quick in
                    Swatch(hex: quick.hex, name: quick.name, selected: colour == quick.hex) {
                        Task { await model.lighting.setColor(quick.hex, for: target) }
                    }
                    .accessibilityLabel("\(quick.name) for \(name)")
                }
                LiveColorPicker(hex: colour, label: "Colour of \(name)") { hex in
                    model.lighting.dragColor(hex, for: target)
                }
                .padding(.leading, 4)
            }
        } label: {
            RowLabel(title: "Colour", caption: colour.flatMap(ColourNames.name(of:)) ?? (colour == nil ? "Several colours" : nil))
        }
        .id("colour")
    }
}

/// A quick colour: a dot with a check mark on the chosen one (never colour alone).
private struct Swatch: View {
    var hex: String
    var name: String
    var selected: Bool
    var action: () -> Void

    var body: some View {
        Button(action: action) {
            Circle()
                .fill(Color(hex: hex) ?? .gray)
                .overlay(Circle().strokeBorder(.primary.opacity(0.2), lineWidth: 0.5))
                .overlay {
                    if selected {
                        Image(systemName: "checkmark")
                            .font(.system(size: 9, weight: .bold))
                            .foregroundStyle(isLight ? Color.black : Color.white)
                    }
                }
                .padding(2)
                .overlay {
                    if selected { Circle().strokeBorder(Color.accentColor, lineWidth: 2) }
                }
                .frame(width: 22, height: 22)
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .help(name)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private var isLight: Bool {
        guard let c = Hex.components(hex) else { return true }
        return 0.299 * Double(c.r) + 0.587 * Double(c.g) + 0.114 * Double(c.b) > 160
    }
}

// MARK: Effect

/// The effect choice and that effect's settings, built from its `ParamSpec` list.
private struct EffectRows: View {
    var target: LightingTarget
    var effectId: String
    var current: [String: ParamValue]
    var name: String
    @Environment(AppModel.self) private var model

    var body: some View {
        let catalog = model.effects
        let lighting = model.lighting
        Picker(selection: Binding<String>(get: { effectId }, set: { id in
            guard id != effectId else { return }
            let colour = lighting.look(for: target).anyColour
            Task { await lighting.setEffect(id, params: catalog.startingParams(id, colour: colour), for: target) }
        })) {
            ForEach(catalog.choices, id: \.title) { group in
                Section(group.title) {
                    ForEach(group.effects) { e in
                        Text(catalog.name(e.id)).tag(e.id)
                    }
                }
            }
            if catalog.effect(effectId) == nil {
                Text(catalog.name(effectId)).tag(effectId)
            }
        } label: {
            RowLabel(title: "Effect", caption: catalog.caption(effectId))
        }
        .accessibilityLabel("Effect for \(name)")
        .id("effects")

        ForEach(catalog.settings(effectId)) { setting in
            EffectSettingRow(setting: setting, value: catalog.params(effectId, current: current)[setting.spec.key] ?? setting.spec.defaultValue,
                             name: name) { value, dragging in
                var params = catalog.params(effectId, current: current)
                params[setting.spec.key] = value
                if dragging {
                    lighting.dragEffect(effectId, params: params, for: target)
                } else {
                    Task { await lighting.setEffect(effectId, params: params, for: target) }
                }
            }
        }
    }
}

/// One effect setting: a switch, a slider (speed in words), a colour well, a list of colours or a menu.
private struct EffectSettingRow: View {
    var setting: EffectSetting
    var value: ParamValue
    var name: String
    var change: (ParamValue, _ dragging: Bool) -> Void

    var body: some View {
        let label = "\(setting.title) for \(name)"
        switch setting.spec.kind {
        case .bool:
            Toggle(isOn: Binding(get: { value.bool ?? false }, set: { change(.bool($0), false) })) {
                RowLabel(title: setting.title, caption: setting.caption)
            }
            .accessibilityLabel(label)
        case .number(let lo, let hi, let step, let unit):
            LabeledContent {
                if setting.isSpeed {
                    LiveSlider(value: EffectSpeed.position(of: value.number ?? 0, for: setting.spec), range: 0...100, step: 1, label: label,
                               onDrag: { change(.number(EffectSpeed.value(at: $0, for: setting.spec)), true) },
                               valueText: { EffectSpeed.describe($0, for: setting.spec) })
                } else {
                    LiveSlider(value: value.number ?? lo, range: lo...max(hi, lo + step), step: step > 0 ? step : nil, label: label,
                               onDrag: { change(.number($0), true) },
                               valueText: { Self.format($0, lo: lo, hi: hi, step: step, unit: unit) })
                }
            } label: {
                RowLabel(title: setting.title, caption: setting.caption)
            }
        case .color:
            LabeledContent {
                LiveColorPicker(hex: value.text.flatMap(Hex.normalized), label: label) { change(.color($0), true) }
            } label: {
                RowLabel(title: setting.title, caption: setting.caption)
            }
        case .colorList(let minLength, let maxLength):
            LabeledContent {
                ColourListEditor(colours: value.colorListValue, minLength: minLength, maxLength: maxLength, label: label) { list, dragging in
                    change(.colorList(list), dragging)
                }
            } label: {
                RowLabel(title: setting.title, caption: setting.caption)
            }
        case .enumeration:
            Picker(selection: Binding(get: { value.text ?? "" }, set: { change(.string($0), false) })) {
                ForEach(setting.options, id: \.value) { o in
                    Text(o.label).tag(o.value)
                }
            } label: {
                RowLabel(title: setting.title, caption: setting.caption)
            }
            .accessibilityLabel(label)
        case .unknown:
            LabeledContent(setting.title, value: value.description)
        }
    }

    static func format(_ v: Double, lo: Double, hi: Double, step: Double, unit: String?) -> String {
        if lo >= 0, hi <= 1, unit == nil { return Formatting.percent(v) }
        let decimals = step >= 1 ? 0 : step >= 0.1 ? 1 : 2
        let text = String(format: "%.\(decimals)f", v)
        switch unit?.lowercased() {
        case nil, "": return text
        case "s": return "\(text) s"
        case "hz": return "\(text) Hz"
        case let u?: return "\(text) \(u)"
        }
    }
}

/// A row of colour wells with Remove and Add buttons, within the setting's lengths.
struct ColourListEditor: View {
    var colours: [String]
    var minLength: Int
    var maxLength: Int
    var label: String
    var change: ([String], _ dragging: Bool) -> Void

    var body: some View {
        HStack(spacing: 4) {
            ForEach(Array(colours.enumerated()), id: \.offset) { i, hex in
                LiveColorPicker(hex: Hex.normalized(hex), label: "\(label), colour \(i + 1) of \(colours.count)") { new in
                    var list = colours
                    list[i] = new
                    change(list, true)
                }
            }
            Button {
                change(Array(colours.dropLast()), false)
            } label: {
                Image(systemName: "minus")
            }
            .buttonStyle(.borderless)
            .disabled(colours.count <= minLength)
            .help("Remove the last colour")
            .accessibilityLabel("Remove the last colour, \(label)")
            Button {
                change(colours + [colours.last ?? "#ffffff"], false)
            } label: {
                Image(systemName: "plus")
            }
            .buttonStyle(.borderless)
            .disabled(colours.count >= maxLength)
            .help("Add a colour")
            .accessibilityLabel("Add a colour, \(label)")
        }
    }
}

extension ParamValue {
    /// The colours of a colour list (or the one colour).
    var colorListValue: [String] {
        switch self {
        case .colorList(let l): l
        case .color(let c): [c]
        default: []
        }
    }
}

// MARK: Device modes

/// The device's own modes and their settings (speed, direction, colours) from `devices.get`.
private struct DeviceModeRows: View {
    var deviceId: String
    var look: LightingLook
    var name: String
    @Environment(AppModel.self) private var model

    var body: some View {
        let device = model.devices.device(id: deviceId)
        let modes = device?.hardwareModes ?? []
        let current = look.modeName ?? ""
        let info = model.devices.details[deviceId]?.modeParams.first { $0.name == current }
        Picker(selection: Binding(get: { current }, set: { mode in
            Task { await model.lighting.setMode(mode, for: .device(deviceId)) }
        })) {
            ForEach(modes, id: \.self) { Text($0).tag($0) }
            if !modes.contains(current) { Text(current).tag(current) }
        } label: {
            RowLabel(title: "Mode", caption: "Runs on the \(KindWords.noun(device?.kind ?? .other)) by itself, also without Orlum.")
        }
        .accessibilityLabel("Built-in mode of \(name)")

        if let info {
            if let speed = info.params.speed, speed.end > speed.start {
                LabeledContent("Speed") {
                    LiveSlider(value: Double(look.modeSettings.speed ?? (speed.start + speed.end) / 2),
                               range: Double(min(speed.start, speed.end))...Double(max(speed.start, speed.end)), step: 1,
                               label: "Speed of \(name)", onDrag: { v in
                                   var s = look.modeSettings
                                   s.speed = Int(v.rounded())
                                   apply(s, dragging: true)
                               }, valueText: { "\(Int($0))" })
                }
            }
            if !info.params.directions.isEmpty {
                Picker("Direction", selection: Binding(get: { look.modeSettings.direction ?? info.params.directions[0] }, set: { d in
                    var s = look.modeSettings
                    s.direction = d
                    apply(s)
                })) {
                    ForEach(info.params.directions, id: \.wireName) { d in
                        Text(EffectWords.option(d.wireName)).tag(d)
                    }
                }
                .accessibilityLabel("Direction of \(name)")
            }
            if let range = info.params.colors, range.end > 0 {
                LabeledContent("Colours") {
                    ColourListEditor(colours: look.modeSettings.colors.isEmpty ? ["#ffffff"] : look.modeSettings.colors,
                                     minLength: max(range.start, 1), maxLength: range.end, label: "Colours of \(name)") { list, dragging in
                        var s = look.modeSettings
                        s.colors = list
                        apply(s, dragging: dragging)
                    }
                }
            }
        }
    }

    private func apply(_ settings: ModeSettings, dragging: Bool = false) {
        guard let mode = look.modeName else { return }
        if dragging {
            model.lighting.dragMode(mode, params: settings, for: .device(deviceId))
        } else {
            Task { await model.lighting.setMode(mode, params: settings, for: .device(deviceId)) }
        }
    }
}
