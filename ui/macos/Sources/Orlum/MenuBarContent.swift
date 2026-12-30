// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import AppKit
import OrlumAppCore
import SwiftUI

/// The menu bar item's menu: every light on or off, the profiles, Open Orlum and Quit (design D18).
struct MenuBarContent: View {
    @Environment(AppModel.self) private var model
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        if let problem = model.problem {
            Text(problem.title)
            if problem.action == .turnOn, model.service != nil {
                Button("Turn On Orlum") { Task { await model.turnOnOrlum() } }
                    .disabled(model.isChangingService)
            }
        } else {
            if model.lighting.allLightsAvailable {
                Toggle("All Lights", isOn: Binding(get: { model.lighting.allLightsOn }, set: { on in
                    Task { await model.lighting.setAllLights(on) }
                }))
                .disabled(model.lighting.isSwitching)
            }
            if !model.profiles.profiles.isEmpty {
                Divider()
                Section("Profiles") {
                    ForEach(model.profiles.profiles) { p in
                        Toggle(p.title, isOn: Binding(get: { model.profiles.isActive(p.name) }, set: { _ in
                            Task { await model.profiles.load(p.name) }
                        }))
                    }
                }
            }
        }
        Divider()
        Button("Open Orlum") {
            openWindow(id: OrlumApp.mainWindow)
            NSApp.activate(ignoringOtherApps: true)
        }
        .keyboardShortcut("o")
        Button("Quit Orlum") { NSApp.terminate(nil) }
            .keyboardShortcut("q")
    }
}
