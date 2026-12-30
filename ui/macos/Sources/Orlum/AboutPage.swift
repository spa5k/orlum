// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import AppKit
import OrlumAppCore
import SwiftUI

/// About: the app, its versions, the licence and the source code.
struct AboutPage: View {
    static let repository = URL(string: "https://github.com/spa5k/orlum")!
    @Environment(AppModel.self) private var model

    var body: some View {
        SettingsForm {
            Section {
                VStack(spacing: 6) {
                    if LoginItem.isBundled {
                        Image(nsImage: NSApp.applicationIconImage)
                            .resizable()
                            .frame(width: 72, height: 72)
                            .accessibilityHidden(true)
                    } else {
                        SettingsIcon(symbol: "lightbulb.led", tint: .orange, size: 64)
                    }
                    Text("Orlum")
                        .font(.title2.weight(.semibold))
                        .accessibilityAddTraits(.isHeader)
                    Text("Lighting for your devices, from one place.")
                        .foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 8)
            }
            Section {
                LabeledContent("App version") { Text(Formatting.appVersion).textSelection(.enabled) }
                LabeledContent("Service version") {
                    Text(model.hello?.daemonVersion ?? "Not connected").textSelection(.enabled)
                }
                if let instance = model.instance { LabeledContent("Test instance", value: instance) }
            }
            Section {
                LabeledContent("Licence", value: "GPL-3.0-or-later")
                    .id("licence")
                LabeledContent("Source code") {
                    Link("github.com/spa5k/orlum", destination: Self.repository)
                        .accessibilityLabel("Source code on GitHub")
                }
            } footer: {
                FooterText("Orlum is free software: you can share and change it under the GNU General Public License, version 3 or later. It comes with no warranty.")
            }
        }
    }
}
