// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import OrlumAppCore
import OrlumKit
import SwiftUI

/// Lighting: the lighting editor for every light at once, or for one kind of device.
struct LightingPage: View {
    @Environment(AppModel.self) private var model
    @State private var kind: DeviceKind?

    var body: some View {
        let kinds = model.devices.lightingKinds
        let target: LightingTarget = kind.map { .kind($0) } ?? .all
        let count = model.lighting.devices(for: target).count
        SettingsForm {
            Section {
                PageHeader(symbol: "lightbulb.led", tint: .orange, title: "Lighting",
                           description: "Give every light the same look at once, or every device of one kind.")
                Picker(selection: $kind) {
                    Text("All lights").tag(DeviceKind?.none)
                    if kinds.count > 1 {
                        Divider()
                        ForEach(kinds, id: \.wireName) { k in
                            Text(KindWords.plural(k)).tag(Optional(k))
                        }
                    }
                } label: {
                    RowLabel(title: "Apply to", caption: OverviewWords.devices(count).map { "\($0) with lights" })
                }
                .accessibilityLabel("Devices to change")
            }

            LightingEditor(target: target, title: kind.map(KindWords.plural) ?? "All Lights")
                .id(target)
        }
        .onChange(of: kinds) { _, now in
            if let k = kind, !now.contains(k) { kind = nil }
        }
    }
}
