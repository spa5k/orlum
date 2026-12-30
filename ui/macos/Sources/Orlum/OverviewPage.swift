// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import OrlumAppCore
import OrlumKit
import SwiftUI

/// Overview: how things stand, the active profile, every light at once, and the devices.
struct OverviewPage: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        SettingsForm {
            Section {
                PageHeader(symbol: "square.grid.2x2", tint: .blue, title: "Overview", description: model.statusLine)
            }

            if !model.attentionItems.isEmpty {
                Section("Needs Attention") {
                    ForEach(model.attentionItems) { item in
                        AttentionRow(item: item)
                    }
                }
            }

            if model.lighting.allLightsAvailable {
                lightsSection
            } else if !model.profiles.profiles.isEmpty {
                Section { profilePicker }
            }

            Section {
                if model.devices.devices.isEmpty {
                    Text("No devices found. Plug one in, or look again in Service & Diagnostics.")
                        .foregroundStyle(.secondary)
                } else {
                    ForEach(model.devices.devices) { device in
                        DeviceListRow(device: device)
                    }
                }
            } header: {
                Text("Devices")
            }
        }
    }

    private var lightsSection: some View {
        Section {
            Toggle(isOn: Binding(get: { model.lighting.allLightsOn }, set: { on in
                Task { await model.lighting.setAllLights(on) }
            })) {
                RowLabel(title: "All lights", caption: model.lighting.allLightsOn ? nil : "Turn on to bring back what they showed.")
            }
            .disabled(model.lighting.isSwitching)
            .accessibilityLabel("All lights")
            .id("all-lights")

            LabeledContent {
                LiveSlider(value: model.lighting.brightness(for: .all), range: 0...1, step: 0.01, label: "Brightness of all lights",
                           onDrag: { model.lighting.dragBrightness($0, for: .all) }, valueText: Formatting.percent)
            } label: {
                Text("Brightness")
            }
            .disabled(!model.lighting.allLightsOn)
            .id("brightness")

            profilePicker

            if let error = model.lighting.lastError {
                InlineProblem(title: "That didn't work", message: error.message) { model.lighting.dismissErrors() }
            } else if !model.lighting.failures.isEmpty {
                InlineProblem(title: ProfileWords.notOn(model.lighting.failures.map(\.name)),
                              message: model.lighting.failures.map { "\($0.name): \($0.message)" }.joined(separator: "\n")) {
                    model.lighting.dismissErrors()
                }
            }
        } header: {
            Text("Lights")
        }
    }

    private var profilePicker: some View {
        let profiles = model.profiles
        return Picker(selection: Binding<String>(get: { profiles.activeProfile ?? "" }, set: { name in
            guard !name.isEmpty else { return }
            Task { await profiles.load(name) }
        })) {
            if profiles.activeProfile == nil || profiles.active == nil {
                Text(profiles.activeTitle).tag(profiles.activeProfile ?? "")
                Divider()
            }
            ForEach(profiles.profiles) { p in
                Text(p.title).tag(p.name)
            }
        } label: {
            RowLabel(title: "Profile", caption: profiles.activeProfile == nil ? "The lights changed since the last profile." : nil)
        }
        .disabled(profiles.profiles.isEmpty || profiles.loading != nil)
        .accessibilityLabel("Profile")
        .id("profile")
    }
}

/// A device in a list: icon, name, what it shows or what is wrong; opens its page.
struct DeviceListRow: View {
    var device: DeviceItem
    @Environment(AppModel.self) private var model

    var body: some View {
        OpenPageRow(accessibilityLabel: "\(device.name), \(line)") {
            model.navigation.select(.device(device.id))
        } label: {
            HStack(spacing: 10) {
                SettingsIcon(symbol: device.symbol, tint: NavigationModel.tint(for: device.kind).color, size: 24)
                RowLabel(title: device.name, caption: caption)
                Spacer(minLength: 8)
                if device.status == .ok, device.hasLights {
                    Text(LookWords.describe(device.look, effects: model.effects.effects))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
            }
        }
    }

    private var caption: String {
        if device.row.tone != .normal, let line = device.row.line { return line }
        return device.kindTitle
    }

    private var line: String {
        device.status == .ok && device.hasLights ? "\(caption), \(LookWords.describe(device.look, effects: model.effects.effects))" : caption
    }
}

/// One "Needs attention" line with its button.
private struct AttentionRow: View {
    var item: AttentionItem
    @Environment(AppModel.self) private var model

    var body: some View {
        HStack(alignment: .center, spacing: 10) {
            Image(systemName: "exclamationmark.triangle.fill")
                .foregroundStyle(.yellow)
                .accessibilityLabel("Needs attention")
            RowLabel(title: item.title, caption: item.detail)
            Spacer(minLength: 8)
            if let action = item.action {
                Button(action) { perform() }
                    .disabled(model.diagnostics.isRescanning)
                    .accessibilityLabel("\(action): \(item.title)")
            }
        }
    }

    private func perform() {
        switch item.action {
        case "Open"?:
            if let id = item.deviceId { model.navigation.select(.device(id)) }
        case "Show Me"?:
            model.navigation.select(.service, section: "conflicts")
        default:
            Task { await model.diagnostics.rescan() }
        }
    }
}
