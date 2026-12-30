// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Testing
@testable import OrlumAppCore
@testable import OrlumKit

@Suite("Lighting editor model")
@MainActor
struct LightingEditorTests {
    private func model() async -> (AppModel, FakeOrlumBackend) {
        let fake = FakeOrlumBackend()
        let model = AppModel(backend: fake, service: nil, settings: .inMemory(), endpointDescription: "test",
                             throttleInterval: .milliseconds(10))
        await model.startAndLoad()
        _ = await eventually { !model.effects.effects.isEmpty }
        return (model, fake)
    }

    @Test func looksFromSources() {
        #expect(LightingLook.of(nil).mode == nil)
        #expect(LightingLook.of(.external).mode == nil)
        #expect(LightingLook.of(.off).mode == .off)
        #expect(LightingLook.of(.staticColors(["#FF0000", "#ff0000"])) == LightingLook(mode: .colour, colour: "#ff0000"))
        #expect(LightingLook.of(.staticColors(["#ff0000", "#00ff00"])).colour == nil)
        #expect(LightingLook.of(.effect(id: "static", params: ["color": .color("#00FF00")])) == LightingLook(mode: .colour, colour: "#00ff00"))
        let wave = LightingLook.of(.effect(id: "rainbow-wave", params: ["period_s": .number(3)]))
        #expect(wave.mode == .effect && wave.effectId == "rainbow-wave" && wave.effectParams["period_s"] == .number(3))
        let hw = LightingLook.of(.hardwareMode(name: "Wave", params: ModeSettings(speed: 2)))
        #expect(hw.mode == .deviceMode && hw.modeName == "Wave" && hw.modeSettings.speed == 2)
        #expect(LightingLook.of(.effect(id: "breathing", params: ["color": .color("#123456")])).anyColour == "#123456")
    }

    @Test func modesPerTarget() async {
        let (model, _) = await model()
        let l = model.lighting
        #expect(l.modes(for: .all) == [.off, .colour, .effect])
        #expect(l.modes(for: .device(Sample.keyboardId)) == [.off, .colour, .effect, .deviceMode])
        #expect(l.modes(for: .device(Sample.stripId)) == [.off, .colour, .effect])
        #expect(l.modes(for: .zone(deviceId: Sample.mouseId, zone: "Logo")) == [.colour])
        #expect(model.devices.device(id: Sample.keyboardId)?.hardwareModes == ["Static", "Breathing", "Rainbow", "Wave"])
    }

    @Test func zoneColourAndChoosingModes() async {
        let (model, fake) = await model()
        let l = model.lighting
        await l.setColor("#00ff00", for: .zone(deviceId: Sample.mouseId, zone: "Logo"))
        #expect(await eventually { l.look(for: .zone(deviceId: Sample.mouseId, zone: "Logo")).colour == "#00ff00" })
        #expect(l.look(for: .zone(deviceId: Sample.mouseId, zone: "Wheel")).colour == "#ff7a00")
        #expect(l.look(for: .device(Sample.mouseId)).mode == .colour)
        #expect(l.look(for: .device(Sample.mouseId)).colour == nil)

        await fake.clearCalls()
        await l.choose(.effect, for: .device(Sample.stripId), catalog: model.effects)
        #expect(await fake.calls.contains { $0.hasPrefix("state.set_effect \(Sample.stripId) rainbow-wave") })
        #expect(await eventually { l.look(for: .device(Sample.stripId)).effectId == "rainbow-wave" })

        await l.choose(.off, for: .device(Sample.stripId), catalog: model.effects)
        #expect(await eventually { l.look(for: .device(Sample.stripId)).mode == .off })
        await l.choose(.colour, for: .device(Sample.stripId), catalog: model.effects)
        #expect(await eventually { l.look(for: .device(Sample.stripId)).colour == LightingController.defaultColor })

        await l.choose(.deviceMode, for: .device(Sample.keyboardId), catalog: model.effects)
        #expect(await eventually { l.look(for: .device(Sample.keyboardId)).modeName == "Static" })
    }

    @Test func effectChoicesAndParams() async {
        let (model, _) = await model()
        #expect(!model.effects.choices.flatMap(\.effects).contains { $0.id == "static" })
        let p = model.effects.params("breathing", current: ["period_s": .number(2)])
        #expect(p["period_s"] == .number(2) && p["min_level"] == .number(0) && p["color"] == .color("#ffffff"))
    }

    @Test func targetNames() async {
        let (model, _) = await model()
        let d = model.devices.devices
        #expect(LightingEditorWords.targetName(.all, devices: d) == "all lights")
        #expect(LightingEditorWords.targetName(.kind(.keyboard), devices: d) == "keyboards")
        #expect(LightingEditorWords.targetName(.zone(deviceId: Sample.mouseId, zone: "Logo"), devices: d) == "Logo of Virtual Mouse")
        #expect(LightingEditorWords.mixedLine(LightingLook(mode: nil), source: nil, count: 3)?.hasPrefix("Different looks") == true)
        #expect(LightingEditorWords.mixedLine(LightingLook(mode: .off), source: .off, count: 3) == nil)
    }

    @Test func loginItemWords() {
        #expect(LoginItemState.enabled.isOn && LoginItemState.requiresApproval.isOn && !LoginItemState.disabled.isOn)
        #expect(!LoginItemState.notBundled.canChange)
        #expect(LoginItemState.notBundled.caption?.contains("Orlum.app") == true)
        #expect(LoginItemState.enabled.caption == nil)
    }
}

@Suite("Mode drag")
@MainActor
struct ModeDragTests {
    @Test func modeDragSendsTheLastValue() async {
        let fake = FakeOrlumBackend()
        let model = AppModel(backend: fake, service: nil, settings: .inMemory(), endpointDescription: "test",
                             throttleInterval: .milliseconds(20))
        await model.startAndLoad()
        await fake.clearCalls()
        for speed in 1...20 {
            model.lighting.dragMode("Wave", params: ModeSettings(speed: speed), for: .device(Sample.keyboardId))
        }
        await model.lighting.settle()
        let calls = await fake.calls.filter { $0.hasPrefix("state.set_mode") }
        #expect(!calls.isEmpty && calls.count < 20)
        #expect(await eventually { model.lighting.look(for: .device(Sample.keyboardId)).modeSettings.speed == 20 })
    }
}
