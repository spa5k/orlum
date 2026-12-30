// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation

/// Capability names from `daemon.hello`.
public enum Capability {
    public static let devices = "devices"
    public static let stateStatic = "state.static"
    public static let stateMode = "state.mode"
    public static let stateOff = "state.off"
    public static let stateEffect = "state.effect"
    public static let effects = "effects"
    public static let profiles = "profiles"
    public static let events = "events"
    public static let conflicts = "diagnostics.conflicts"
    public static let properties = "properties"
    /// Profile metadata (`profiles.set_meta`, display names and icons).
    public static let profileMeta = "scene_meta"
    public static let readyMadeProfiles = "ready_made_profiles"
    public static let zoneResize = "zone_resize"
    public static let hue = "hue"
}

/// Result of `daemon.hello`.
public struct HelloResult: Sendable, Hashable, Codable {
    public var `protocol`: Int
    public var daemonVersion: String
    public var capabilities: [String]

    public init(protocol: Int = 1, daemonVersion: String, capabilities: [String]) {
        self.protocol = `protocol`
        self.daemonVersion = daemonVersion
        self.capabilities = capabilities
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        `protocol` = try c.decodeIfPresent(Int.self, forKey: .protocol) ?? 1
        daemonVersion = try c.decodeIfPresent(String.self, forKey: .daemonVersion) ?? ""
        capabilities = try c.decodeIfPresent([String].self, forKey: .capabilities) ?? []
    }

    private enum CodingKeys: String, CodingKey {
        case `protocol`, capabilities
        case daemonVersion = "daemon_version"
    }

    /// True when the daemon advertised `capability`.
    public func has(_ capability: String) -> Bool { capabilities.contains(capability) }
}

/// Device counts in `daemon.status`.
public struct DeviceCounts: Sendable, Hashable, Codable {
    public var total: Int
    public var byStatus: [String: Int]

    public init(total: Int, byStatus: [String: Int] = [:]) {
        self.total = total
        self.byStatus = byStatus
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        total = try c.decodeIfPresent(Int.self, forKey: .total) ?? 0
        byStatus = try c.decodeIfPresent([String: Int].self, forKey: .byStatus) ?? [:]
    }

    private enum CodingKeys: String, CodingKey {
        case total
        case byStatus = "by_status"
    }
}

/// A client connected to the daemon.
public struct ConnectedClient: Sendable, Hashable, Codable {
    public var name: String
    public var kind: ClientKind
    /// RFC 3339.
    public var connectedAt: String

    public init(name: String, kind: ClientKind, connectedAt: String) {
        self.name = name
        self.kind = kind
        self.connectedAt = connectedAt
    }

    private enum CodingKeys: String, CodingKey {
        case name, kind
        case connectedAt = "connected_at"
    }
}

/// Who last changed a device.
public struct LastChange: Sendable, Hashable, Codable {
    public var deviceId: String
    /// `<kind>:<name>`, e.g. `mcp:claude-code`.
    public var client: String
    public var method: String
    /// RFC 3339.
    public var at: String

    public init(deviceId: String, client: String, method: String, at: String) {
        self.deviceId = deviceId
        self.client = client
        self.method = method
        self.at = at
    }

    private enum CodingKeys: String, CodingKey {
        case client, method, at
        case deviceId = "device_id"
    }
}

/// A non-fatal daemon warning.
public struct DaemonWarning: Sendable, Hashable, Codable {
    public var code: String
    public var message: String
    public var hint: String?

    public init(code: String, message: String, hint: String? = nil) {
        self.code = code
        self.message = message
        self.hint = hint
    }
}

/// Result of `daemon.status`.
public struct DaemonStatus: Sendable, Hashable, Codable {
    public var daemonVersion: String
    public var `protocol`: Int
    public var pid: Int
    /// `service`, `run` or `standalone`.
    public var mode: String
    public var startedAt: String
    public var uptimeSeconds: Int
    public var instance: String?
    public var dataDir: String
    public var logDir: String
    /// `running` or `complete`.
    public var scan: String
    public var devices: DeviceCounts
    public var clients: [ConnectedClient]
    public var lastChanges: [LastChange]
    public var warnings: [DaemonWarning]

    public init(daemonVersion: String, protocol: Int = 1, pid: Int, mode: String, startedAt: String, uptimeSeconds: Int,
                instance: String? = nil, dataDir: String, logDir: String, scan: String = "complete",
                devices: DeviceCounts, clients: [ConnectedClient] = [], lastChanges: [LastChange] = [],
                warnings: [DaemonWarning] = []) {
        self.daemonVersion = daemonVersion
        self.protocol = `protocol`
        self.pid = pid
        self.mode = mode
        self.startedAt = startedAt
        self.uptimeSeconds = uptimeSeconds
        self.instance = instance
        self.dataDir = dataDir
        self.logDir = logDir
        self.scan = scan
        self.devices = devices
        self.clients = clients
        self.lastChanges = lastChanges
        self.warnings = warnings
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        daemonVersion = try c.decodeIfPresent(String.self, forKey: .daemonVersion) ?? ""
        `protocol` = try c.decodeIfPresent(Int.self, forKey: .protocol) ?? 1
        pid = try c.decodeIfPresent(Int.self, forKey: .pid) ?? 0
        mode = try c.decodeIfPresent(String.self, forKey: .mode) ?? ""
        startedAt = try c.decodeIfPresent(String.self, forKey: .startedAt) ?? ""
        uptimeSeconds = try c.decodeIfPresent(Int.self, forKey: .uptimeSeconds) ?? 0
        instance = try c.decodeIfPresent(String.self, forKey: .instance)
        dataDir = try c.decodeIfPresent(String.self, forKey: .dataDir) ?? ""
        logDir = try c.decodeIfPresent(String.self, forKey: .logDir) ?? ""
        scan = try c.decodeIfPresent(String.self, forKey: .scan) ?? ""
        devices = try c.decodeIfPresent(DeviceCounts.self, forKey: .devices) ?? DeviceCounts(total: 0)
        clients = try c.decodeIfPresent([ConnectedClient].self, forKey: .clients) ?? []
        lastChanges = try c.decodeIfPresent([LastChange].self, forKey: .lastChanges) ?? []
        warnings = try c.decodeIfPresent([DaemonWarning].self, forKey: .warnings) ?? []
    }

    private enum CodingKeys: String, CodingKey {
        case `protocol`, pid, mode, instance, scan, devices, clients, warnings
        case daemonVersion = "daemon_version"
        case startedAt = "started_at"
        case uptimeSeconds = "uptime_s"
        case dataDir = "data_dir"
        case logDir = "log_dir"
        case lastChanges = "last_changes"
    }
}

/// A conflict entry of `diagnostics.conflicts`.
public struct ConflictEntry: Sendable, Hashable, Codable {
    public var kind: String
    public var name: String
    public var detail: String

    public init(kind: String, name: String, detail: String) {
        self.kind = kind
        self.name = name
        self.detail = detail
    }
}

/// Another lighting app that is running, in detail.
public struct SoftwareConflict: Sendable, Hashable, Codable {
    public var id: String
    public var name: String
    public var processes: [String]
    public var services: [String]
    public var affectedDevices: [String]
    public var hint: String?

    public init(id: String, name: String, processes: [String] = [], services: [String] = [],
                affectedDevices: [String] = [], hint: String? = nil) {
        self.id = id
        self.name = name
        self.processes = processes
        self.services = services
        self.affectedDevices = affectedDevices
        self.hint = hint
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? id
        processes = try c.decodeIfPresent([String].self, forKey: .processes) ?? []
        services = try c.decodeIfPresent([String].self, forKey: .services) ?? []
        affectedDevices = try c.decodeIfPresent([String].self, forKey: .affectedDevices) ?? []
        hint = try c.decodeIfPresent(String.self, forKey: .hint)
    }

    private enum CodingKeys: String, CodingKey {
        case id, name, processes, services, hint
        case affectedDevices = "affected_devices"
    }
}

/// Result of `diagnostics.conflicts`.
public struct ConflictsResult: Sendable, Hashable, Codable {
    public var conflicts: [ConflictEntry]
    public var checkedAt: String?
    public var software: [SoftwareConflict]
    public var hint: String?

    public init(conflicts: [ConflictEntry] = [], checkedAt: String? = nil, software: [SoftwareConflict] = [], hint: String? = nil) {
        self.conflicts = conflicts
        self.checkedAt = checkedAt
        self.software = software
        self.hint = hint
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        conflicts = try c.decodeIfPresent([ConflictEntry].self, forKey: .conflicts) ?? []
        checkedAt = try c.decodeIfPresent(String.self, forKey: .checkedAt)
        software = try c.decodeIfPresent([SoftwareConflict].self, forKey: .software) ?? []
        hint = try c.decodeIfPresent(String.self, forKey: .hint)
    }

    private enum CodingKeys: String, CodingKey {
        case conflicts, software, hint
        case checkedAt = "checked_at"
    }
}

/// Result of `events.subscribe`.
public struct SubscribeResult: Sendable, Hashable, Codable {
    public var subscribed: [String]

    public init(subscribed: [String]) {
        self.subscribed = subscribed
    }
}
