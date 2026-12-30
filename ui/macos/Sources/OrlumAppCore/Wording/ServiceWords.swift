// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import OrlumKit

/// Words for Service & Diagnostics (ported from `DiagnosticsWording`).
public enum DiagnosticsWords {
    /// "Running, version 0.1.0 · 1 warning", or "Not connected".
    public static func summary(connected: Bool, version: String?, warnings: Int) -> String {
        guard connected else { return "Not connected" }
        let text = (version ?? "").trimmingCharacters(in: .whitespaces).isEmpty ? "Running" : "Running, version \(version ?? "")"
        switch warnings {
        case 0: return text
        case 1: return "\(text) · 1 warning"
        default: return "\(text) · \(warnings) warnings"
        }
    }

    /// How the daemon runs.
    public static func mode(_ mode: String?) -> String {
        switch mode {
        case "service": "System service"
        case "run": "Background agent"
        case "standalone": "Inside another app"
        case nil, "": "Unknown"
        case let other?: other
        }
    }

    /// "6, all working" or "6: 5 working, 1 offline".
    public static func deviceCounts(_ counts: DeviceCounts) -> String {
        if counts.total == 0 { return "None" }
        if counts.byStatus.isEmpty { return "\(counts.total)" }
        if counts.byStatus.count == 1, counts.byStatus["ok"] != nil {
            return counts.total == 1 ? "1, working" : "\(counts.total), all working"
        }
        let parts = counts.byStatus.sorted { a, b in
            if (a.key == "ok") != (b.key == "ok") { return a.key == "ok" }
            return a.key < b.key
        }.map { "\($0.value) \(statusWord($0.key))" }
        return "\(counts.total): \(parts.joined(separator: ", "))"
    }

    private static func statusWord(_ status: String) -> String {
        switch status {
        case "ok": "working"
        case "offline": "offline"
        case "error": "with a problem"
        case "busy": "used by another app"
        case "access_denied": "waiting for permission"
        case "unsupported": "not supported"
        default: status.replacingOccurrences(of: "_", with: " ")
        }
    }

    /// What kind of app a connected client is.
    public static func clientKind(_ kind: ClientKind) -> String {
        switch kind {
        case .ui: "App"
        case .cli: "Command line"
        case .mcp: "AI tool"
        case .bridge: "Vendor bridge"
        default: "Other"
        }
    }

    /// "mcp:claude-code" → "claude-code (AI tool)".
    public static func attribution(_ client: String) -> String {
        guard let colon = client.firstIndex(of: ":") else { return client }
        let kind = ClientKind(wireName: String(client[..<colon]))
        let name = String(client[client.index(after: colon)...])
        return "\(name) (\(clientKind(kind)))"
    }

    /// What a method did: "state.set_color" → "Set a colour".
    public static func method(_ method: String) -> String {
        switch method {
        case "state.set_color": "Set a colour"
        case "state.set_effect": "Started an effect"
        case "state.set_mode": "Chose a built-in mode"
        case "state.off": "Turned the lights off"
        case "profiles.load": "Switched profile"
        case "properties.set": "Changed a setting"
        default: method
        }
    }

    /// "42 s", "5 min", "3 h 20 min", "2 d 4 h".
    public static func uptime(seconds: Int) -> String {
        if seconds < 60 { return "\(seconds) s" }
        if seconds < 3600 { return "\(seconds / 60) min" }
        if seconds < 86400 {
            let m = (seconds % 3600) / 60
            return m == 0 ? "\(seconds / 3600) h" : "\(seconds / 3600) h \(m) min"
        }
        let h = (seconds % 86400) / 3600
        return h == 0 ? "\(seconds / 86400) d" : "\(seconds / 86400) d \(h) h"
    }

    /// Parses an RFC 3339 time from the daemon.
    public static func date(_ rfc3339: String) -> Date? {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = f.date(from: rfc3339) { return d }
        f.formatOptions = [.withInternetDateTime]
        return f.date(from: rfc3339)
    }
}

/// What is wrong while the app cannot use the daemon.
public enum ServiceProblemKind: Sendable, Equatable {
    /// The first attempt is still running.
    case connecting
    /// The launchd agent is not installed, or installed but not running: "Orlum is turned off".
    case turnedOff
    /// The daemon runs but does not answer.
    case notResponding
    /// The daemon speaks another protocol version.
    case differentVersion
    /// The socket is served by another user.
    case untrusted
    /// A test instance (`ORLUM_INSTANCE`) is not running.
    case testInstanceMissing
    /// Anything else.
    case other
}

/// The one button that fixes it.
public enum ServiceProblemAction: Sendable, Equatable {
    case none
    /// "Turn On Orlum": `orlumd install`, or `start` when installed.
    case turnOn
    /// "Restart Orlum": `orlumd install --force`.
    case restart
}

/// The "Orlum is turned off" state in plain words (ported from `ServiceProblem`, with the macOS agent instead of the
/// Windows service).
public struct ServiceProblem: Sendable, Equatable {
    public var kind: ServiceProblemKind
    public var title: String
    public var message: String
    public var action: ServiceProblemAction
    /// True while the app is still waiting (show progress instead of a warning).
    public var isWaiting: Bool

    public init(kind: ServiceProblemKind, title: String, message: String, action: ServiceProblemAction, isWaiting: Bool) {
        self.kind = kind
        self.title = title
        self.message = message
        self.action = action
        self.isWaiting = isWaiting
    }

    /// The button's label, or nil.
    public var actionLabel: String? {
        switch action {
        case .none: nil
        case .turnOn: "Turn On Orlum"
        case .restart: "Restart Orlum"
        }
    }

    /// Describes a connection state. `agentInstalled` says whether the launchd agent's plist exists; `instance` is the
    /// test instance, if any. Nil when connected.
    public static func describe(_ state: ConnectionState, agentInstalled: Bool, instance: String?) -> ServiceProblem? {
        switch state {
        case .connected:
            return nil
        case .idle, .connecting:
            return ServiceProblem(kind: .connecting, title: "Connecting to Orlum", message: "This takes a moment.",
                                  action: .none, isWaiting: true)
        case .untrusted:
            return ServiceProblem(kind: .untrusted, title: "Orlum doesn't trust the program it found",
                                  message: "Another program is answering in place of Orlum, so Orlum won't use it. Restart your Mac. If this keeps happening, install Orlum again.",
                                  action: .none, isWaiting: false)
        case .unavailable(let error):
            if error.code == .unsupported && error.reason == ErrorReason.protocolVersion {
                return ServiceProblem(kind: .differentVersion, title: "Orlum needs updating",
                                      message: "This app and the Orlum background service are from different versions. Install the latest Orlum to update both.",
                                      action: .restart, isWaiting: false)
            }
            if let instance {
                return ServiceProblem(kind: .testInstanceMissing, title: "Orlum's test service isn't running",
                                      message: "Start it with `orlumd run --virtual --instance \(instance)` to use your devices.",
                                      action: .none, isWaiting: false)
            }
            if error.reason == ErrorReason.timeout {
                return ServiceProblem(kind: .notResponding, title: "Orlum isn't responding",
                                      message: "Orlum's background service is on but doesn't answer. Press Restart Orlum.",
                                      action: .restart, isWaiting: false)
            }
            if error.code != .daemonUnavailable {
                return ServiceProblem(kind: .other, title: "Orlum isn't working right now",
                                      message: "Orlum can't use its background service. Restart your Mac. If this keeps happening, install Orlum again.",
                                      action: .restart, isWaiting: false)
            }
            return ServiceProblem(kind: .turnedOff, title: "Orlum is turned off",
                                  message: agentInstalled
                                      ? "Orlum's background service, which talks to your devices, isn't running. Turn it on to use your devices."
                                      : "Orlum needs its background service to talk to your devices. Turn it on to start it now and every time you log in.",
                                  action: .turnOn, isWaiting: false)
        }
    }

    /// The technical text for "Details": code (reason), message, hint and the socket, one per line.
    public static func details(_ error: OrlumError?, socket: String) -> String {
        var lines: [String] = []
        if let error {
            lines.append(error.reason.map { "\(error.code.wireName) (\($0))" } ?? error.code.wireName)
            if !error.message.isEmpty { lines.append(error.message) }
            if let hint = error.hint, !hint.isEmpty { lines.append(hint) }
        }
        lines.append("Socket: \(socket)")
        return lines.joined(separator: "\n")
    }
}
