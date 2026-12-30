// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation

/// A latest-wins throttle for drags (ported from `LatestWinsThrottle`): at most one send runs at a time, sends are at
/// least ``interval`` apart, values posted meanwhile replace each other, and the last value is always sent.
@MainActor
public final class LatestWinsThrottle {
    /// The least time between two sends.
    public let interval: Duration
    private let onError: @MainActor (any Error) -> Void
    private var latest: (@MainActor () async throws -> Void)?
    private var running = false
    private var lastSent: ContinuousClock.Instant?

    /// Creates a throttle. `onError` gets the errors of sends.
    public init(interval: Duration = .milliseconds(30), onError: @escaping @MainActor (any Error) -> Void = { _ in }) {
        self.interval = interval
        self.onError = onError
    }

    /// True while a send runs or a value waits.
    public var isActive: Bool { running || latest != nil }

    /// Queues `work` as the latest thing to send.
    public func post(_ work: @escaping @MainActor () async throws -> Void) {
        latest = work
        guard !running else { return }
        running = true
        Task { await pump() }
    }

    /// Drops a value that has not been sent yet.
    public func cancelPending() {
        latest = nil
    }

    /// Waits until nothing is pending or running (tests and shutdown).
    public func settle() async {
        while isActive { try? await Task.sleep(for: .milliseconds(5)) }
    }

    private func pump() async {
        defer { running = false }
        while latest != nil {
            if let lastSent {
                let wait = interval - (ContinuousClock.now - lastSent)
                if wait > .zero { try? await Task.sleep(for: wait) }
            }
            guard let work = latest else { break }
            latest = nil
            lastSent = .now
            do {
                try await work()
            } catch {
                onError(error)
            }
        }
    }
}

/// Throttles keyed by what they change ("color:all", "property:<device>/pointer.dpi"), created on first use.
@MainActor
public final class ThrottleGroup {
    private var throttles: [String: LatestWinsThrottle] = [:]
    private let interval: Duration
    private let onError: @MainActor (any Error) -> Void

    /// Creates a group whose throttles share `interval` and `onError`.
    public init(interval: Duration = .milliseconds(30), onError: @escaping @MainActor (any Error) -> Void = { _ in }) {
        self.interval = interval
        self.onError = onError
    }

    /// The throttle for `key`.
    public func throttle(_ key: String) -> LatestWinsThrottle {
        if let t = throttles[key] { return t }
        let t = LatestWinsThrottle(interval: interval, onError: onError)
        throttles[key] = t
        return t
    }

    /// Posts `work` on the throttle for `key`.
    public func post(_ key: String, _ work: @escaping @MainActor () async throws -> Void) {
        throttle(key).post(work)
    }

    /// True while any throttle is busy.
    public var isActive: Bool { throttles.values.contains { $0.isActive } }

    /// Waits until every throttle is idle.
    public func settle() async {
        for t in throttles.values { await t.settle() }
    }
}
