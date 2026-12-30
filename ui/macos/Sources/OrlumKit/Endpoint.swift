// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation

/// Where the daemon's socket is (design D3).
///
/// `~/Library/Application Support/Orlum/orlum.sock`, or `orlum-<instance>.sock` for a test instance
/// (`ORLUM_INSTANCE`). The path does not follow `ORLUM_HOME`.
public struct Endpoint: Sendable, Equatable, CustomStringConvertible {
    /// The environment variable that selects a test instance.
    public static let instanceEnv = "ORLUM_INSTANCE"
    /// The longest socket path `sockaddr_un.sun_path` holds, without its terminating zero.
    public static let maxPathLength = 103

    /// The socket path.
    public let path: String
    /// The test instance, or nil for the normal daemon.
    public let instance: String?

    /// An endpoint at an explicit path (tests).
    public init(path: String, instance: String? = nil) {
        self.path = path
        self.instance = instance
    }

    /// The endpoint for `instance` under `home` (the user's real home folder by default).
    public static func forInstance(_ instance: String?, home: String = Endpoint.realHomeDirectory()) throws -> Endpoint {
        if let instance { try validateInstance(instance) }
        let file = instance.map { "orlum-\($0).sock" } ?? "orlum.sock"
        let path = (home as NSString).appendingPathComponent("Library/Application Support/Orlum/\(file)")
        return Endpoint(path: path, instance: instance)
    }

    /// The endpoint chosen by `ORLUM_INSTANCE` in `environment` (empty means none).
    public static func fromEnvironment(_ environment: [String: String] = ProcessInfo.processInfo.environment,
                                       home: String = Endpoint.realHomeDirectory()) throws -> Endpoint {
        let raw = environment[instanceEnv].flatMap { $0.isEmpty ? nil : $0 }
        return try forInstance(raw, home: home)
    }

    /// Checks an instance name: 1 to 32 characters of `a-z`, `0-9` and `-`.
    public static func validateInstance(_ instance: String) throws {
        let ok = (1...32).contains(instance.utf8.count)
            && instance.utf8.allSatisfy { (0x61...0x7a).contains($0) || (0x30...0x39).contains($0) || $0 == 0x2d }
        guard ok else {
            throw OrlumError(code: .usage, message: "invalid instance name '\(instance)'",
                             hint: "Use 1 to 32 characters of a-z, 0-9 and '-'.")
        }
    }

    /// The home folder of the user running the app, from the user database (not `$HOME`).
    public static func realHomeDirectory() -> String {
        if let pw = getpwuid(getuid()), let dir = pw.pointee.pw_dir {
            return String(cString: dir)
        }
        return NSHomeDirectory()
    }

    public var description: String { path }
}
