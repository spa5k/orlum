// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import os
@testable import OrlumKit

/// A Unix socket server in the test process that speaks the daemon's framing, for client tests.
final class TestServer: Sendable {
    /// One accepted connection.
    final class Peer: Sendable {
        let fd: Int32
        private let lock = NSLock()

        init(fd: Int32) { self.fd = fd }

        /// Sends one JSON message as a frame.
        func send(_ message: JSONValue) {
            guard let payload = try? JSONEncoder().encode(message), let frame = try? Framing.encode(payload) else { return }
            sendRaw(frame)
        }

        /// Sends raw bytes.
        func sendRaw(_ data: Data) {
            lock.lock()
            defer { lock.unlock() }
            data.withUnsafeBytes { raw in
                var off = 0
                while off < raw.count {
                    let n = Darwin.write(fd, raw.baseAddress! + off, raw.count - off)
                    if n <= 0 { return }
                    off += n
                }
            }
        }

        /// Replies to `request` with `result`.
        func reply(_ request: JSONValue, result: JSONValue) {
            send(.object(["jsonrpc": .string("2.0"), "id": request["id"] ?? .null, "result": result]))
        }

        /// Replies with a JSON-RPC error.
        func replyError(_ request: JSONValue, code: String, message: String, reason: String? = nil, hint: String? = nil) {
            var data: [String: JSONValue] = ["code": .string(code)]
            if let reason { data["reason"] = .string(reason) }
            if let hint { data["hint"] = .string(hint) }
            send(.object(["jsonrpc": .string("2.0"), "id": request["id"] ?? .null,
                          "error": .object(["code": .number(-32001), "message": .string(message), "data": .object(data)])]))
        }

        /// Sends a notification.
        func notify(_ method: String, _ params: JSONValue) {
            send(.object(["jsonrpc": .string("2.0"), "method": .string(method), "params": params]))
        }

        func close() { _ = Darwin.shutdown(fd, SHUT_RDWR) }
    }

    typealias Handler = @Sendable (_ request: JSONValue, _ peer: Peer) -> Void

    let path: String
    private let listenFD: Int32
    private let handler: Handler
    private let state = OSAllocatedUnfairLock(initialState: State())

    private struct State: Sendable {
        var methods: [String] = []
        var firstMethods: [String] = []
        var peers: [Int32] = []
        var stopped = false
    }

    /// Methods received, in order, over all connections.
    var methods: [String] { state.withLock { $0.methods } }
    /// The first method of each connection.
    var firstMethods: [String] { state.withLock { $0.firstMethods } }
    /// Accepted connections.
    var connectionCount: Int { state.withLock { $0.peers.count } }

    /// Listens on `path` (a fresh one under /tmp by default; `sun_path` is short).
    init(path: String = TestServer.freshPath(), handler: @escaping Handler = TestServer.standard) throws {
        self.path = path
        self.handler = handler
        unlink(path)
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let bytes = Array(path.utf8)
        withUnsafeMutableBytes(of: &addr.sun_path) { raw in
            raw.copyBytes(from: bytes)
            raw[bytes.count] = 0
        }
        addr.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
        let rc = withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size)) }
        }
        guard rc == 0, listen(fd, 16) == 0 else {
            Darwin.close(fd)
            throw OrlumError.internalError("bind \(path) failed: \(errno)")
        }
        listenFD = fd
        let t = Thread { [self] in acceptLoop() }
        t.start()
    }

    static func freshPath() -> String {
        "/tmp/orlum-t-\(UUID().uuidString.prefix(8)).sock"
    }

    private func acceptLoop() {
        while true {
            let client = accept(listenFD, nil, nil)
            if client < 0 { return }
            var one: Int32 = 1
            _ = setsockopt(client, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))
            let stopped = state.withLock { s -> Bool in
                if !s.stopped { s.peers.append(client) }
                return s.stopped
            }
            if stopped {
                Darwin.close(client)
                return
            }
            let peer = Peer(fd: client)
            let t = Thread { [self] in serve(peer) }
            t.start()
        }
    }

    private func serve(_ peer: Peer) {
        var decoder = FrameDecoder()
        var buffer = [UInt8](repeating: 0, count: 65536)
        var first = true
        while true {
            let n = buffer.withUnsafeMutableBytes { Darwin.read(peer.fd, $0.baseAddress, 65536) }
            if n <= 0 { break }
            decoder.append(Data(buffer[0..<n]))
            while let frame = try? decoder.next() {
                guard let message = try? JSONDecoder().decode(JSONValue.self, from: frame) else { continue }
                let method = message["method"]?.stringValue ?? ""
                let isFirst = first
                state.withLock {
                    $0.methods.append(method)
                    if isFirst { $0.firstMethods.append(method) }
                }
                first = false
                handler(message, peer)
            }
        }
        Darwin.close(peer.fd)
    }

    /// Closes every connection and the listening socket, and removes the socket file.
    func stop() {
        let peers = state.withLock { s -> [Int32] in
            s.stopped = true
            return s.peers
        }
        for p in peers { _ = Darwin.shutdown(p, SHUT_RDWR) }
        _ = Darwin.shutdown(listenFD, SHUT_RDWR)
        Darwin.close(listenFD)
        unlink(path)
    }

    /// Closes the open connections but keeps listening.
    func dropConnections() {
        let peers = state.withLock { s -> [Int32] in
            let p = s.peers
            s.peers = []
            return p
        }
        for p in peers { _ = Darwin.shutdown(p, SHUT_RDWR) }
    }

    /// A daemon that answers hello, subscribe and a few test methods.
    static let standard: Handler = { request, peer in
        switch request["method"]?.stringValue {
        case "daemon.hello":
            peer.reply(request, result: .object(["protocol": .number(1), "daemon_version": .string("9.9.9"),
                                                 "capabilities": .array([.string("devices"), .string("properties")]),
                                                 "something_new": .bool(true)]))
        case "events.subscribe":
            peer.reply(request, result: .object(["subscribed": .array(OrlumNotification.allNames.map { .string($0) })]))
        case "devices.list":
            peer.reply(request, result: .object(["devices": .array([.object([
                "id": .string("virtual:0000:0002:kbd0"), "kind": .string("keyboard"), "vendor": .string("Orlum"),
                "name": .string("Virtual Keyboard"), "location": .string("x"), "status": .string("ok"),
                "zones": .array([]), "min_frame_interval_ms": .number(16),
            ])])]))
        case "test.notify":
            peer.notify("brand.new_event", .object(["x": .number(1)]))
            peer.notify("device.removed", .object(["id": .string("virtual:0000:0001:strip0")]))
            peer.notify("state.changed", .object(["id": .string("a"), "source": .null, "brightness": .number(0.5)]))
            peer.reply(request, result: .object([:]))
        case "test.error":
            peer.replyError(request, code: "not_found", message: "selector matched no device", reason: "no_match", hint: "Run devices.")
        case "test.never":
            break
        case "test.close":
            peer.close()
        case "test.echo":
            peer.reply(request, result: request["params"] ?? .null)
        default:
            peer.replyError(request, code: "unsupported", message: "unknown method", reason: "method_not_found")
        }
    }
}
