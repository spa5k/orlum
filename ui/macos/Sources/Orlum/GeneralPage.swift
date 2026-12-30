// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import AppKit
import OrlumAppCore
import ServiceManagement
import SwiftUI

/// General: open at login and the menu bar item.
struct GeneralPage: View {
    @Environment(AppModel.self) private var model
    @State private var login = LoginItem.state()
    @State private var loginError: String?

    var body: some View {
        @Bindable var settings = model.settings
        SettingsForm {
            Section {
                PageHeader(symbol: "gearshape", tint: .gray, title: "General",
                           description: "How the Orlum app starts and where it shows.")
            }
            Section {
                Toggle(isOn: Binding(get: { login.isOn }, set: { on in
                    loginError = LoginItem.set(on)
                    login = LoginItem.state()
                })) {
                    RowLabel(title: "Open at login", caption: login.caption)
                }
                .disabled(!login.canChange)
                .id("login")
                if login == .requiresApproval {
                    Button("Open Login Items Settings…") { SMAppService.openSystemSettingsLoginItems() }
                }
                if let loginError {
                    InlineProblem(title: "Open at login didn't change", message: loginError) { self.loginError = nil }
                }
                Toggle(isOn: $settings.showInMenuBar) {
                    RowLabel(title: "Show in menu bar",
                             caption: "Switch profiles and lights from the menu bar. While it shows, closing the window keeps Orlum running.")
                }
                .id("menu-bar")
            } footer: {
                FooterText("Orlum's background service keeps your lights going when this app is closed.")
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            login = LoginItem.state()
        }
    }
}

/// "Open at login" through `SMAppService.mainApp`.
enum LoginItem {
    /// True when the app runs as an `.app` bundle (macOS can open only a bundle at login).
    static var isBundled: Bool { Bundle.main.bundleURL.pathExtension == "app" }

    static func state() -> LoginItemState {
        guard isBundled else { return .notBundled }
        switch SMAppService.mainApp.status {
        case .enabled: return .enabled
        case .requiresApproval: return .requiresApproval
        default: return .disabled
        }
    }

    /// Registers or unregisters; returns the error message, nil on success.
    static func set(_ on: Bool) -> String? {
        guard isBundled else { return LoginItemState.notBundled.caption }
        do {
            if on { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
            return nil
        } catch {
            return error.localizedDescription
        }
    }
}
