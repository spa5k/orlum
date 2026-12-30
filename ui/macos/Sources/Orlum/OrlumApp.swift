// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import AppKit
import OrlumAppCore
import OrlumKit
import SwiftUI

/// The Orlum app: one System Settings-like window and a menu bar item (design D14, D18).
@main
struct OrlumApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @State private var model: AppModel
    @State private var router = DetailRouter()

    init() {
        var preview = ProcessInfo.processInfo.environment["ORLUM_PREVIEW"] == "1"
        #if DEBUG
        if let options = SnapshotRunner.options(), !options.live { preview = true }
        #endif
        let model = preview ? AppModel.preview() : AppModel.live()
        model.start()
        _model = State(initialValue: model)
        AppDelegate.settings = model.settings
    }

    var body: some Scene {
        Window("Orlum", id: Self.mainWindow) {
            RootView()
                .environment(model)
                .environment(router)
                .frame(minWidth: RootView.minimumSize.width, minHeight: RootView.minimumSize.height)
                #if DEBUG
                .task { await SnapshotRunner.runIfAsked(model: model, router: router) }
                #endif
        }
        .defaultSize(width: 880, height: 640)
        .windowResizability(.contentMinSize)
        .commands { AppCommands(model: model, router: router) }

        MenuBarExtra(isInserted: Binding(get: { model.settings.showInMenuBar }, set: { model.settings.showInMenuBar = $0 })) {
            MenuBarContent()
                .environment(model)
        } label: {
            Label("Orlum", systemImage: "lightbulb.led")
        }
    }

    static let mainWindow = "main"
}

/// Keeps the app running after its window closes while the menu bar item is shown.
final class AppDelegate: NSObject, NSApplicationDelegate {
    @MainActor static var settings: AppSettings?

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        MainActor.assumeIsolated { !(Self.settings?.showInMenuBar ?? true) }
    }
}

/// Back and forward in the View menu with the keyboard shortcuts System Settings uses.
struct AppCommands: Commands {
    var model: AppModel
    var router: DetailRouter

    var body: some Commands {
        CommandGroup(before: .sidebar) {
            Button("Back") { router.goBack(model.navigation) }
                .keyboardShortcut("[", modifiers: .command)
                .disabled(!router.canGoBack(model.navigation))
            Button("Forward") { model.navigation.goForward() }
                .keyboardShortcut("]", modifiers: .command)
                .disabled(!model.navigation.canGoForward)
            Divider()
        }
        CommandGroup(replacing: .newItem) {}
    }
}
