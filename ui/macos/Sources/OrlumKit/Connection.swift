// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import os

/// Where the app stands with the daemon.
public enum ConnectionState: Sendable, Equatable {
    /// Not started, or stopped.
    case idle
    /// Trying to connect.
    case connecting
    /// Connected and subscribed; the `daemon.hello` result.
    case connected(HelloResult)
    /// No daemon, or it failed; the app keeps retrying with backoff.
    case unavailable(OrlumError)
    /// The socket is served by another user (`permission_denied` / `untrusted_server`); nothing was sent.
    case untrusted(OrlumError)

    /// True while connected.
    public var isConnected: Bool {
        if case .connected = self { return true }
        return false
    }

    /// The hello result while connected.
    public var hello: HelloResult? {
        if case .connected(let h) = self { return h }
        return nil
    }

    /// The last error, when there is one.
    public var error: OrlumError? {
        switch self {
        case .unavailable(let e), .untrusted(let e): e
        default: nil
        }
    }
}

/// Something that happened on a ``OrlumBackend``.
public enum ConnectionEvent: Sendable, Equatable {
    case state(ConnectionState)
    case notification(OrlumNotification)
}

/// A daemon the app can use: the calls of ``OrlumAPI`` plus a connection life cycle and its events.
///
/// ``Connection`` is the real one; the app core ships an in-memory fake for previews and tests.
public protocol OrlumBackend: OrlumAPI {
    /// A new stream of events. It starts with the current state, then every change and every notification.
    func events() -> AsyncStream<ConnectionEvent>
    /// Starts connecting (and reconnecting).
    func start() async
    /// Stops and disconnects.
    func stop() async
    /// Retries at once instead of waiting for the backoff.
    func retryNow() async
    /// Asks for volatile readings (battery, sensors) in `property.changed`, which the daemon polls only while
    /// someone asks for them.
    func setWantsVolatileReadings(_ on: Bool) async
}

/// Fans events out to any number of `AsyncStream`s and remembers the last state for new ones.
public final class EventBroadcaster: Sendable {
    private struct Box: Sendable {
        var continuations: [UUID: AsyncStream<ConnectionEvent>.Continuation] = [:]
        var lastState: ConnectionState = .idle
    }

    private let box = OSAllocatedUnfairLock(initialState: Box())

    /// Creates a broadcaster in state ``ConnectionState/idle``.
    public init() {}

    /// A new subscriber stream, starting with the last state.
    public func stream() -> AsyncStream<ConnectionEvent> {
        let (stream, continuation) = AsyncStream.makeStream(of: ConnectionEvent.self, bufferingPolicy: .bufferingNewest(4096))
        let id = UUID()
        let state = box.withLock { box -> ConnectionState in
            box.continuations[id] = continuation
            return box.lastState
        }
        continuation.yield(.state(state))
        continuation.onTermination = { [weak self] _ in
            self?.box.withLock { _ = $0.continuations.removeValue(forKey: id) }
        }
        return stream
    }

    /// The last state sent.
    public var lastState: ConnectionState { box.withLock { $0.lastState } }

    /// Sends `event` to every subscriber.
    public func send(_ event: ConnectionEvent) {
        let targets = box.withLock { box -> [AsyncStream<ConnectionEvent>.Continuation] in
            if case .state(let s) = event { box.lastState = s }
            return Array(box.continuations.values)
        }
        for c in targets { c.yield(event) }
    }
}

/// Retry timing: starts at `initial`, doubles up to `maximum`, back to `initial` after a success.
public struct Backoff: Sendable, Equatable {
    public var initial: Duration
    public var maximum: Duration

    /// 0.5 s doubling to 10 s.
    public init(initial: Duration = .milliseconds(500), maximum: Duration = .seconds(10)) {
        self.initial = initial
        self.maximum = maximum
    }

    /// The delay after `current`.
    public func next(after current: Duration) -> Duration { min(current * 2, maximum) }
}

/// The app's connection to the daemon: connects, says hello, subscribes, and reconnects with backoff when the
/// daemon goes away (design D17). Its ``OrlumAPI`` calls go to the current connection and fail with
/// `daemon_unavailable` while there is none.
public actor Connection: OrlumBackend {
    /// The socket in use.
    public nonisolated let endpoint: Endpoint
    private let options: ClientOptions
    private let backoff: Backoff
    private let broadcaster = EventBroadcaster()
    private var client: OrlumClient?
    private var loop: Task<Void, Never>?
    private var forward: Task<Void, Never>?
    private var stopped = true
    private var waker: CheckedContinuation<Void, Never>?
    private var sleeper: Task<Void, Never>?
    private var wantsVolatile = false

    /// A connection to `endpoint` (by default the one chosen by `ORLUM_INSTANCE`).
    public init(endpoint: Endpoint, options: ClientOptions = ClientOptions(), backoff: Backoff = Backoff()) {
        self.endpoint = endpoint
        self.options = options
        self.backoff = backoff
    }

    /// A connection to the endpoint `ORLUM_INSTANCE` selects. Throws `usage` for an invalid instance name.
    public init(options: ClientOptions = ClientOptions(), backoff: Backoff = Backoff()) throws {
        self.init(endpoint: try Endpoint.fromEnvironment(), options: options, backoff: backoff)
    }

    /// The current state.
    public nonisolated var state: ConnectionState { broadcaster.lastState }

    public nonisolated func events() -> AsyncStream<ConnectionEvent> { broadcaster.stream() }

    /// True when the connected daemon advertised `capability`.
    public nonisolated func has(_ capability: String) -> Bool { state.hello?.has(capability) ?? false }

    public func start() {
        guard loop == nil else { return }
        stopped = false
        loop = Task { await self.run() }
    }

    public func stop() async {
        stopped = true
        wake()
        await client?.close()
        let loop = self.loop
        self.loop = nil
        await loop?.value
        forward?.cancel()
        forward = nil
        client = nil
        broadcaster.send(.state(.idle))
    }

    public func retryNow() { wake() }

    public func setWantsVolatileReadings(_ on: Bool) async {
        guard on != wantsVolatile else { return }
        wantsVolatile = on
        if let client { _ = try? await client.subscribe(events: subscription) }
    }

    private var subscription: [String]? { wantsVolatile ? OrlumNotification.allNames : nil }

    private func run() async {
        var delay = backoff.initial
        while !stopped {
            broadcaster.send(.state(.connecting))
            do {
                let client = try await OrlumClient.connect(to: endpoint, options: options)
                if stopped {
                    await client.close()
                    break
                }
                do {
                    _ = try await client.subscribe(events: subscription)
                } catch {
                    await client.close()
                    throw error
                }
                self.client = client
                delay = backoff.initial
                broadcaster.send(.state(.connected(await client.hello)))
                let broadcaster = self.broadcaster
                forward = Task {
                    for await n in client.notifications { broadcaster.send(.notification(n)) }
                }
                let why = await client.waitUntilClosed()
                await forward?.value
                forward = nil
                self.client = nil
                if stopped { break }
                broadcaster.send(.state(.unavailable(why)))
                // A daemon that restarts needs a moment to bind its socket again.
                await pause(backoff.initial)
            } catch let error as OrlumError {
                if stopped { break }
                broadcaster.send(.state(error.isUntrustedServer ? .untrusted(error) : .unavailable(error)))
                await pause(delay)
                delay = backoff.next(after: delay)
            } catch {
                if stopped { break }
                broadcaster.send(.state(.unavailable(.unavailable("\(error)"))))
                await pause(delay)
                delay = backoff.next(after: delay)
            }
        }
    }

    private func pause(_ duration: Duration) async {
        guard !stopped else { return }
        await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
            waker = continuation
            sleeper = Task { [weak self] in
                try? await Task.sleep(for: duration)
                await self?.wake()
            }
        }
    }

    private func wake() {
        sleeper?.cancel()
        sleeper = nil
        waker?.resume()
        waker = nil
    }

    /// The current client (tests).
    var currentForTest: OrlumClient? { client }

    private func current() throws -> OrlumClient {
        guard let client else {
            throw OrlumError.unavailable("not connected to Orlum", hint: "Wait for the connection to come back.")
        }
        return client
    }

    // MARK: OrlumAPI, forwarded to the current connection

    public func status() async throws -> DaemonStatus { try await current().status() }
    public func listDevices(selector: String?) async throws -> [DeviceSummary] { try await current().listDevices(selector: selector) }
    public func device(id: String) async throws -> DeviceDetail { try await current().device(id: id) }
    public func rescan() async throws -> RescanResult { try await current().rescan() }
    public func state(selector: String?) async throws -> StateSnapshot { try await current().state(selector: selector) }
    public func setColor(selector: String, color: String, brightness: Double?, wait: Bool?) async throws -> MutationResult {
        try await current().setColor(selector: selector, color: color, brightness: brightness, wait: wait)
    }
    public func setMode(selector: String, modeName: String, params: ModeSettings?, brightness: Double?, wait: Bool?) async throws -> MutationResult {
        try await current().setMode(selector: selector, modeName: modeName, params: params, brightness: brightness, wait: wait)
    }
    public func setEffect(selector: String, effectId: String, params: [String: ParamValue]?, brightness: Double?, wait: Bool?) async throws -> MutationResult {
        try await current().setEffect(selector: selector, effectId: effectId, params: params, brightness: brightness, wait: wait)
    }
    public func off(selector: String, wait: Bool?) async throws -> MutationResult { try await current().off(selector: selector, wait: wait) }
    public func effects() async throws -> [EffectInfo] { try await current().effects() }
    public func profiles() async throws -> [ProfileSummary] { try await current().profiles() }
    public func loadProfile(name: String, wait: Bool?) async throws -> MutationResult { try await current().loadProfile(name: name, wait: wait) }
    public func saveProfile(name: String, overwrite: Bool, selector: String?, displayName: String?, icon: String?, order: Int?) async throws -> ProfileSaveResult {
        try await current().saveProfile(name: name, overwrite: overwrite, selector: selector, displayName: displayName, icon: icon, order: order)
    }
    public func deleteProfile(name: String) async throws { try await current().deleteProfile(name: name) }
    public func setProfileMeta(name: String, displayName: MetaField<String>, icon: MetaField<String>, order: MetaField<Int>) async throws -> ProfileSummary {
        try await current().setProfileMeta(name: name, displayName: displayName, icon: icon, order: order)
    }
    public func readyMadeProfiles() async throws -> [ReadyMadeProfile] { try await current().readyMadeProfiles() }
    public func addProfiles(names: [String], overwrite: Bool) async throws -> ProfileAddResult {
        try await current().addProfiles(names: names, overwrite: overwrite)
    }
    public func subscribe(events: [String]?) async throws -> SubscribeResult { try await current().subscribe(events: events) }
    public func properties(selector: String?, ids: [String]?) async throws -> [DeviceProperties] {
        try await current().properties(selector: selector, ids: ids)
    }
    public func setProperties(selector: String, values: [String: ParamValue]) async throws -> MutationResult {
        try await current().setProperties(selector: selector, values: values)
    }
    public func conflicts() async throws -> ConflictsResult { try await current().conflicts() }
}
