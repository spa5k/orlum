// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Observation
import OrlumKit

/// The root of the app's state: the connection, the stores the views bind to, navigation and search.
///
/// Create the real one with ``live()``, a preview one with ``preview(connected:)``; call ``start()`` once (for
/// example from the App's `init` or a `.task`). Views read the stores and call their methods; they never talk to the
/// daemon directly.
@MainActor
@Observable
public final class AppModel {
    /// The daemon (``Connection`` or ``FakeOrlumBackend``).
    @ObservationIgnored public let backend: any OrlumBackend
    /// Runs `orlumd install|start|stop`; nil in previews.
    @ObservationIgnored public let service: ServiceControl?
    /// The socket path or a description, for Details.
    @ObservationIgnored public let endpointDescription: String
    /// The test instance, if any.
    @ObservationIgnored public let instance: String?

    public let settings: AppSettings
    public let devices: DeviceStore
    public let lighting: LightingController
    public let effects: EffectCatalog
    public let profiles: ProfileStore
    public let properties: PropertyStore
    public let diagnostics: DiagnosticsStore
    public let navigation: NavigationModel

    /// The connection state.
    public private(set) var connection: ConnectionState = .idle
    /// True while "Turn On Orlum" / "Turn Off Orlum" runs.
    public private(set) var isChangingService = false
    /// The last error of "Turn On Orlum" / "Turn Off Orlum".
    public private(set) var serviceError: OrlumError?
    /// Whether the launchd agent is installed (refreshed on every state change).
    public private(set) var agentInstalled = false
    /// The text in the sidebar's search field.
    public var searchText = ""
    /// True once everything was loaded after the last connect.
    public private(set) var isLoaded = false

    @ObservationIgnored private var eventsTask: Task<Void, Never>?
    @ObservationIgnored private var stateRefresh: Task<Void, Never>?
    @ObservationIgnored private var started = false

    /// Creates a model over `backend`.
    public init(backend: any OrlumBackend, service: ServiceControl?, settings: AppSettings, endpointDescription: String,
                instance: String? = nil, throttleInterval: Duration = .milliseconds(30)) {
        self.backend = backend
        self.service = service
        self.settings = settings
        self.endpointDescription = endpointDescription
        self.instance = instance
        let devices = DeviceStore(api: backend)
        self.devices = devices
        lighting = LightingController(api: backend, devices: devices, settings: settings, throttleInterval: throttleInterval)
        effects = EffectCatalog(api: backend)
        properties = PropertyStore(api: backend, devices: devices, throttleInterval: throttleInterval)
        diagnostics = DiagnosticsStore(api: backend, devices: devices)
        navigation = NavigationModel()
        let capabilities = CapabilityBox()
        profiles = ProfileStore(api: backend, devices: devices, capabilities: { capabilities.value })
        capabilityBox = capabilities
        agentInstalled = service?.isAgentInstalled ?? false
    }

    @ObservationIgnored private let capabilityBox: CapabilityBox

    /// The app connected to the real daemon (the socket `ORLUM_INSTANCE` selects) with `orlumd` found as
    /// ``ServiceControl/init(bundle:environment:home:)`` describes.
    public static func live(settings: AppSettings = AppSettings()) -> AppModel {
        let endpoint: Endpoint
        do {
            endpoint = try Endpoint.fromEnvironment()
        } catch {
            endpoint = (try? Endpoint.forInstance(nil)) ?? Endpoint(path: "")
        }
        let connection = Connection(endpoint: endpoint)
        return AppModel(backend: connection, service: ServiceControl(), settings: settings, endpointDescription: endpoint.path,
                        instance: endpoint.instance)
    }

    /// An app over the in-memory fake with sample devices, for previews and tests. Call ``start()`` (or await
    /// ``startAndLoad()``) before showing it.
    public static func preview(connected: Bool = true) -> AppModel {
        AppModel(backend: FakeOrlumBackend(connected: connected), service: nil, settings: .inMemory(),
                 endpointDescription: "Preview (no daemon)")
    }

    // MARK: Life cycle

    /// Starts listening and connecting. Safe to call more than once.
    public func start() {
        guard !started else { return }
        started = true
        let stream = backend.events()
        eventsTask = Task { [weak self] in
            for await event in stream {
                guard let self else { return }
                await self.handle(event)
            }
        }
        Task { await backend.start() }
    }

    /// Starts and waits until the first load finished (previews and tests).
    public func startAndLoad() async {
        start()
        for _ in 0..<300 where !(isLoaded || connection.error != nil) {
            try? await Task.sleep(for: .milliseconds(10))
        }
    }

    /// Stops and disconnects.
    public func stop() async {
        eventsTask?.cancel()
        eventsTask = nil
        started = false
        await backend.stop()
    }

    /// Retries the connection now.
    public func retryNow() {
        Task { await backend.retryNow() }
    }

    /// Reloads everything from the daemon.
    public func reloadAll() async {
        await devices.reload()
        async let e: Void = effects.reload()
        async let p: Void = profiles.reload()
        async let q: Void = properties.loadAll()
        _ = await (e, p, q)
        isLoaded = true
        navigation.reconcile(deviceIds: Set(devices.devices.map(\.id)), hasLights: devices.hasLights)
    }

    /// Asks the daemon for live readings (battery, sensors) while a page that shows them is open; the daemon polls
    /// them only while someone asks. Call with true on appear and false on disappear.
    public func setWatchingReadings(_ on: Bool) {
        Task { await backend.setWantsVolatileReadings(on) }
    }

    // MARK: State

    /// True while connected.
    public var isConnected: Bool { connection.isConnected }

    /// The daemon's `hello`, while connected.
    public var hello: HelloResult? { connection.hello }

    /// True when the connected daemon advertised `capability`.
    public func has(_ capability: String) -> Bool { hello?.has(capability) ?? false }

    /// What is wrong while not connected, in words; nil when connected.
    public var problem: ServiceProblem? {
        ServiceProblem.describe(connection, agentInstalled: agentInstalled, instance: instance)
    }

    /// The technical details of the problem.
    public var problemDetails: String { ServiceProblem.details(connection.error, socket: endpointDescription) }

    /// The sidebar.
    public var sidebar: [SidebarSection] {
        let all = NavigationModel.sidebar(devices: devices.devices, connected: isConnected)
        let q = searchText.trimmingCharacters(in: .whitespaces)
        guard !q.isEmpty else { return all }
        let hits = Set(SearchIndex.destinations(searchIndex, q))
        return all.compactMap { s in
            let items = s.items.filter { hits.contains($0.destination) }
            return items.isEmpty ? nil : SidebarSection(id: s.id, title: s.title, items: items)
        }
    }

    /// The search index over pages, settings, devices, effects and profiles.
    public var searchIndex: [SearchItem] {
        SearchIndex.build(devices: devices.devices, effects: effects.effects, profiles: profiles.profiles,
                          propertiesSupported: has(Capability.properties) || hello == nil)
    }

    /// The results for ``searchText``.
    public var searchResults: [SearchItem] { SearchIndex.query(searchIndex, searchText) }

    /// Opens a search result.
    public func open(_ result: SearchItem) {
        navigation.select(result.destination, section: result.section)
    }

    /// The "N devices · everything is working" line.
    public var statusLine: String {
        var attention = devices.needsAttention.count
        attention += lowBatteryItems.count
        return OverviewWords.statusLine(devices: devices.devices.count, needsAttention: attention)
    }

    /// Everything on Overview's "Needs attention" list.
    public var attentionItems: [AttentionItem] {
        var items = devices.needsAttention + lowBatteryItems
        if let c = OverviewWords.conflictItem(apps: diagnostics.conflictingApps) { items.append(c) }
        return items
    }

    private var lowBatteryItems: [AttentionItem] {
        devices.devices.compactMap { d in
            guard case .number(let level)? = properties.values[d.id]?["battery.level"] else { return nil }
            let charging = properties.values[d.id]?["battery.charging"]?.bool
            return OverviewWords.isLowBattery(level: level, charging: charging)
                ? OverviewWords.lowBatteryItem(name: d.name, level: level, deviceId: d.id) : nil
        }
    }

    // MARK: Service (D17)

    /// "Turn On Orlum": `orlumd install`, or `orlumd start` when the agent exists; then retries at once.
    public func turnOnOrlum() async {
        guard let service else { return }
        isChangingService = true
        defer { isChangingService = false }
        do {
            let r = try await service.turnOn()
            serviceError = r.error
        } catch {
            serviceError = (error as? OrlumError) ?? .internalError("\(error)")
        }
        agentInstalled = service.isAgentInstalled
        await backend.retryNow()
    }

    /// "Restart Orlum": `orlumd install --force`.
    public func restartOrlum() async {
        guard let service else { return }
        isChangingService = true
        defer { isChangingService = false }
        do {
            serviceError = try await service.install(force: true).error
        } catch {
            serviceError = (error as? OrlumError) ?? .internalError("\(error)")
        }
        agentInstalled = service.isAgentInstalled
        await backend.retryNow()
    }

    /// "Turn Off Orlum": `orlumd stop`.
    public func turnOffOrlum() async {
        guard let service else { return }
        isChangingService = true
        defer { isChangingService = false }
        do {
            serviceError = try await service.stop().error
        } catch {
            serviceError = (error as? OrlumError) ?? .internalError("\(error)")
        }
    }

    /// Runs the button of ``problem``.
    public func performProblemAction() async {
        switch problem?.action {
        case .turnOn?: await turnOnOrlum()
        case .restart?: await restartOrlum()
        default: retryNow()
        }
    }

    // MARK: Events

    private func handle(_ event: ConnectionEvent) async {
        switch event {
        case .state(let state):
            let wasConnected = connection.isConnected
            connection = state
            capabilityBox.value = Set(state.hello?.capabilities ?? [])
            agentInstalled = service?.isAgentInstalled ?? agentInstalled
            if !state.isConnected && wasConnected { isLoaded = false }
            if state.isConnected && !wasConnected {
                serviceError = nil
                await reloadAll()
            }
        case .notification(let n):
            devices.apply(n)
            properties.apply(n)
            switch n {
            case .deviceAdded, .deviceRemoved, .deviceChanged:
                navigation.reconcile(deviceIds: Set(devices.devices.map(\.id)), hasLights: devices.hasLights)
            case .profileChanged:
                await profiles.apply(n)
            case .stateChanged:
                scheduleStateRefresh()
            default:
                break
            }
        }
    }

    /// A change by another client clears the daemon's `active_profile`; read it again, once per burst.
    private func scheduleStateRefresh() {
        guard devices.activeProfile != nil, stateRefresh == nil else { return }
        stateRefresh = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(300))
            await self?.devices.reloadState()
            self?.stateRefresh = nil
        }
    }
}

/// The daemon's capabilities, readable from the profile store's closure.
@MainActor
final class CapabilityBox {
    var value: Set<String> = []
}
