// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import OrlumAppCore
import OrlumKit
import SwiftUI

/// What is wrong while the daemon cannot be used, with the one button that fixes it (design D17).
struct ProblemView: View {
    @Environment(AppModel.self) private var model
    @State private var showDetails = false

    var body: some View {
        if let problem = model.problem {
            ContentUnavailableView {
                Label {
                    Text(problem.title)
                } icon: {
                    if problem.isWaiting {
                        ProgressView().controlSize(.large)
                    } else {
                        Image(systemName: problem.kind == .turnedOff ? "power.circle" : "exclamationmark.triangle")
                    }
                }
            } description: {
                VStack(spacing: 8) {
                    Text(LocalizedStringKey(problem.message))
                    if let error = model.serviceError {
                        Text(error.hint.map { "\(error.message). \($0)" } ?? error.message)
                            .foregroundStyle(.red)
                            .textSelection(.enabled)
                    }
                }
            } actions: {
                VStack(spacing: 10) {
                    if let label = problem.actionLabel {
                        HStack(spacing: 8) {
                            Button(label) {
                                Task { await model.performProblemAction() }
                            }
                            .buttonStyle(.borderedProminent)
                            .controlSize(.large)
                            .disabled(model.isChangingService || model.service == nil)
                            .keyboardShortcut(.defaultAction)
                            if model.isChangingService {
                                ProgressView().controlSize(.small).accessibilityLabel("Working")
                            }
                        }
                        if model.service == nil {
                            Text("Not available in preview mode.").font(.caption).foregroundStyle(.secondary)
                        }
                    }
                    if !problem.isWaiting {
                        Button("Try Again") { model.retryNow() }
                            .buttonStyle(.link)
                        DisclosureGroup("Details", isExpanded: $showDetails) {
                            Text(model.problemDetails)
                                .font(.caption.monospaced())
                                .foregroundStyle(.secondary)
                                .textSelection(.enabled)
                                .frame(maxWidth: 420, alignment: .leading)
                                .padding(.top, 4)
                        }
                        .frame(maxWidth: 420)
                    }
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }
}
