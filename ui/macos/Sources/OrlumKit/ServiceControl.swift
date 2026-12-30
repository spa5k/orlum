// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation

/// The outcome of one `orlumd` command.
public struct ServiceCommandResult: Sendable, Equatable {
    /// The arguments it ran with.
    public var arguments: [String]
    /// The exit code (`9` is `already_exists`, `3` is `not_found`).
    public var exitCode: Int32
    /// What it wrote to stderr, trimmed.
    public var stderr: String

    public init(arguments: [String], exitCode: Int32, stderr: String) {
        self.arguments = arguments
        self.exitCode = exitCode
        self.stderr = stderr
    }

    /// True for exit code 0.
    public var succeeded: Bool { exitCode == 0 }

    /// The error code the exit code stands for; nil on success.
    public var errorCode: ErrorCode? {
        switch exitCode {
        case 0: nil
        case 2: .invalidParams
        case 3: .notFound
        case 4: .daemonUnavailable
        case 5: .permissionDenied
        case 6: .deviceIO
        case 7: .ownershipConflict
        case 8: .unsupported
        case 9: .alreadyExists
        case 10: .rateLimited
        default: .internalError
        }
    }

    /// The command's error as an ``OrlumError``, or nil on success. A JSON error line on stderr is used when there is one.
    public var error: OrlumError? {
        guard let code = errorCode else { return nil }
        if let line = stderr.split(separator: "\n").last(where: { $0.hasPrefix("{") }),
           let json = try? JSONDecoder().decode(JSONValue.self, from: Data(line.utf8)),
           let error = json["error"], let message = error["message"]?.stringValue {
            return OrlumError(code: ErrorCode(wireName: error["code"]?.stringValue ?? code.wireName), message: message,
                              reason: error["reason"]?.stringValue, hint: error["hint"]?.stringValue)
        }
        // `orlumd` prints `error: <message>` and, when it has one, `hint: <hint>`.
        let lines = stderr.split(separator: "\n").map(String.init)
        func value(after prefix: String) -> String? {
            lines.last(where: { $0.hasPrefix(prefix) }).map { String($0.dropFirst(prefix.count)) }
        }
        if let message = value(after: "error: ") {
            return OrlumError(code: code, message: message, hint: value(after: "hint: "))
        }
        let text = stderr.isEmpty ? "orlumd \(arguments.joined(separator: " ")) failed with exit code \(exitCode)" : stderr
        return OrlumError(code: code, message: text)
    }
}

/// Runs the `orlumd` launchd-agent commands (design D2, D17): `install`, `install --force`, `start`, `stop`.
public struct ServiceControl: Sendable {
    /// The launchd label of the agent.
    public static let agentLabel = "io.github.spa5k.orlum.daemon"
    /// The environment variable that points at an `orlumd` to use.
    public static let daemonPathEnv = "ORLUM_DAEMON_PATH"

    /// The `orlumd` binary, or nil when none was found.
    public let daemonURL: URL?
    /// The home folder (for the LaunchAgents plist).
    public let home: String
    private let instance: String?

    /// Uses `daemonURL` as given (tests inject a fake script here).
    public init(daemonURL: URL?, home: String = Endpoint.realHomeDirectory(), instance: String? = nil) {
        self.daemonURL = daemonURL
        self.home = home
        self.instance = instance
    }

    /// Finds `orlumd`: inside the app bundle at `Contents/Helpers/orlumd`, else `ORLUM_DAEMON_PATH`, else next to the
    /// running executable, else on `PATH`.
    public init(bundle: Bundle = .main, environment: [String: String] = ProcessInfo.processInfo.environment,
                home: String = Endpoint.realHomeDirectory()) {
        self.init(daemonURL: Self.locateDaemon(bundle: bundle, environment: environment), home: home,
                  instance: environment[Endpoint.instanceEnv].flatMap { $0.isEmpty ? nil : $0 })
    }

    /// The search order of ``init(bundle:environment:home:)``.
    public static func locateDaemon(bundle: Bundle, environment: [String: String],
                                    fileManager: FileManager = .default) -> URL? {
        func executable(_ url: URL) -> URL? { fileManager.isExecutableFile(atPath: url.path) ? url : nil }
        let helper = bundle.bundleURL.appendingPathComponent("Contents/Helpers/orlumd")
        if let found = executable(helper) { return found }
        if let raw = environment[daemonPathEnv], !raw.isEmpty, let found = executable(URL(fileURLWithPath: raw)) {
            return found
        }
        let exe = bundle.executableURL ?? URL(fileURLWithPath: CommandLine.arguments.first ?? "")
        if let found = executable(exe.deletingLastPathComponent().appendingPathComponent("orlumd")) {
            return found
        }
        for dir in (environment["PATH"] ?? "").split(separator: ":") where !dir.isEmpty {
            if let found = executable(URL(fileURLWithPath: String(dir)).appendingPathComponent("orlumd")) { return found }
        }
        return nil
    }

    /// `~/Library/LaunchAgents/io.github.spa5k.orlum.daemon.plist`.
    public var agentPlistURL: URL {
        URL(fileURLWithPath: home).appendingPathComponent("Library/LaunchAgents/\(Self.agentLabel).plist")
    }

    /// True when the launchd agent's plist exists.
    public var isAgentInstalled: Bool { FileManager.default.fileExists(atPath: agentPlistURL.path) }

    /// `orlumd install`.
    public func install(force: Bool = false) async throws -> ServiceCommandResult {
        try await run(force ? ["install", "--force"] : ["install"])
    }

    /// `orlumd start`.
    public func start() async throws -> ServiceCommandResult { try await run(["start"]) }

    /// `orlumd stop`.
    public func stop() async throws -> ServiceCommandResult { try await run(["stop"]) }

    /// The `orlumd` the installed agent runs (`ProgramArguments[0]` of its plist), or nil when there is no agent.
    public var agentProgram: String? {
        guard let data = try? Data(contentsOf: agentPlistURL),
              let plist = try? PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any],
              let arguments = plist["ProgramArguments"] as? [String]
        else { return nil }
        return arguments.first
    }

    /// True when the agent exists but runs another `orlumd` than this app's, or one that is gone: the app was moved
    /// (for example into /Applications) after the agent was installed.
    public var agentPointsElsewhere: Bool {
        guard let daemonURL, let program = agentProgram else { return false }
        return URL(fileURLWithPath: program).standardizedFileURL.path != daemonURL.standardizedFileURL.path
    }

    /// "Turn On Orlum": `install`, and `start` when the agent exists already (exit code 9). An agent that points at
    /// another `orlumd` than this app's is written again (`install --force`), so a moved app keeps working.
    public func turnOn() async throws -> ServiceCommandResult {
        if agentPointsElsewhere { return try await install(force: true) }
        let installed = try await install()
        return installed.exitCode == 9 ? try await start() : installed
    }

    /// Runs `orlumd` with `arguments` and waits for it. Throws `not_found` when there is no `orlumd`.
    public func run(_ arguments: [String]) async throws -> ServiceCommandResult {
        guard let daemonURL else {
            throw OrlumError(code: .notFound, message: "orlumd was not found",
                             hint: "Reinstall Orlum, or set ORLUM_DAEMON_PATH to the orlumd binary.")
        }
        var environment = ProcessInfo.processInfo.environment
        if let instance { environment[Endpoint.instanceEnv] = instance }
        let env = environment
        return try await withCheckedThrowingContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                let process = Process()
                process.executableURL = daemonURL
                process.arguments = arguments
                process.environment = env
                let errPipe = Pipe()
                process.standardError = errPipe
                process.standardOutput = FileHandle.nullDevice
                process.standardInput = FileHandle.nullDevice
                do {
                    try process.run()
                } catch {
                    continuation.resume(throwing: OrlumError(code: .internalError,
                                                             message: "cannot run \(daemonURL.path): \(error.localizedDescription)"))
                    return
                }
                let data = errPipe.fileHandleForReading.readDataToEndOfFile()
                process.waitUntilExit()
                let text = String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
                continuation.resume(returning: ServiceCommandResult(arguments: arguments, exitCode: process.terminationStatus,
                                                                    stderr: text))
            }
        }
    }
}
