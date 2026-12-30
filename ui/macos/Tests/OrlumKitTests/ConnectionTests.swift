// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Testing
@testable import OrlumKit

/// Waits for an event that matches, failing after `timeout`.
func next(_ iterator: inout AsyncStream<ConnectionEvent>.Iterator, timeout: Duration = .seconds(5),
          where match: (ConnectionEvent) -> Bool) async -> ConnectionEvent? {
    let deadline = ContinuousClock.now + timeout
    while ContinuousClock.now < deadline {
        guard let e = await iterator.next() else { return nil }
        if match(e) { return e }
    }
    return nil
}

private func isConnected(_ e: ConnectionEvent) -> Bool {
    if case .state(.connected) = e { return true }
    return false
}

private func isUnavailable(_ e: ConnectionEvent) -> Bool {
    if case .state(.unavailable) = e { return true }
    return false
}

@Suite("Connection", .serialized)
struct ConnectionTests {
    @Test func connectsSubscribesAndForwardsNotifications() async throws {
        let server = try TestServer()
        defer { server.stop() }
        let connection = Connection(endpoint: Endpoint(path: server.path), backoff: Backoff(initial: .milliseconds(50), maximum: .milliseconds(200)))
        var events = connection.events().makeAsyncIterator()
        await connection.start()
        let connected = await next(&events, where: isConnected)
        #expect(connected == .state(.connected(HelloResult(protocol: 1, daemonVersion: "9.9.9", capabilities: ["devices", "properties"]))))
        #expect(server.methods.prefix(2) == ["daemon.hello", "events.subscribe"])
        #expect(connection.has("properties"))
        let devices = try await connection.listDevices()
        #expect(devices.map(\.id) == ["virtual:0000:0002:kbd0"])
        let _: JSONValue = try await connection.callForTest("test.notify")
        let n = await next(&events) { if case .notification = $0 { true } else { false } }
        #expect(n == .notification(.deviceRemoved(id: "virtual:0000:0001:strip0")))
        await connection.stop()
        #expect(connection.state == .idle)
    }

    @Test func reconnectsWhenTheDaemonRestarts() async throws {
        let path = TestServer.freshPath()
        var server = try TestServer(path: path)
        let connection = Connection(endpoint: Endpoint(path: path), backoff: Backoff(initial: .milliseconds(50), maximum: .milliseconds(200)))
        var events = connection.events().makeAsyncIterator()
        await connection.start()
        #expect(await next(&events, where: isConnected) != nil)

        server.stop()
        #expect(await next(&events, where: isUnavailable) != nil)
        await #expect(throws: OrlumError.self) { _ = try await connection.listDevices() }

        server = try TestServer(path: path)
        defer { server.stop() }
        #expect(await next(&events, where: isConnected) != nil)
        #expect(try await connection.listDevices().count == 1)
        await connection.stop()
    }

    @Test func unavailableWithoutDaemonThenRetryNow() async throws {
        let path = TestServer.freshPath()
        let connection = Connection(endpoint: Endpoint(path: path), backoff: Backoff(initial: .seconds(30), maximum: .seconds(30)))
        var events = connection.events().makeAsyncIterator()
        await connection.start()
        let first = await next(&events, where: isUnavailable)
        if case .state(.unavailable(let e))? = first { #expect(e.code == .daemonUnavailable) } else { Issue.record("not unavailable") }
        let server = try TestServer(path: path)
        defer { server.stop() }
        // The backoff is 30 s; retryNow connects at once.
        await connection.retryNow()
        #expect(await next(&events, timeout: .seconds(3), where: isConnected) != nil)
        await connection.stop()
    }

    @Test func backoffDoublesUpToTheMaximum() {
        let b = Backoff()
        #expect(b.next(after: .milliseconds(500)) == .seconds(1))
        #expect(b.next(after: .seconds(8)) == .seconds(10))
        #expect(b.next(after: .seconds(10)) == .seconds(10))
    }

    @Test func newSubscribersGetTheCurrentState() async throws {
        let b = EventBroadcaster()
        b.send(.state(.connecting))
        var it = b.stream().makeAsyncIterator()
        #expect(await it.next() == .state(.connecting))
    }
}

extension Connection {
    /// A raw call on the current client (tests).
    func callForTest(_ method: String) async throws -> JSONValue {
        guard let client = currentForTest else { throw OrlumError.unavailable("not connected") }
        return try await client.callRaw(method)
    }
}
