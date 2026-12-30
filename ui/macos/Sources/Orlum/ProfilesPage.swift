// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import OrlumAppCore
import OrlumKit
import SwiftUI

/// Profiles: the saved looks, which one is on, saving, renaming, deleting, and the ready-made ones.
struct ProfilesPage: View {
    @Environment(AppModel.self) private var model
    @State private var editing: ProfileEdit?
    @State private var deleting: ProfileSummary?
    @State private var replacing: PendingSave?
    @State private var loadNote: String?

    var body: some View {
        let store = model.profiles
        SettingsForm {
            Section {
                PageHeader(symbol: "sparkles", tint: .purple, title: "Profiles",
                           description: "Saved looks for all your lights. Choose one to switch to it.")
            }

            Section {
                if store.profiles.isEmpty {
                    Text("No profiles yet. Save the current lights, or add a ready-made one.")
                        .foregroundStyle(.secondary)
                }
                ForEach(Array(store.profiles.enumerated()), id: \.element.name) { index, profile in
                    ProfileRow(profile: profile, index: index, count: store.profiles.count,
                               load: { load(profile) },
                               rename: { editing = .rename(profile) },
                               delete: { deleting = profile })
                        .id("profile:\(profile.name)")
                }
                if let loadNote {
                    InlineProblem(title: loadNote, message: nil) { self.loadNote = nil }
                }
                if let error = store.lastError {
                    InlineProblem(title: "That didn't work", message: error.message) { store.dismissError() }
                }
            } header: {
                Text("Your Profiles")
            } footer: {
                HStack {
                    Spacer()
                    Button("Save Current Lights…") { editing = .save }
                        .disabled(!model.lighting.allLightsAvailable)
                }
            }
            .id("profiles")

            if !store.invalidProfiles.isEmpty {
                Section("Can't Be Loaded") {
                    ForEach(store.invalidProfiles) { p in
                        HStack {
                            RowLabel(title: p.title, caption: p.error ?? "This profile file has a mistake.")
                            Spacer()
                            Button("Delete…") { deleting = p }
                                .accessibilityLabel("Delete \(p.title)")
                        }
                    }
                }
            }

            if !store.readyMade.isEmpty {
                Section {
                    NavigationLink(value: SubPage.readyMade) {
                        RowLabel(title: "Ready-made profiles",
                                 caption: store.readyMadeNotAdded.isEmpty ? "All added" : "\(store.readyMadeNotAdded.count) to add")
                    }
                }
                .id("ready-made")
            }
        }
        .sheet(item: $editing) { edit in
            ProfileNameSheet(edit: edit) { name in
                await finish(edit, name: name)
            }
        }
        .confirmationDialog("Delete “\(deleting?.title ?? "")”?", isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
                            presenting: deleting) { p in
            Button("Delete", role: .destructive) { Task { await store.delete(p.name) } }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("The lights don't change. You can't undo this.")
        }
        .confirmationDialog("Replace “\(replacing?.title ?? "")”?", isPresented: Binding(get: { replacing != nil }, set: { if !$0 { replacing = nil } }),
                            presenting: replacing) { pending in
            Button("Replace", role: .destructive) {
                Task { _ = await store.save(displayName: pending.title, overwrite: true) }
            }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("A profile with this name exists. Replacing it saves the current lights in its place.")
        }
    }

    private func load(_ profile: ProfileSummary) {
        Task {
            let outcome = await model.profiles.load(profile.name)
            loadNote = outcome.notOnText.isEmpty ? nil : outcome.notOnText
        }
    }

    /// Returns nil when done, or a message to show in the sheet.
    private func finish(_ edit: ProfileEdit, name: String) async -> String? {
        switch edit {
        case .save:
            switch await model.profiles.save(displayName: name) {
            case .saved: return nil
            case .exists(let existing):
                let title = model.profiles.profiles.first { $0.name == existing }?.title ?? name
                replacing = PendingSave(title: title)
                return nil
            case .failed: return model.profiles.lastError?.message ?? "It couldn't be saved."
            }
        case .rename(let p):
            if let other = ProfileWords.sameName(name, in: model.profiles.profiles, except: p.name) {
                return "“\(model.profiles.profiles.first { $0.name == other }?.title ?? name)” is taken. Choose another name."
            }
            return await model.profiles.rename(p.name, to: name) ? nil : (model.profiles.lastError?.message ?? "It couldn't be renamed.")
        }
    }
}

/// A save waiting for "Replace".
private struct PendingSave: Identifiable {
    var title: String
    var id: String { title }
}

/// What the name sheet does.
enum ProfileEdit: Identifiable {
    case save
    case rename(ProfileSummary)

    var id: String {
        switch self {
        case .save: "save"
        case .rename(let p): "rename:\(p.name)"
        }
    }
}

/// One profile: its icon, name and colours, a check mark when it is on; click loads it.
private struct ProfileRow: View {
    var profile: ProfileSummary
    var index: Int
    var count: Int
    var load: () -> Void
    var rename: () -> Void
    var delete: () -> Void
    @Environment(AppModel.self) private var model

    var body: some View {
        let store = model.profiles
        let active = store.isActive(profile.name)
        HStack(spacing: 10) {
            Button(action: load) {
                HStack(spacing: 10) {
                    SettingsIcon(symbol: ProfileWords.symbol(profile.icon), tint: .purple, size: 24)
                    RowLabel(title: profile.title, caption: active ? "On now" : caption)
                    Spacer(minLength: 8)
                    if store.loading == profile.name {
                        ProgressView().controlSize(.small)
                    }
                    ColourDots(colours: store.previewColors(profile, max: 6))
                    Image(systemName: "checkmark")
                        .fontWeight(.semibold)
                        .foregroundStyle(Color.accentColor)
                        .opacity(active ? 1 : 0)
                        .frame(width: 16)
                        .accessibilityHidden(true)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(profile.title)
            .accessibilityValue(active ? "On now" : "")
            .accessibilityHint("Switches the lights to this profile")
            .accessibilityAddTraits(active ? .isSelected : [])

            Menu {
                menuItems
            } label: {
                Image(systemName: "ellipsis.circle")
            }
            .menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .fixedSize()
            .accessibilityLabel("More for \(profile.title)")
        }
        .contextMenu { menuItems }
    }

    @ViewBuilder private var menuItems: some View {
        Button("Switch To This Profile", action: load)
        Divider()
        Button("Rename…", action: rename)
        Button("Move Up") { Task { await model.profiles.move(profile.name, by: -1) } }
            .disabled(index == 0)
        Button("Move Down") { Task { await model.profiles.move(profile.name, by: 1) } }
            .disabled(index >= count - 1)
        Divider()
        Button("Delete…", role: .destructive, action: delete)
    }

    private var caption: String? {
        if profile.preview?.lightsOn == false { return "Lights off" }
        if let look = profile.preview?.look { return LookWords.describe(look.source, effects: model.effects.effects) }
        return nil
    }
}

/// The sheet that asks for a profile's name (save and rename).
private struct ProfileNameSheet: View {
    var edit: ProfileEdit
    var commit: (String) async -> String?
    @Environment(\.dismiss) private var dismiss
    @State private var name = ""
    @State private var message: String?
    @State private var working = false

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(isSave ? "Save Current Lights" : "Rename Profile")
                .font(.headline)
            Text(isSave ? "Keeps how every light looks now, to switch back to later." : "Choose a new name. The lights don't change.")
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            TextField("Name", text: $name, prompt: Text("Movie night"))
                .textFieldStyle(.roundedBorder)
                .onSubmit(submit)
                .accessibilityLabel("Profile name")
            if let message {
                Text(message).foregroundStyle(.red).font(.callout)
            }
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Button(isSave ? "Save" : "Rename", action: submit)
                    .keyboardShortcut(.defaultAction)
                    .disabled(ProfileWords.checkDisplayName(name) == nil || working)
            }
        }
        .padding(20)
        .frame(width: 360)
        .onAppear {
            if case .rename(let p) = edit { name = p.title }
        }
    }

    private var isSave: Bool {
        if case .save = edit { return true }
        return false
    }

    private func submit() {
        guard ProfileWords.checkDisplayName(name) != nil, !working else { return }
        working = true
        Task {
            message = await commit(name)
            working = false
            if message == nil { dismiss() }
        }
    }
}

/// The ready-made profiles: add one and it shows in the list; the lights do not change until it is loaded.
struct ReadyMadePage: View {
    @Environment(AppModel.self) private var model
    @State private var adding: String?

    var body: some View {
        let store = model.profiles
        Form {
            Section {
                ForEach(store.readyMade) { r in
                    let added = store.profiles.contains { $0.name == r.name }
                    HStack(spacing: 10) {
                        SettingsIcon(symbol: ProfileWords.symbol(r.icon), tint: .purple, size: 24)
                        RowLabel(title: r.displayName, caption: r.description)
                        Spacer(minLength: 8)
                        if added {
                            Label("Added", systemImage: "checkmark")
                                .labelStyle(.titleAndIcon)
                                .foregroundStyle(.secondary)
                        } else {
                            Button("Add") {
                                adding = r.name
                                Task {
                                    await store.addReadyMade([r.name])
                                    adding = nil
                                }
                            }
                            .disabled(adding != nil)
                            .accessibilityLabel("Add \(r.displayName)")
                        }
                    }
                    .accessibilityElement(children: .contain)
                }
            } footer: {
                HStack(alignment: .top) {
                    FooterText("Adding a profile doesn't change your lights. Switch to it on the Profiles page.")
                    if store.readyMadeNotAdded.count > 1 {
                        Button("Add All") {
                            Task { await store.addReadyMade(store.readyMadeNotAdded.map(\.name)) }
                        }
                    }
                }
            }
        }
        .formStyle(.grouped)
        .navigationTitle("Ready-made Profiles")
    }
}
