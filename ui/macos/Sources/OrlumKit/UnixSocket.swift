// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation

/// The trust rule of design D5.
public enum Trust {
    /// True when a socket served by `serverUID` may be used by a client running as `clientUID`: the same user, or root.
    public static func isTrusted(serverUID: uid_t, clientUID: uid_t) -> Bool {
        serverUID == clientUID || serverUID == 0
    }

    /// Throws `permission_denied` / `untrusted_server` unless ``isTrusted(serverUID:clientUID:)``.
    public static func check(serverUID: uid_t, clientUID: uid_t = getuid()) throws {
        guard isTrusted(serverUID: serverUID, clientUID: clientUID) else {
            throw OrlumError.untrusted(serverUID: serverUID)
        }
    }
}

/// A connected `AF_UNIX` stream socket. Reads and writes block; the client reads on a dedicated thread.
final class UnixSocket: Sendable {
    let fd: Int32
    private let writeLock = NSLock()

    private init(fd: Int32) {
        self.fd = fd
    }

    /// Connects to `path`. Throws `daemon_unavailable` when nothing listens there.
    static func connect(path: String, sendTimeout: TimeInterval = 5) throws -> UnixSocket {
        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let bytes = Array(path.utf8)
        let capacity = MemoryLayout.size(ofValue: addr.sun_path)
        guard bytes.count < capacity else {
            throw OrlumError(code: .usage, message: "socket path is \(bytes.count) bytes, over the \(capacity - 1)-byte limit: \(path)")
        }
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            raw.copyBytes(from: bytes)
            raw[bytes.count] = 0
        }
        addr.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)

        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else {
            throw OrlumError.unavailable("cannot create a socket: \(String(cString: strerror(errno)))")
        }
        var one: Int32 = 1
        _ = setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))
        var tv = timeval(tv_sec: Int(sendTimeout), tv_usec: Int32((sendTimeout - floor(sendTimeout)) * 1_000_000))
        _ = setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, socklen_t(MemoryLayout<timeval>.size))

        let rc = withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.connect(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        if rc != 0 {
            let err = errno
            Darwin.close(fd)
            switch err {
            case ENOENT, ECONNREFUSED, ENOTDIR:
                throw OrlumError.unavailable("the Orlum daemon is not running (no socket at \(path))",
                                             hint: "Turn on Orlum, or run `orlumd run` in a terminal.")
            case EACCES, EPERM:
                throw OrlumError(code: .permissionDenied, message: "access to the Orlum socket \(path) was denied")
            default:
                throw OrlumError.unavailable("cannot connect to \(path): \(String(cString: strerror(err)))")
            }
        }
        return UnixSocket(fd: fd)
    }

    /// The user id of the process that serves the socket.
    func peerUID() throws -> uid_t {
        var uid: uid_t = 0
        var gid: gid_t = 0
        guard getpeereid(fd, &uid, &gid) == 0 else {
            throw OrlumError.unavailable("cannot read the socket server's user: \(String(cString: strerror(errno)))")
        }
        return uid
    }

    /// Writes every byte of `data`.
    func writeAll(_ data: Data) throws {
        writeLock.lock()
        defer { writeLock.unlock() }
        try data.withUnsafeBytes { (raw: UnsafeRawBufferPointer) in
            guard let base = raw.baseAddress else { return }
            var offset = 0
            while offset < raw.count {
                let n = Darwin.write(fd, base + offset, raw.count - offset)
                if n < 0 {
                    if errno == EINTR { continue }
                    let reason = errno == EAGAIN ? ErrorReason.timeout : nil
                    throw OrlumError.unavailable("lost the connection to the daemon: \(String(cString: strerror(errno)))",
                                                 reason: reason)
                }
                offset += n
            }
        }
    }

    /// Reads up to `count` bytes; an empty result means the other end closed.
    func read(max count: Int) throws -> Data {
        var buffer = [UInt8](repeating: 0, count: count)
        while true {
            let n = buffer.withUnsafeMutableBytes { Darwin.read(fd, $0.baseAddress, count) }
            if n < 0 {
                if errno == EINTR { continue }
                throw OrlumError.unavailable("lost the connection to the daemon: \(String(cString: strerror(errno)))")
            }
            return Data(buffer[0..<n])
        }
    }

    /// Wakes a blocked reader and refuses further I/O.
    func shutdown() {
        _ = Darwin.shutdown(fd, SHUT_RDWR)
    }

    /// Releases the descriptor. Call once, after the reader has stopped.
    func close() {
        _ = Darwin.close(fd)
    }
}
