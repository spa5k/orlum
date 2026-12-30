// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Testing
@testable import OrlumAppCore
@testable import OrlumKit

/// The stores over a real daemon: run `orlumd run --virtual --instance <name>` and set `ORLUM_TEST_INSTANCE=<name>`.
@Suite("App model with a real daemon",
       .enabled(if: ProcessInfo.processInfo.environment["ORLUM_TEST_INSTANCE"].map { !$0.isEmpty } ?? false))
@MainActor
struct LiveDaemonTests {
    @Test func loadsAndFollowsTheDaemon() async throws {
        let instance = try #require(ProcessInfo.processInfo.environment["ORLUM_TEST_INSTANCE"])
        let endpoint = try Endpoint.forInstance(instance)
        let model = AppModel(backend: Connection(endpoint: endpoint), service: nil, settings: .inMemory(),
                             endpointDescription: endpoint.path, instance: instance)
        await model.startAndLoad()
        #expect(model.isConnected)
        #expect(!model.devices.devices.isEmpty)
        #expect(!model.effects.effects.isEmpty)
        let target = try #require(model.devices.lightingDevices.first)

        await model.lighting.setColor("#00ff7f", for: .device(target.id))
        #expect(model.lighting.lastError == nil)
        #expect(await eventually(timeout: .seconds(3)) { model.devices.device(id: target.id)?.staticColor == "#00ff7f" })

        await model.lighting.setEffect("breathing", params: ["period_s": .number(2)], for: .device(target.id))
        #expect(await eventually(timeout: .seconds(3)) {
            if case .effect("breathing", _)? = model.devices.device(id: target.id)?.source { return true }
            return false
        })

        await model.lighting.setAllLights(false)
        #expect(await eventually(timeout: .seconds(3)) { !model.lighting.allLightsOn })
        await model.lighting.setAllLights(true)
        #expect(await eventually(timeout: .seconds(3)) { model.lighting.allLightsOn })

        if let mouse = model.devices.devices.first(where: { $0.summary.properties.contains { $0.id == "pointer.dpi" } }) {
            await model.properties.load(mouse.id)
            await model.properties.set(mouse.id, "pointer.dpi", to: .number(800))
            #expect(model.properties.lastError == nil)
            #expect(model.properties.entry(mouse.id, "pointer.dpi")?.displayValue == "800 dpi")
        }

        await model.diagnostics.refresh()
        #expect(model.diagnostics.status?.mode == "run")
        await model.stop()
    }
}
