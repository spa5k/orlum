// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import AppKit
import OrlumAppCore
import OrlumKit
import SwiftUI

// MARK: Colours

extension SidebarTint {
    /// The system colour of a sidebar icon.
    var color: Color {
        switch self {
        case .blue: .blue
        case .gray: .gray
        case .orange: .orange
        case .purple: .purple
        case .green: .green
        case .indigo: .indigo
        case .pink: .pink
        case .teal: .teal
        case .red: .red
        case .yellow: .yellow
        }
    }
}

extension Color {
    /// A colour from `#rrggbb`; nil for anything else.
    init?(hex: String) {
        guard let c = Hex.components(hex) else { return nil }
        self.init(.sRGB, red: Double(c.r) / 255, green: Double(c.g) / 255, blue: Double(c.b) / 255)
    }

    /// The colour as lower-case `#rrggbb` in sRGB.
    var hexString: String {
        let ns = NSColor(self).usingColorSpace(.sRGB) ?? NSColor(self)
        return Hex.string(red: Double(ns.redComponent), green: Double(ns.greenComponent), blue: Double(ns.blueComponent)).lowercased()
    }
}

// MARK: Icons

/// A white SF Symbol on a rounded square filled with a system colour, as System Settings shows its panes.
struct SettingsIcon: View {
    var symbol: String
    var tint: Color
    var size: CGFloat = 20

    var body: some View {
        RoundedRectangle(cornerRadius: size * 0.25, style: .continuous)
            .fill(tint.gradient)
            .frame(width: size, height: size)
            .overlay {
                Image(systemName: symbol)
                    .resizable()
                    .scaledToFit()
                    .fontWeight(.medium)
                    .foregroundStyle(.white)
                    .padding(size * 0.2)
            }
            .accessibilityHidden(true)
    }
}

/// The header block at the top of a page: a large icon, the title and a description, as newer System Settings panes
/// begin.
struct PageHeader<Trailing: View>: View {
    var symbol: String
    var tint: Color
    var title: String
    var description: String?
    var detail: String?
    @ViewBuilder var trailing: () -> Trailing

    var body: some View {
        HStack(alignment: .center, spacing: 12) {
            SettingsIcon(symbol: symbol, tint: tint, size: 44)
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(.title3.weight(.semibold))
                    .accessibilityAddTraits(.isHeader)
                if let description, !description.isEmpty {
                    Text(description)
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if let detail, !detail.isEmpty {
                    Text(detail)
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 0)
            trailing()
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .combine)
    }
}

extension PageHeader where Trailing == EmptyView {
    init(symbol: String, tint: Color, title: String, description: String? = nil, detail: String? = nil) {
        self.init(symbol: symbol, tint: tint, title: title, description: description, detail: detail) { EmptyView() }
    }
}

/// A label with a secondary line under it, for the left side of a form row.
struct RowLabel: View {
    var title: String
    var caption: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title)
            if let caption, !caption.isEmpty {
                Text(caption)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// A problem shown inside a form: a warning symbol, the message and a Dismiss button.
struct InlineProblem: View {
    var title: String
    var message: String?
    var dismiss: (() -> Void)?

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: "exclamationmark.triangle.fill")
                .foregroundStyle(.yellow)
                .accessibilityLabel("Problem")
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                if let message, !message.isEmpty {
                    Text(message)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                        .textSelection(.enabled)
                }
            }
            Spacer(minLength: 0)
            if let dismiss {
                Button("Dismiss", action: dismiss)
                    .accessibilityLabel("Dismiss: \(title)")
            }
        }
    }
}

/// Explanatory text under a section, aligned to the leading edge as System Settings shows it.
struct FooterText: View {
    var text: String
    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .font(.footnote)
            .foregroundStyle(.secondary)
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            .fixedSize(horizontal: false, vertical: true)
    }
}

/// A row of small colour dots (profile previews). Decorative: the row's text says what it is.
struct ColourDots: View {
    var colours: [String]
    var size: CGFloat = 12

    var body: some View {
        HStack(spacing: 3) {
            ForEach(Array(colours.enumerated()), id: \.offset) { _, hex in
                Circle()
                    .fill(Color(hex: hex) ?? .clear)
                    .overlay(Circle().strokeBorder(.primary.opacity(0.15), lineWidth: 0.5))
                    .frame(width: size, height: size)
            }
        }
        .accessibilityHidden(true)
    }
}

/// A row that opens another page of the sidebar (not a sub-page): looks like a navigation row with a chevron.
struct OpenPageRow<Label: View>: View {
    var accessibilityLabel: String
    var action: () -> Void
    @ViewBuilder var label: () -> Label

    var body: some View {
        Button(action: action) {
            HStack {
                label()
                Spacer(minLength: 4)
                Image(systemName: "chevron.right")
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(.tertiary)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(accessibilityLabel)
        .accessibilityHint("Opens its page")
    }
}

/// A slider whose value follows the daemon but stays where the person drags it until the daemon catches up.
///
/// `onDrag` gets every value while dragging (send it through a throttle); the last one is always among them.
struct LiveSlider: View {
    var value: Double
    var range: ClosedRange<Double>
    var step: Double?
    var label: String
    var onDrag: (Double) -> Void
    var valueText: ((Double) -> String)?

    @State private var local: Double?
    @State private var editing = false
    @State private var lastEdit = Date.distantPast

    var body: some View {
        let shown = local ?? value
        HStack(spacing: 8) {
            slider(shown)
                .labelsHidden()
                .frame(minWidth: 120, maxWidth: 220)
                .accessibilityLabel(label)
                .accessibilityValue(valueText?(shown) ?? "\(Int(shown))")
            if let valueText {
                Text(valueText(shown))
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
                    .frame(minWidth: 64, alignment: .trailing)
                    .accessibilityHidden(true)
            }
        }
        .onChange(of: value) { _, now in
            guard let l = local, !editing else { return }
            if abs(now - l) < (step ?? 0.001) / 2 + 0.0005 || Date().timeIntervalSince(lastEdit) > 0.8 { local = nil }
        }
    }

    /// Up to this many steps the slider shows tick marks, as System Settings does for a few fixed values.
    private static let maxTicks = 16

    @ViewBuilder private func slider(_ shown: Double) -> some View {
        let binding = Binding<Double>(get: { shown }, set: { raw in
            let v = Self.snap(raw, to: step, in: range)
            guard v != local else { return }
            local = v
            lastEdit = Date()
            onDrag(v)
        })
        if let step, step > 0, (range.upperBound - range.lowerBound) / step <= Double(Self.maxTicks) {
            Slider(value: binding, in: range, step: step) { Text(label) } onEditingChanged: { editing = $0; if !$0 { lastEdit = Date() } }
        } else {
            Slider(value: binding, in: range) { Text(label) } onEditingChanged: { editing = $0; if !$0 { lastEdit = Date() } }
        }
    }

    /// The value rounded to the step (a continuous slider still sends values on the step).
    static func snap(_ v: Double, to step: Double?, in range: ClosedRange<Double>) -> Double {
        guard let step, step > 0 else { return v }
        let snapped = range.lowerBound + ((v - range.lowerBound) / step).rounded() * step
        return min(max((snapped * 1e6).rounded() / 1e6, range.lowerBound), range.upperBound)
    }
}

/// A colour well whose colour follows the daemon but stays on what the person picks until the daemon catches up.
struct LiveColorPicker: View {
    var hex: String?
    var label: String
    var onPick: (String) -> Void

    @State private var local: String?
    @State private var lastEdit = Date.distantPast

    var body: some View {
        let shown = local ?? hex ?? "#808080"
        ColorPicker(selection: Binding(get: { Color(hex: shown) ?? .gray }, set: { c in
            let h = c.hexString
            guard h != local else { return }
            local = h
            lastEdit = Date()
            onPick(h)
        }), supportsOpacity: false) {
            Text(label)
        }
        .labelsHidden()
        .accessibilityLabel(label)
        .accessibilityValue(ColourNames.name(of: shown) ?? shown)
        .onChange(of: hex) { _, now in
            if now == local || Date().timeIntervalSince(lastEdit) > 0.8 { local = nil }
        }
    }
}

// MARK: Formatting

enum Formatting {
    /// "5 min ago" for an RFC 3339 time; "" when it does not parse.
    static func ago(_ rfc3339: String, now: Date = Date()) -> String {
        DiagnosticsWords.date(rfc3339).map { DeviceWords.age($0, now: now) } ?? ""
    }

    /// The app's version from its bundle, or "Development build".
    static var appVersion: String {
        let info = Bundle.main.infoDictionary
        guard let v = info?["CFBundleShortVersionString"] as? String else { return "Development build" }
        if let b = info?["CFBundleVersion"] as? String, b != v { return "\(v) (\(b))" }
        return v
    }

    /// The percentage text of 0...1.
    static func percent(_ v: Double) -> String { "\(Int((v * 100).rounded()))%" }
}
