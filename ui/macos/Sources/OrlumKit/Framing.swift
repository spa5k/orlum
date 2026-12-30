// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation

/// Length-prefixed frames: a u32 little-endian length, then that many bytes of UTF-8 JSON.
public enum Framing {
    /// The largest payload, in bytes, in either direction (1 MiB).
    public static let maxFrame = 1_048_576

    /// The frame for `payload`: its 4-byte length, then the payload.
    ///
    /// Throws `invalid_params` with reason `frame_too_large` over 1 MiB and `empty_frame` when empty.
    public static func encode(_ payload: Data) throws -> Data {
        guard !payload.isEmpty else {
            throw OrlumError(code: .invalidParams, message: "cannot send an empty frame", reason: ErrorReason.emptyFrame)
        }
        guard payload.count <= maxFrame else {
            throw OrlumError(code: .invalidParams,
                             message: "frame of \(payload.count) bytes is over the \(maxFrame)-byte limit",
                             reason: ErrorReason.frameTooLarge)
        }
        var out = Data(capacity: payload.count + 4)
        let n = UInt32(payload.count)
        out.append(contentsOf: [UInt8(n & 0xff), UInt8((n >> 8) & 0xff), UInt8((n >> 16) & 0xff), UInt8((n >> 24) & 0xff)])
        out.append(payload)
        return out
    }
}

/// Splits a byte stream into frames, however the bytes arrive (short reads, several frames at once).
///
/// The length is checked before the payload is buffered, so an oversized frame never allocates its size.
public struct FrameDecoder: Sendable {
    private var buffer = Data()

    /// Creates an empty decoder.
    public init() {}

    /// Bytes held that do not make a whole frame yet.
    public var bufferedCount: Int { buffer.count }

    /// Adds received bytes.
    public mutating func append(_ bytes: Data) {
        buffer.append(bytes)
    }

    /// The next whole frame's payload, or nil when more bytes are needed.
    ///
    /// Throws `invalid_params` (`empty_frame` or `frame_too_large`) for a bad length; the stream cannot be
    /// resynchronised after that and should be closed.
    public mutating func next() throws -> Data? {
        guard buffer.count >= 4 else { return nil }
        let start = buffer.startIndex
        let n = Int(buffer[start]) | Int(buffer[start + 1]) << 8 | Int(buffer[start + 2]) << 16 | Int(buffer[start + 3]) << 24
        if n == 0 {
            throw OrlumError(code: .invalidParams, message: "received an empty frame", reason: ErrorReason.emptyFrame)
        }
        if n > Framing.maxFrame {
            throw OrlumError(code: .invalidParams, message: "received a frame of \(n) bytes, over the 1 MiB limit",
                             reason: ErrorReason.frameTooLarge)
        }
        guard buffer.count >= 4 + n else { return nil }
        let payload = Data(buffer[(start + 4)..<(start + 4 + n)])
        buffer.removeSubrange(start..<(start + 4 + n))
        return payload
    }
}
