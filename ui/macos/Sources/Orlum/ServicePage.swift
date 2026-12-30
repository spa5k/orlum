// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import AppKit
import OrlumAppCore
import OrlumKit
import SwiftUI

/// Service & Diagnostics: the background service, who is connected, who changed the lights, other lighting apps,
/// looking for devices again, and turning Orlum off.
struct ServicePage: View {
    @Environment(AppModel.self) private var model
    @State private var confirmTurnOff = false

    var body: some View {
        let diag = model.diagnostics
        let status = model.isConnected ? diag.status : nil
        SettingsForm {
            Section {
                PageHeader(symbol: "stethoscope", tint: .green, title: "Service & Diagnostics",
                           description: diag.summary(connected: model.isConnected))
            }

            if let problem = model.problem {
                Section {
                    HStack(alignment: .center, spacing: 10) {
                        if problem.isWaiting {
                            ProgressView().controlSize(.small)
                        } else {
                            Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.yellow).accessibilityLabel("Problem")
                        }
                        RowLabel(title: problem.title, caption: problem.message)
                        Spacer(minLength: 8)
                        if let label = problem.actionLabel {
                            Button(label) { Task { await model.performProblemAction() } }
                                .disabled(model.isChangingService || model.service == nil)
                        }
                    }
                    LabeledContent("Socket") { Text(model.endpointDescription).textSelection(.enabled).multilineTextAlignment(.trailing) }
                }
            }

            if let status {
                Section("Orlum Service") {
                    LabeledContent("Version", value: status.daemonVersion)
                    LabeledContent("Runs as", value: DiagnosticsWords.mode(status.mode))
                    LabeledContent("Running for", value: DiagnosticsWords.uptime(seconds: status.uptimeSeconds))
                    if let instance = status.instance { LabeledContent("Test instance", value: instance) }
                    LabeledContent("Devices", value: DiagnosticsWords.deviceCounts(status.devices))
                    LabeledContent {
                        HStack {
                            Text(abbreviate(status.dataDir))
                                .lineLimit(1)
                                .truncationMode(.middle)
                                .help(status.dataDir)
                                .textSelection(.enabled)
                            Button("Show in Finder") { showInFinder(status.dataDir) }
                                .accessibilityLabel("Show the data folder in Finder")
                        }
                    } label: {
                        Text("Data folder")
                    }
                }

                if !status.warnings.isEmpty {
                    Section("Warnings") {
                        ForEach(Array(status.warnings.enumerated()), id: \.offset) { _, w in
                            HStack(alignment: .firstTextBaseline, spacing: 8) {
                                Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.yellow).accessibilityLabel("Warning")
                                RowLabel(title: Words.capitalized(w.message), caption: w.hint)
                            }
                        }
                    }
                }

                Section("Connected Apps") {
                    if status.clients.isEmpty {
                        Text("None").foregroundStyle(.secondary)
                    }
                    ForEach(Array(status.clients.enumerated()), id: \.offset) { _, c in
                        LabeledContent {
                            Text(Formatting.ago(c.connectedAt).isEmpty ? "" : "Connected \(Formatting.ago(c.connectedAt))")
                        } label: {
                            RowLabel(title: c.name, caption: DiagnosticsWords.clientKind(c.kind))
                        }
                    }
                }

                Section("Who Changed My Lights") {
                    if diag.changes.isEmpty {
                        Text("No changes yet.").foregroundStyle(.secondary)
                    }
                    ForEach(diag.changes.prefix(10)) { c in
                        LabeledContent {
                            Text(c.at.map { DeviceWords.age($0) } ?? "")
                        } label: {
                            RowLabel(title: "\(c.deviceName): \(c.what)", caption: c.who)
                        }
                    }
                }
                .id("changes")

                Section {
                    if diag.conflictingApps.isEmpty {
                        Text(diag.conflicts == nil ? "Not checked." : "None are running.").foregroundStyle(.secondary)
                    }
                    ForEach(Array((diag.conflicts?.software ?? []).enumerated()), id: \.offset) { _, s in
                        RowLabel(title: s.name, caption: s.hint ?? (s.affectedDevices.isEmpty ? nil : "Uses \(s.affectedDevices.joined(separator: ", "))"))
                    }
                    ForEach(Array((diag.conflicts?.conflicts ?? []).enumerated()), id: \.offset) { _, c in
                        RowLabel(title: c.name, caption: c.detail)
                    }
                } header: {
                    Text("Other Lighting Apps")
                } footer: {
                    if let hint = diag.conflicts?.hint, !diag.conflictingApps.isEmpty { FooterText(hint) }
                }
                .id("conflicts")
            }

            Section {
                LabeledContent {
                    HStack(spacing: 8) {
                        if diag.isRescanning { ProgressView().controlSize(.small) }
                        Button("Look Again") { Task { await diag.rescan() } }
                            .disabled(!model.isConnected || diag.isRescanning)
                            .accessibilityLabel("Look for devices again")
                    }
                } label: {
                    RowLabel(title: "Look for devices", caption: diag.rescanMessage ?? "Finds devices that were plugged in or woke up.")
                }
                .id("rescan")

                LabeledContent {
                    HStack(spacing: 8) {
                        if model.isChangingService { ProgressView().controlSize(.small) }
                        Button("Turn Off Orlum…") { confirmTurnOff = true }
                            .disabled(!model.isConnected || model.isChangingService || model.service == nil)
                    }
                } label: {
                    RowLabel(title: "Turn off Orlum", caption: "Stops the background service until you turn it on again or log in.")
                }
                .id("turn-off")

                if let error = model.serviceError ?? diag.lastError.flatMap({ model.isConnected ? $0 : nil }) {
                    InlineProblem(title: "That didn't work", message: error.hint.map { "\(error.message). \($0)" } ?? error.message)
                }
            }
        }
        .onAppear { diag.startRefreshing() }
        .onDisappear { diag.stopRefreshing() }
        .confirmationDialog("Turn off Orlum?", isPresented: $confirmTurnOff) {
            Button("Turn Off", role: .destructive) { Task { await model.turnOffOrlum() } }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Effects stop, and the lights keep the last colour they showed. Orlum starts again when you log in.")
        }
    }

    private func abbreviate(_ path: String) -> String { (path as NSString).abbreviatingWithTildeInPath }

    private func showInFinder(_ path: String) {
        let url = URL(fileURLWithPath: (path as NSString).expandingTildeInPath)
        NSWorkspace.shared.activateFileViewerSelecting([url])
    }
}
