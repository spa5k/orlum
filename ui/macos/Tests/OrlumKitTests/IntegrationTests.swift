// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Testing
@testable import OrlumKit

/// Against a real daemon: run `orlumd run --virtual --instance <name>` and set `ORLUM_TEST_INSTANCE=<name>`.
@Suite("Integration with a real daemon",
       .enabled(if: ProcessInfo.processInfo.environment["ORLUM_TEST_INSTANCE"].map { !$0.isEmpty } ?? false))
struct IntegrationTests {
    @Test func helloListColourAndReadBack() async throws {
        let instance = try #require(ProcessInfo.processInfo.environment["ORLUM_TEST_INSTANCE"])
        let client = try await OrlumClient.connect(to: Endpoint.forInstance(instance))
        defer { Task { await client.close() } }
        let hello = await client.hello
        #expect(hello.protocol == 1)
        #expect(hello.has(Capability.devices))
        let devices = try await client.listDevices()
        #expect(!devices.isEmpty)
        let result = try await client.setColor(selector: "all", color: "#ff0080", brightness: nil, wait: true)
        #expect(result.anyTookEffect)
        let state = try await client.state()
        let lit = state.devices.filter { s in devices.first { $0.id == s.id }?.hasLights == true }
        #expect(!lit.isEmpty)
        for s in lit {
            #expect(s.source?.collapsed == .staticColors(["#ff0080"]))
        }
    }
}
