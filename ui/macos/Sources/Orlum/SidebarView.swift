// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import OrlumAppCore
import OrlumKit
import SwiftUI

/// The sidebar: Overview, the devices, Lighting and Profiles, then the app's own pages (design D15). While the
/// search field has text it lists the matching pages and settings instead.
struct SidebarView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        if model.searchText.trimmingCharacters(in: .whitespaces).isEmpty {
            PageList()
        } else {
            SearchResultList()
        }
    }
}

private struct PageList: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let selection = Binding<Destination?>(
            get: { model.navigation.selection },
            set: { if let d = $0 { model.navigation.select(d) } })
        List(selection: selection) {
            ForEach(model.sidebar) { section in
                if let title = section.title {
                    Section(title) { rows(section) }
                } else {
                    Section { rows(section) }
                }
            }
        }
        .listStyle(.sidebar)
    }

    private func rows(_ section: SidebarSection) -> some View {
        ForEach(section.items) { item in
            SidebarRow(item: item, tone: tone(item))
                .tag(item.destination)
                .modifier(DisabledWhen(disabled: !item.isEnabled))
        }
    }

    private func tone(_ item: SidebarItem) -> DeviceTone {
        guard case .device(let id) = item.destination else { return .normal }
        return model.devices.device(id: id)?.row.tone ?? .normal
    }
}

/// One sidebar row: the coloured icon, the title, and for a device that is not working a short line under it.
struct SidebarRow: View {
    var item: SidebarItem
    var tone: DeviceTone = .normal

    var body: some View {
        Label {
            HStack(spacing: 4) {
                Text(item.title)
                    .lineLimit(1)
                Spacer(minLength: 0)
                if tone == .problem {
                    Image(systemName: "exclamationmark.triangle.fill")
                        .symbolRenderingMode(.multicolor)
                        .font(.caption)
                } else if tone == .resting {
                    Image(systemName: "moon.zzz")
                        .foregroundStyle(.secondary)
                        .font(.caption)
                }
            }
        } icon: {
            SettingsIcon(symbol: item.symbol, tint: item.isEnabled ? item.tint.color : .gray)
                .opacity(item.isEnabled ? 1 : 0.5)
        }
        .help(item.subtitle ?? item.title)
        .accessibilityLabel(accessibilityText)
    }

    private var accessibilityText: String {
        var text = item.title
        if tone != .normal, let subtitle = item.subtitle { text += ", \(subtitle)" }
        if !item.isEnabled { text += ", unavailable while Orlum is turned off" }
        return text
    }
}

/// The search results: pages, settings, devices and profiles that match.
private struct SearchResultList: View {
    @Environment(AppModel.self) private var model
    @State private var chosen: String?

    var body: some View {
        let results = model.searchResults
        let selection = Binding<String?>(get: { chosen }, set: { id in
            chosen = id
            if let r = results.first(where: { $0.id == id }) { model.open(r) }
        })
        List(selection: selection) {
            if results.isEmpty {
                Text("No Results")
                    .foregroundStyle(.secondary)
                    .selectionDisabled()
            } else {
                Section("Results") {
                    ForEach(results) { result in
                        let page = pageItem(result.destination)
                        Label {
                            VStack(alignment: .leading, spacing: 0) {
                                Text(result.title).lineLimit(1)
                                if let subtitle = result.subtitle {
                                    Text(subtitle).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                                }
                            }
                        } icon: {
                            SettingsIcon(symbol: result.kind == .page || result.kind == .device ? result.symbol : page?.symbol ?? result.symbol,
                                         tint: page?.tint.color ?? .gray)
                        }
                        .tag(result.id)
                        .modifier(DisabledWhen(disabled: page?.isEnabled == false))
                        .accessibilityLabel([result.title, result.subtitle].compactMap { $0 }.joined(separator: ", "))
                    }
                }
            }
        }
        .listStyle(.sidebar)
        .onChange(of: model.searchText) { chosen = nil }
    }

    private func pageItem(_ destination: Destination) -> SidebarItem? {
        NavigationModel.sidebar(devices: model.devices.devices, connected: model.isConnected)
            .flatMap(\.items)
            .first { $0.destination == destination }
    }
}

/// Disables a sidebar row only when it must be: `.disabled(false)` still draws a row's text grey in a sidebar list.
private struct DisabledWhen: ViewModifier {
    var disabled: Bool

    func body(content: Content) -> some View {
        if disabled {
            content.disabled(true).selectionDisabled(true)
        } else {
            content
        }
    }
}
