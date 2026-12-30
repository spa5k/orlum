// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import AppKit
import OrlumAppCore
import OrlumKit
import SwiftUI

/// A device: its header, its lighting, its settings and readings, and About This Device.
struct DevicePage: View {
    var deviceId: String
    @Environment(AppModel.self) private var model

    var body: some View {
        if let device = model.devices.device(id: deviceId) {
            SettingsForm {
                Section {
                    DeviceHeader(device: device)
                    if device.status != .ok, !device.isAsleep {
                        HStack {
                            Spacer()
                            if device.status == .accessDenied {
                                Button("Open Input Monitoring Settings…") {
                                    if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent") {
                                        NSWorkspace.shared.open(url)
                                    }
                                }
                            }
                            if model.diagnostics.isRescanning { ProgressView().controlSize(.small) }
                            Button("Look Again") { Task { await model.diagnostics.rescan() } }
                                .disabled(model.diagnostics.isRescanning)
                                .accessibilityLabel("Look for \(device.name) again")
                        }
                    }
                    if let error = device.lastError {
                        InlineProblem(title: "Something went wrong", message: error)
                    }
                }

                ForEach(model.properties.sections(deviceId, propertiesSupported: model.has(Capability.properties) || model.hello == nil)) { section in
                    if section.kind == .lighting {
                        LightingEditor(target: .device(deviceId))
                    } else {
                        Section(section.title) {
                            ForEach(section.entries) { entry in
                                PropertyRow(deviceId: deviceId, deviceName: device.name, entry: entry)
                            }
                        }
                        .id(section.kind.rawValue)
                    }
                }

                if let error = model.properties.lastError {
                    Section {
                        InlineProblem(title: "The setting didn't change", message: error.hint.map { "\(error.message). \($0)" } ?? error.message) {
                            model.properties.dismissError()
                        }
                    }
                }

                Section {
                    NavigationLink(value: SubPage.aboutDevice(deviceId)) {
                        Text("About This Device")
                    }
                    .accessibilityLabel("About \(device.name)")
                }
            }
            .task(id: deviceId) {
                await model.properties.load(deviceId)
            }
            .onAppear { model.setWatchingReadings(true) }
            .onDisappear { model.setWatchingReadings(false) }
        }
    }
}

/// The device's icon, name, kind and state; what to do when it needs attention, with the daemon's hint.
private struct DeviceHeader: View {
    var device: DeviceItem

    var body: some View {
        let status = device.statusWords
        PageHeader(symbol: device.symbol, tint: NavigationModel.tint(for: device.kind).color, title: device.name,
                   description: stateLine(status), detail: status.map { s in [s.message, s.hint.map(Words.capitalized)].compactMap { $0 }.joined(separator: " ") })
    }

    private func stateLine(_ status: DeviceStatusWords?) -> String {
        var parts = [device.kindTitle]
        if !device.summary.vendor.isEmpty { parts.append(device.summary.vendor) }
        parts.append(status?.title ?? "Connected")
        return parts.joined(separator: " · ")
    }
}

/// One property: a value for a reading, or the control its type asks for.
struct PropertyRow: View {
    var deviceId: String
    var deviceName: String
    var entry: PropertyEntry
    @Environment(AppModel.self) private var model

    var body: some View {
        let spec = entry.spec
        let label = "\(entry.title) of \(deviceName)"
        if entry.isReadOnly {
            LabeledContent {
                Text(entry.reading() ?? (entry.isUnavailable ? "Not available now" : "—"))
                    .monospacedDigit()
                    .textSelection(.enabled)
            } label: {
                RowLabel(title: entry.title, caption: entry.caption)
            }
            .accessibilityElement(children: .combine)
        } else {
            switch spec.type {
            case .bool:
                Toggle(isOn: Binding(get: { entry.value?.bool ?? false }, set: { on in
                    Task { await model.properties.set(deviceId, spec.id, to: .bool(on)) }
                })) {
                    RowLabel(title: entry.title, caption: entry.caption)
                }
                .accessibilityLabel(label)
            case .number:
                let lo = spec.min ?? 0
                let hi = max(spec.max ?? 100, lo + (spec.step ?? 1))
                LabeledContent {
                    LiveSlider(value: entry.value?.number ?? lo, range: lo...hi, step: spec.step, label: label,
                               onDrag: { model.properties.drag(deviceId, spec.id, to: .number($0)) },
                               valueText: { PropertyWords.format(number: $0, unit: spec.unit) })
                } label: {
                    RowLabel(title: entry.title, caption: entry.caption)
                }
            case .enumeration:
                Picker(selection: Binding(get: { entry.value?.text ?? "" }, set: { v in
                    Task { await model.properties.set(deviceId, spec.id, to: .string(v)) }
                })) {
                    if entry.value == nil { Text("—").tag("") }
                    ForEach(spec.options) { o in
                        Text(o.label).tag(o.value)
                    }
                } label: {
                    RowLabel(title: entry.title, caption: entry.caption)
                }
                .accessibilityLabel(label)
            case .unknown:
                LabeledContent {
                    Text(entry.displayValue)
                } label: {
                    RowLabel(title: entry.title, caption: entry.caption)
                }
            }
        }
    }
}

/// About This Device: what the daemon knows about it.
struct AboutDevicePage: View {
    var deviceId: String
    @Environment(AppModel.self) private var model

    var body: some View {
        Form {
            if let device = model.devices.device(id: deviceId) {
                let s = device.summary
                Section {
                    LabeledContent("Name", value: device.name)
                    LabeledContent("Kind", value: device.kindTitle)
                    LabeledContent("Status", value: DeviceWords.statusTitle(device.status))
                    if !s.vendor.isEmpty { LabeledContent("Maker", value: s.vendor) }
                    if let m = s.model, !m.isEmpty { LabeledContent("Model", value: m) }
                    LabeledContent("Firmware", value: s.firmwareVersion ?? "Not reported")
                    LabeledContent("Driver", value: s.driver ?? "Built in")
                    if s.experimental { LabeledContent("Support", value: "Experimental") }
                }
                Section {
                    LabeledContent("Device ID") { Text(s.id).textSelection(.enabled).multilineTextAlignment(.trailing) }
                    if let serial = s.serial, !serial.isEmpty {
                        LabeledContent("Serial number") { Text(serial).textSelection(.enabled) }
                    }
                    if !s.location.isEmpty, s.location != s.id {
                        LabeledContent("Location") { Text(s.location).textSelection(.enabled).multilineTextAlignment(.trailing) }
                    }
                }
                if s.hasLights {
                    Section {
                        ForEach(s.zones) { z in
                            LabeledContent(z.name, value: DeviceWords.lights(z.ledCount))
                        }
                    } header: {
                        Text("Lights")
                    } footer: {
                        FooterText("\(DeviceWords.lights(s.ledCount)) in all.")
                    }
                }
            }
        }
        .formStyle(.grouped)
        .navigationTitle("About This Device")
    }
}
