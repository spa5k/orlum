// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation

/// The shared error codes (`error.data.code` on the wire, the snake_case codes of `AGENTS.md`).
///
/// Unknown codes from a newer daemon are kept as ``unknown(_:)``.
public enum ErrorCode: Hashable, Sendable, Codable, CustomStringConvertible {
    case internalError
    case invalidParams
    case usage
    case notFound
    case daemonUnavailable
    case permissionDenied
    case deviceIO
    case ownershipConflict
    case unsupported
    case alreadyExists
    case rateLimited
    /// A code this app does not know.
    case unknown(String)

    /// Creates a code from its wire name.
    public init(wireName: String) {
        switch wireName {
        case "internal": self = .internalError
        case "invalid_params": self = .invalidParams
        case "usage": self = .usage
        case "not_found": self = .notFound
        case "daemon_unavailable": self = .daemonUnavailable
        case "permission_denied": self = .permissionDenied
        case "device_io": self = .deviceIO
        case "ownership_conflict": self = .ownershipConflict
        case "unsupported": self = .unsupported
        case "already_exists": self = .alreadyExists
        case "rate_limited": self = .rateLimited
        default: self = .unknown(wireName)
        }
    }

    /// The wire name, e.g. `permission_denied`.
    public var wireName: String {
        switch self {
        case .internalError: "internal"
        case .invalidParams: "invalid_params"
        case .usage: "usage"
        case .notFound: "not_found"
        case .daemonUnavailable: "daemon_unavailable"
        case .permissionDenied: "permission_denied"
        case .deviceIO: "device_io"
        case .ownershipConflict: "ownership_conflict"
        case .unsupported: "unsupported"
        case .alreadyExists: "already_exists"
        case .rateLimited: "rate_limited"
        case .unknown(let name): name
        }
    }

    /// The CLI exit code of this error code.
    public var exitCode: Int32 {
        switch self {
        case .internalError, .unknown: 1
        case .invalidParams, .usage: 2
        case .notFound: 3
        case .daemonUnavailable: 4
        case .permissionDenied: 5
        case .deviceIO: 6
        case .ownershipConflict: 7
        case .unsupported: 8
        case .alreadyExists: 9
        case .rateLimited: 10
        }
    }

    public var description: String { wireName }

    public init(from decoder: any Decoder) throws {
        self.init(wireName: try decoder.singleValueContainer().decode(String.self))
    }

    public func encode(to encoder: any Encoder) throws {
        var c = encoder.singleValueContainer()
        try c.encode(wireName)
    }
}

/// Well-known `reason` values.
public enum ErrorReason {
    /// The socket's server is not run by this user or root (client-local).
    public static let untrustedServer = "untrusted_server"
    /// The daemon did not answer within the request timeout (client-local).
    public static let timeout = "timeout"
    /// The daemon speaks another protocol version.
    public static let protocolVersion = "protocol_version"
    /// A frame over 1 MiB.
    public static let frameTooLarge = "frame_too_large"
    /// A zero-length frame.
    public static let emptyFrame = "empty_frame"
    /// The connection was closed.
    public static let closed = "closed"
    /// A method was called before `daemon.hello`.
    public static let handshakeRequired = "handshake_required"
    /// A property that cannot be written.
    public static let readOnly = "read_only"
    /// A value outside its range.
    public static let outOfRange = "out_of_range"
}

/// An error from the daemon or from the client itself, with the fields of `orlum_core::Error`.
public struct OrlumError: Error, Sendable, Equatable, CustomStringConvertible, LocalizedError {
    /// The machine-readable code. Branch on this (and ``reason``) only.
    public var code: ErrorCode
    /// A finer machine-readable tag, such as `untrusted_server` or `timeout`.
    public var reason: String?
    /// The technical message.
    public var message: String
    /// A recovery hint, when the daemon gave one.
    public var hint: String?
    /// `data.retry_after_ms` of a `rate_limited` error.
    public var retryAfterMs: Int?

    /// Creates an error.
    public init(code: ErrorCode, message: String, reason: String? = nil, hint: String? = nil, retryAfterMs: Int? = nil) {
        self.code = code
        self.message = message
        self.reason = reason
        self.hint = hint
        self.retryAfterMs = retryAfterMs
    }

    /// `daemon_unavailable` with an optional reason and hint.
    public static func unavailable(_ message: String, reason: String? = nil, hint: String? = nil) -> OrlumError {
        OrlumError(code: .daemonUnavailable, message: message, reason: reason, hint: hint)
    }

    /// `internal`.
    public static func internalError(_ message: String) -> OrlumError {
        OrlumError(code: .internalError, message: message)
    }

    /// `permission_denied` / `untrusted_server`.
    public static func untrusted(serverUID: uid_t) -> OrlumError {
        OrlumError(
            code: .permissionDenied,
            message: "the Orlum socket is served by another user (uid \(serverUID)); nothing was sent",
            reason: ErrorReason.untrustedServer,
            hint: "Another program is answering in place of Orlum. Stop it, then start Orlum again.")
    }

    /// True for `permission_denied` with reason `untrusted_server`.
    public var isUntrustedServer: Bool { code == .permissionDenied && reason == ErrorReason.untrustedServer }

    public var description: String {
        var s = "\(code.wireName)"
        if let reason { s += " (\(reason))" }
        s += ": \(message)"
        if let hint { s += " — \(hint)" }
        return s
    }

    public var errorDescription: String? { message }
    public var recoverySuggestion: String? { hint }
}
