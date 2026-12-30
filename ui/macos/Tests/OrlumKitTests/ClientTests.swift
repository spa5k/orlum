// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import os
import Testing
@testable import OrlumKit

/// The client against an in-process Unix socket server.
@Suite("Client", .serialized)
struct ClientTests {
    @Test func helloIsTheFirstCall() async throws {
        let server = try TestServer()
        defer { server.stop() }
        let client = try await OrlumClient.connect(to: Endpoint(path: server.path))
        #expect(await client.hello.daemonVersion == "9.9.9")
        #expect(await client.has("properties"))
        #expect(!(await client.has("hue")))
        _ = try await client.listDevices()
        #expect(server.firstMethods == ["daemon.hello"])
        await client.close()
    }

    @Test func helloParamsAreTheUIClient() async throws {
        let seen = OSAllocatedUnfairLock<JSONValue?>(initialState: nil)
        let server = try TestServer { request, peer in
            if request["method"]?.stringValue == "daemon.hello" { seen.withLock { $0 = request["params"] } }
            TestServer.standard(request, peer)
        }
        defer { server.stop() }
        let client = try await OrlumClient.connect(to: Endpoint(path: server.path))
        let params = try #require(seen.withLock { $0 })
        #expect(params["protocol"] == .number(1))
        #expect(params["client"]?["name"] == .string("Orlum UI"))
        #expect(params["client"]?["kind"] == .string("ui"))
        await client.close()
    }

    @Test func responsesAreMatchedById() async throws {
        let held = OSAllocatedUnfairLock<[(JSONValue, TestServer.Peer)]>(initialState: [])
        let server = try TestServer { request, peer in
            guard request["method"]?.stringValue == "test.echo" else { return TestServer.standard(request, peer) }
            let batch = held.withLock { list -> [(JSONValue, TestServer.Peer)] in
                list.append((request, peer))
                return list.count == 3 ? list : []
            }
            // Answer the three in reverse order.
            for (r, p) in batch.reversed() { p.reply(r, result: r["params"] ?? .null) }
        }
        defer { server.stop() }
        let client = try await OrlumClient.connect(to: Endpoint(path: server.path))
        async let a: JSONValue = client.call("test.echo", ["n": .number(1)])
        async let b: JSONValue = client.call("test.echo", ["n": .number(2)])
        async let c: JSONValue = client.call("test.echo", ["n": .number(3)])
        let (ra, rb, rc) = try await (a, b, c)
        #expect(ra["n"] == .number(1) && rb["n"] == .number(2) && rc["n"] == .number(3))
        await client.close()
    }

    @Test func notificationsArriveInOrderAndUnknownOnesAreIgnored() async throws {
        let server = try TestServer()
        defer { server.stop() }
        let client = try await OrlumClient.connect(to: Endpoint(path: server.path))
        _ = try await client.subscribe(events: nil)
        let _: JSONValue = try await client.call("test.notify")
        var iterator = client.notifications.makeAsyncIterator()
        #expect(await iterator.next() == .deviceRemoved(id: "virtual:0000:0001:strip0"))
        #expect(await iterator.next() == .stateChanged(id: "a", source: nil, brightness: 0.5))
        // Still connected and working.
        let echoed: JSONValue = try await client.call("test.echo", ["ok": .bool(true)])
        #expect(echoed["ok"] == .bool(true))
        #expect(await client.isConnected)
        await client.close()
    }

    @Test func daemonErrorsBecomeOrlumErrors() async throws {
        let server = try TestServer()
        defer { server.stop() }
        let client = try await OrlumClient.connect(to: Endpoint(path: server.path))
        do {
            let _: JSONValue = try await client.call("test.error")
            Issue.record("no error")
        } catch let e as OrlumError {
            #expect(e.code == .notFound && e.reason == "no_match" && e.hint == "Run devices." && e.message == "selector matched no device")
        }
        await client.close()
    }

    @Test func timeout() async throws {
        let server = try TestServer()
        defer { server.stop() }
        let client = try await OrlumClient.connect(to: Endpoint(path: server.path))
        let start = ContinuousClock.now
        do {
            let _: JSONValue = try await client.call("test.never", timeout: .milliseconds(200))
            Issue.record("no timeout")
        } catch let e as OrlumError {
            #expect(e.code == .daemonUnavailable && e.reason == "timeout")
        }
        #expect(ContinuousClock.now - start < .seconds(2))
        // The connection survives a timeout.
        let _: JSONValue = try await client.call("test.echo")
        await client.close()
    }

    @Test func serverClosingFailsPendingCalls() async throws {
        let server = try TestServer()
        defer { server.stop() }
        let client = try await OrlumClient.connect(to: Endpoint(path: server.path))
        do {
            let _: JSONValue = try await client.call("test.close")
            Issue.record("no error")
        } catch let e as OrlumError {
            #expect(e.code == .daemonUnavailable)
        }
        let why = await client.waitUntilClosed()
        #expect(why.code == .daemonUnavailable)
        #expect(!(await client.isConnected))
        await #expect(throws: OrlumError.self) { let _: JSONValue = try await client.call("test.echo") }
    }

    @Test func oversizedFrameFromTheServerClosesTheConnection() async throws {
        let server = try TestServer { request, peer in
            if request["method"]?.stringValue == "test.big" {
                let n = UInt32(Framing.maxFrame + 1)
                peer.sendRaw(Data([UInt8(n & 0xff), UInt8((n >> 8) & 0xff), UInt8((n >> 16) & 0xff), UInt8(n >> 24)]))
            } else {
                TestServer.standard(request, peer)
            }
        }
        defer { server.stop() }
        let client = try await OrlumClient.connect(to: Endpoint(path: server.path))
        await #expect(throws: OrlumError.self) { let _: JSONValue = try await client.call("test.big") }
        #expect(await client.waitUntilClosed().reason == "frame_too_large")
    }

    @Test func noDaemon() async {
        do {
            _ = try await OrlumClient.connect(to: Endpoint(path: TestServer.freshPath()))
            Issue.record("connected to nothing")
        } catch let e as OrlumError {
            #expect(e.code == .daemonUnavailable)
            #expect(e.hint != nil)
        } catch {
            Issue.record("unexpected \(error)")
        }
    }

    @Test func pathTooLong() async {
        let path = "/tmp/" + String(repeating: "x", count: 120) + ".sock"
        await #expect(throws: OrlumError.self) { _ = try await OrlumClient.connect(to: Endpoint(path: path)) }
    }

    @Test func trustRule() throws {
        #expect(Trust.isTrusted(serverUID: 501, clientUID: 501))
        #expect(Trust.isTrusted(serverUID: 0, clientUID: 501))
        #expect(!Trust.isTrusted(serverUID: 502, clientUID: 501))
        do {
            try Trust.check(serverUID: 502, clientUID: 501)
            Issue.record("trusted another user")
        } catch let e as OrlumError {
            #expect(e.code == .permissionDenied && e.reason == "untrusted_server" && e.isUntrustedServer)
        }
        // The in-process server runs as this user, so the real check passes.
        try Trust.check(serverUID: getuid())
    }

    @Test func typedMethodsSendTheRightParams() async throws {
        let seen = OSAllocatedUnfairLock<[JSONValue]>(initialState: [])
        let server = try TestServer { request, peer in
            let method = request["method"]?.stringValue ?? ""
            if method.hasPrefix("state.") || method.hasPrefix("profiles.") || method == "properties.set" {
                seen.withLock { $0.append(request) }
                switch method {
                case "profiles.set_meta":
                    peer.reply(request, result: .object(["name": .string("evening"), "modified": .string("")]))
                case "profiles.save":
                    peer.reply(request, result: .object(["name": .string("evening"), "overwritten": .bool(true)]))
                default:
                    peer.reply(request, result: .object(["devices": .array([])]))
                }
            } else {
                TestServer.standard(request, peer)
            }
        }
        defer { server.stop() }
        let client = try await OrlumClient.connect(to: Endpoint(path: server.path))
        _ = try await client.setColor(selector: "kind:keyboard", color: "#ff0080", brightness: 0.5, wait: nil)
        _ = try await client.setEffect(selector: "all", effectId: "rainbow-wave", params: ["period_s": .number(4)], brightness: nil, wait: true)
        _ = try await client.setMode(selector: "k", modeName: "Wave", params: ModeSettings(speed: 3, direction: .left), brightness: nil, wait: nil)
        _ = try await client.off(selector: "all")
        _ = try await client.setProfileMeta(name: "evening", displayName: .set("Evening"), icon: .clear, order: .unchanged)
        _ = try await client.saveProfile(name: "evening", overwrite: true, selector: nil, displayName: nil, icon: nil, order: nil)
        _ = try await client.setProperty(selector: "m", id: "pointer.dpi", value: .number(800))
        let requests = seen.withLock { $0 }.map { $0["params"] ?? .null }
        #expect(requests[0] == .object(["selector": .string("kind:keyboard"), "color": .string("#ff0080"), "brightness": .number(0.5)]))
        #expect(requests[1]["effect_id"] == .string("rainbow-wave") && requests[1]["params"]?["period_s"] == .number(4) && requests[1]["wait"] == .bool(true))
        #expect(requests[2]["mode_name"] == .string("Wave") && requests[2]["params"] == .object(["speed": .number(3), "direction": .string("left")]))
        #expect(requests[3] == .object(["selector": .string("all")]))
        #expect(requests[4] == .object(["name": .string("evening"), "display_name": .string("Evening"), "icon": .null]))
        #expect(requests[5] == .object(["name": .string("evening"), "overwrite": .bool(true)]))
        #expect(requests[6] == .object(["selector": .string("m"), "values": .object(["pointer.dpi": .number(800)])]))
        await client.close()
    }
}
