// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import OrlumAppCore
import OrlumKit
import SwiftUI

/// A page opened from a chevron row inside a page.
enum SubPage: Hashable {
    case aboutDevice(String)
    case readyMade
}

/// The sub-pages open in the detail column; back leaves a sub-page before it goes back in the sidebar history.
@MainActor
@Observable
final class DetailRouter {
    var path: [SubPage] = []

    func canGoBack(_ navigation: NavigationModel) -> Bool { !path.isEmpty || navigation.canGoBack }

    func goBack(_ navigation: NavigationModel) {
        if path.isEmpty { navigation.goBack() } else { path.removeLast() }
    }
}

/// The window: the sidebar with its search field, and the page (design D14).
struct RootView: View {
    static let minimumSize = CGSize(width: 720, height: 480)
    static let sidebarWidth: CGFloat = 220

    @Environment(AppModel.self) private var model
    @Environment(DetailRouter.self) private var router

    var body: some View {
        @Bindable var model = model
        NavigationSplitView {
            SidebarView()
                .toolbar(removing: .sidebarToggle)
                .navigationSplitViewColumnWidth(min: Self.sidebarWidth, ideal: Self.sidebarWidth, max: Self.sidebarWidth)
        } detail: {
            DetailColumn()
        }
        .searchable(text: $model.searchText, placement: .sidebar, prompt: "Search")
        .onChange(of: model.navigation.selection) { router.path = [] }
    }
}

/// The detail column: the selected page in a stack for its sub-pages, with the title and back and forward.
struct DetailColumn: View {
    @Environment(AppModel.self) private var model
    @Environment(DetailRouter.self) private var router

    var body: some View {
        @Bindable var router = router
        NavigationStack(path: $router.path) {
            PageView(destination: model.navigation.selection)
                .id(model.navigation.selection)
                .navigationDestination(for: SubPage.self) { sub in
                    Group {
                        switch sub {
                        case .aboutDevice(let id): AboutDevicePage(deviceId: id)
                        case .readyMade: ReadyMadePage()
                        }
                    }
                    .navigationBarBackButtonHidden(true)
                    .modifier(PageToolbar())
                }
                .modifier(PageToolbar())
        }
    }
}

/// Back and forward in the toolbar, as System Settings has them; back leaves a sub-page first.
struct PageToolbar: ViewModifier {
    @Environment(AppModel.self) private var model
    @Environment(DetailRouter.self) private var router

    func body(content: Content) -> some View {
        content.toolbar {
            ToolbarItemGroup(placement: .navigation) {
                Button {
                    router.goBack(model.navigation)
                } label: {
                    Label("Back", systemImage: "chevron.left")
                }
                .help("Back")
                .disabled(!router.canGoBack(model.navigation))
                Button {
                    model.navigation.goForward()
                } label: {
                    Label("Forward", systemImage: "chevron.right")
                }
                .help("Forward")
                .disabled(!router.path.isEmpty || !model.navigation.canGoForward)
            }
        }
    }
}

/// One page of the sidebar, or what is wrong when the page needs the daemon and it is not there.
struct PageView: View {
    var destination: Destination
    @Environment(AppModel.self) private var model

    var body: some View {
        Group {
            if model.problem != nil, destination.needsDaemon || destination == .overview {
                ProblemView()
            } else {
                switch destination {
                case .overview: OverviewPage()
                case .device(let id):
                    if model.devices.device(id: id) != nil {
                        DevicePage(deviceId: id)
                    } else {
                        ContentUnavailableView("Device not connected", systemImage: "questionmark.square.dashed",
                                               description: Text("This device isn't connected anymore."))
                    }
                case .lighting: LightingPage()
                case .profiles: ProfilesPage()
                case .general: GeneralPage()
                case .service: ServicePage()
                case .about: AboutPage()
                }
            }
        }
        .navigationTitle(NavigationModel.title(destination, devices: model.devices.devices))
    }
}

/// A grouped form that scrolls to the section search asked for (`NavigationModel.focusSection`).
struct SettingsForm<Content: View>: View {
    @Environment(AppModel.self) private var model
    @ViewBuilder var content: () -> Content

    var body: some View {
        ScrollViewReader { proxy in
            Form {
                content()
            }
            .formStyle(.grouped)
            .onAppear { scroll(proxy) }
            .onChange(of: model.navigation.focusSection) { scroll(proxy) }
        }
    }

    private func scroll(_ proxy: ScrollViewProxy) {
        guard let section = model.navigation.focusSection else { return }
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(150))
            withAnimation { proxy.scrollTo(section, anchor: .top) }
            model.navigation.focusSection = nil
        }
    }
}
