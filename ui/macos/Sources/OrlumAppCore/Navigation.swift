// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Observation
import OrlumKit

/// A page of the app (design D15).
public enum Destination: Hashable, Sendable {
    case overview
    case device(String)
    case lighting
    case profiles
    case general
    case service
    case about

    /// True for pages that need the daemon (disabled while it is unavailable).
    public var needsDaemon: Bool {
        switch self {
        case .device, .lighting, .profiles: true
        case .overview, .general, .service, .about: false
        }
    }
}

/// The colour of a sidebar row's rounded-square icon (the views map it to a system colour).
public enum SidebarTint: String, Sendable, Equatable {
    case blue, gray, orange, purple, green, indigo, pink, teal, red, yellow
}

/// One sidebar row.
public struct SidebarItem: Hashable, Sendable, Identifiable {
    public var destination: Destination
    public var title: String
    /// SF Symbol.
    public var symbol: String
    public var tint: SidebarTint
    /// A line under the title (a device's state), or nil.
    public var subtitle: String?
    /// False while the daemon is unavailable for pages that need it.
    public var isEnabled: Bool

    public var id: Destination { destination }

    public init(destination: Destination, title: String, symbol: String, tint: SidebarTint, subtitle: String? = nil, isEnabled: Bool = true) {
        self.destination = destination
        self.title = title
        self.symbol = symbol
        self.tint = tint
        self.subtitle = subtitle
        self.isEnabled = isEnabled
    }
}

/// A group of sidebar rows; `title` is nil for groups without a heading.
public struct SidebarSection: Hashable, Sendable, Identifiable {
    public var id: String
    public var title: String?
    public var items: [SidebarItem]

    public init(id: String, title: String?, items: [SidebarItem]) {
        self.id = id
        self.title = title
        self.items = items
    }
}

/// The sidebar, the selection and back/forward (design D14, D15).
@MainActor
@Observable
public final class NavigationModel {
    /// The page shown.
    public private(set) var selection: Destination = .overview
    /// A section on the page to scroll to (from search), cleared by the view once shown.
    public var focusSection: String?
    @ObservationIgnored private var backStack: [Destination] = []
    @ObservationIgnored private var forwardStack: [Destination] = []
    /// Bumped on history changes so `canGoBack`/`canGoForward` are observed.
    private var historyVersion = 0

    /// Creates a model showing Overview.
    public init() {}

    /// True when there is a page to go back to.
    public var canGoBack: Bool {
        _ = historyVersion
        return !backStack.isEmpty
    }

    /// True when there is a page to go forward to.
    public var canGoForward: Bool {
        _ = historyVersion
        return !forwardStack.isEmpty
    }

    /// Shows `destination`, remembering the current page for back.
    public func select(_ destination: Destination, section: String? = nil) {
        focusSection = section
        guard destination != selection else { return }
        backStack.append(selection)
        forwardStack.removeAll()
        selection = destination
        historyVersion += 1
    }

    /// Goes back one page.
    public func goBack() {
        guard let previous = backStack.popLast() else { return }
        forwardStack.append(selection)
        selection = previous
        historyVersion += 1
    }

    /// Goes forward one page.
    public func goForward() {
        guard let next = forwardStack.popLast() else { return }
        backStack.append(selection)
        selection = next
        historyVersion += 1
    }

    /// Drops pages that no longer exist: a removed device, Lighting when no device has lights. When the open page
    /// is one of them, Overview is shown.
    public func reconcile(deviceIds: Set<String>, hasLights: Bool) {
        func exists(_ d: Destination) -> Bool {
            switch d {
            case .device(let id): deviceIds.contains(id)
            case .lighting: hasLights
            default: true
            }
        }
        let before = (backStack.count, forwardStack.count)
        backStack = Self.collapse(backStack.filter(exists))
        forwardStack = Self.collapse(forwardStack.filter(exists))
        if !exists(selection) {
            selection = .overview
            if backStack.last == .overview { backStack.removeLast() }
        }
        if before != (backStack.count, forwardStack.count) { historyVersion += 1 }
    }

    private static func collapse(_ list: [Destination]) -> [Destination] {
        var out: [Destination] = []
        for d in list where out.last != d { out.append(d) }
        return out
    }

    /// The sidebar for the current devices: Overview; Devices (one row each); Lighting (while a device has lights)
    /// and Profiles; General, Service & Diagnostics and About.
    public nonisolated static func sidebar(devices: [DeviceItem], connected: Bool) -> [SidebarSection] {
        func item(_ d: Destination, _ title: String, _ symbol: String, _ tint: SidebarTint, subtitle: String? = nil) -> SidebarItem {
            SidebarItem(destination: d, title: title, symbol: symbol, tint: tint, subtitle: subtitle, isEnabled: connected || !d.needsDaemon)
        }
        var sections = [SidebarSection(id: "main", title: nil, items: [item(.overview, "Overview", "square.grid.2x2", .blue)])]
        if !devices.isEmpty {
            sections.append(SidebarSection(id: "devices", title: "Devices", items: devices.map { d in
                item(.device(d.id), d.name, d.symbol, tint(for: d.kind), subtitle: d.row.line)
            }))
        }
        var lighting: [SidebarItem] = []
        if devices.contains(where: \.hasLights) { lighting.append(item(.lighting, "Lighting", "lightbulb.led", .orange)) }
        lighting.append(item(.profiles, "Profiles", "sparkles", .purple))
        sections.append(SidebarSection(id: "lighting", title: nil, items: lighting))
        sections.append(SidebarSection(id: "app", title: nil, items: [
            item(.general, "General", "gearshape", .gray),
            item(.service, "Service & Diagnostics", "stethoscope", .green),
            item(.about, "About", "info.circle", .gray),
        ]))
        return sections
    }

    /// A page's title.
    public nonisolated static func title(_ destination: Destination, devices: [DeviceItem]) -> String {
        switch destination {
        case .overview: "Overview"
        case .device(let id): devices.first { $0.id == id }?.name ?? "Device"
        case .lighting: "Lighting"
        case .profiles: "Profiles"
        case .general: "General"
        case .service: "Service & Diagnostics"
        case .about: "About"
        }
    }

    /// The icon colour of a device kind.
    public nonisolated static func tint(for kind: DeviceKind) -> SidebarTint {
        switch kind {
        case .keyboard, .mouse, .mousepad: .blue
        case .headset, .microphone, .speaker: .pink
        case .ledStrip, .light: .orange
        case .gpu, .motherboard, .dram, .cooler, .fanHub, .system: .indigo
        default: .gray
        }
    }
}
