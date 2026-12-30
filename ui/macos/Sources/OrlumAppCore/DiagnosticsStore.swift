// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Observation
import OrlumKit

/// One "who changed my lights" line.
public struct ChangeLine: Sendable, Equatable, Identifiable {
    public var deviceName: String
    /// "claude-code (AI tool)".
    public var who: String
    /// "Set a colour".
    public var what: String
    public var at: Date?

    public var id: String { "\(deviceName)|\(who)|\(what)|\(at?.timeIntervalSince1970 ?? 0)" }

    public init(deviceName: String, who: String, what: String, at: Date?) {
        self.deviceName = deviceName
        self.who = who
        self.what = what
        self.at = at
    }
}

/// `daemon.status` and `diagnostics.conflicts`, refreshed while the page is visible.
@MainActor
@Observable
public final class DiagnosticsStore {
    @ObservationIgnored private let api: any OrlumAPI
    @ObservationIgnored private let devices: DeviceStore
    @ObservationIgnored private var refresher: Task<Void, Never>?

    /// The last `daemon.status`.
    public private(set) var status: DaemonStatus?
    /// The last `diagnostics.conflicts`.
    public private(set) var conflicts: ConflictsResult?
    /// The last error.
    public private(set) var lastError: OrlumError?
    /// The sentence the last rescan came to.
    public private(set) var rescanMessage: String?
    /// True while a rescan runs.
    public private(set) var isRescanning = false

    /// Creates a store.
    public init(api: any OrlumAPI, devices: DeviceStore) {
        self.api = api
        self.devices = devices
    }

    /// Daemon warnings.
    public var warnings: [DaemonWarning] { status?.warnings ?? [] }

    /// The names of other lighting apps that are running.
    public var conflictingApps: [String] {
        guard let c = conflicts else { return [] }
        let names = c.software.map(\.name) + c.conflicts.map(\.name)
        var unique: [String] = []
        for n in names where !unique.contains(n) { unique.append(n) }
        return unique
    }

    /// The last changes with names and words, newest first.
    public var changes: [ChangeLine] {
        (status?.lastChanges ?? []).map { c in
            ChangeLine(deviceName: devices.device(id: c.deviceId)?.name ?? c.deviceId,
                       who: DiagnosticsWords.attribution(c.client), what: DiagnosticsWords.method(c.method),
                       at: DiagnosticsWords.date(c.at))
        }.sorted { ($0.at ?? .distantPast) > ($1.at ?? .distantPast) }
    }

    /// "Running, version 0.1.0 · 1 warning".
    public func summary(connected: Bool) -> String {
        DiagnosticsWords.summary(connected: connected && status != nil, version: status?.daemonVersion, warnings: warnings.count)
    }

    /// Loads both once.
    public func refresh() async {
        do {
            status = try await api.status()
            lastError = nil
        } catch {
            lastError = (error as? OrlumError) ?? .internalError("\(error)")
        }
        conflicts = try? await api.conflicts()
    }

    /// Refreshes every `interval` until ``stopRefreshing()`` (call from the page's `onAppear`/`onDisappear`).
    public func startRefreshing(every interval: Duration = .seconds(5)) {
        refresher?.cancel()
        refresher = Task { [weak self] in
            while !Task.isCancelled {
                await self?.refresh()
                try? await Task.sleep(for: interval)
            }
        }
    }

    /// Stops the refresh loop.
    public func stopRefreshing() {
        refresher?.cancel()
        refresher = nil
    }

    /// `devices.rescan`, with its result in words in ``rescanMessage``.
    public func rescan() async {
        isRescanning = true
        defer { isRescanning = false }
        do {
            let r = try await api.rescan()
            await devices.reload()
            let needsHelp = devices.devices.filter { $0.status != .ok && !$0.isAsleep }.count
            rescanMessage = DeviceWords.rescanResult(added: r.added.count, opening: r.opening.count, removed: r.removed.count,
                                                     total: devices.devices.count, needsHelp: needsHelp)
            lastError = nil
        } catch {
            lastError = (error as? OrlumError) ?? .internalError("\(error)")
        }
    }
}
