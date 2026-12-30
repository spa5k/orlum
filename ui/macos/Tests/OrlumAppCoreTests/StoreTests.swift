// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Testing
@testable import OrlumAppCore
@testable import OrlumKit

/// Waits until `condition` holds (notifications arrive asynchronously).
@MainActor
func eventually(timeout: Duration = .seconds(2), _ condition: @MainActor () -> Bool) async -> Bool {
    let deadline = ContinuousClock.now + timeout
    while ContinuousClock.now < deadline {
        if condition() { return true }
        try? await Task.sleep(for: .milliseconds(5))
    }
    return condition()
}

@MainActor
private func loadedModel(connected: Bool = true) async -> (AppModel, FakeOrlumBackend) {
    let fake = FakeOrlumBackend(connected: connected)
    let model = AppModel(backend: fake, service: nil, settings: .inMemory(), endpointDescription: "test",
                         throttleInterval: .milliseconds(30))
    await model.startAndLoad()
    return (model, fake)
}

@Suite("Stores against the fake daemon")
@MainActor
struct StoreTests {
    @Test func loadsDevicesStateEffectsProfiles() async {
        let (model, _) = await loadedModel()
        #expect(model.isConnected)
        #expect(model.devices.devices.map(\.id) == [Sample.mouseId, Sample.keyboardId, Sample.deniedId, Sample.stripId])
        #expect(model.devices.device(id: Sample.keyboardId)?.look == .staticColors(["#ff7a00"]))
        #expect(await eventually { !model.effects.effects.isEmpty && !model.profiles.profiles.isEmpty })
        #expect(model.profiles.profiles.map(\.name) == ["evening", "work", "gaming"])
        #expect(model.profiles.readyMade.count == 3)
        #expect(model.statusLine == "4 devices · 1 thing needs attention")
        #expect(model.attentionItems.first?.deviceId == Sample.deniedId)
    }

    @Test func sidebarFollowsDevices() async {
        let (model, fake) = await loadedModel()
        let ids = model.sidebar.map(\.id)
        #expect(ids == ["main", "devices", "lighting", "app"])
        #expect(model.sidebar[1].items.count == 4)
        #expect(model.sidebar[2].items.map(\.destination) == [.lighting, .profiles])
        #expect(model.sidebar[3].items.map(\.title) == ["General", "Service & Diagnostics", "About"])

        let headset = DeviceSummary(id: "virtual:0000:0005:headset0", kind: .headset, name: "Virtual Headset")
        await fake.plugIn(headset)
        #expect(await eventually { model.sidebar[1].items.contains { $0.destination == .device(headset.id) } })

        // The open device goes away: Overview is shown.
        model.navigation.select(.device(Sample.stripId))
        await fake.unplug(Sample.stripId)
        #expect(await eventually { model.navigation.selection == .overview })
        #expect(!model.sidebar[1].items.contains { $0.destination == .device(Sample.stripId) })
    }

    @Test func lightingDisappearsWithoutLights() async {
        let (model, fake) = await loadedModel()
        for id in [Sample.mouseId, Sample.keyboardId, Sample.deniedId, Sample.stripId] { await fake.unplug(id) }
        #expect(await eventually { model.devices.devices.isEmpty })
        #expect(!model.sidebar.flatMap(\.items).contains { $0.destination == .lighting })
        #expect(model.sidebar.flatMap(\.items).contains { $0.destination == .profiles })
    }

    @Test func rowsAreDisabledWhileDisconnected() async {
        let (model, fake) = await loadedModel()
        await fake.setConnected(false)
        #expect(await eventually { !model.isConnected })
        #expect(model.problem?.title == "Orlum is turned off")
        let items = model.sidebar.flatMap(\.items)
        #expect(items.first { $0.destination == .profiles }?.isEnabled == false)
        #expect(items.first { $0.destination == .overview }?.isEnabled == true)
        #expect(items.first { $0.destination == .general }?.isEnabled == true)
        // Coming back reloads.
        await fake.unplug(Sample.stripId)
        await fake.setConnected(true)
        #expect(await eventually { model.isConnected && model.devices.device(id: Sample.stripId) == nil })
    }

    @Test func coloursForEveryTarget() async {
        let (model, fake) = await loadedModel()
        await fake.clearCalls()
        await model.lighting.setColor("#ff0080", for: .kind(.keyboard))
        await model.lighting.setColor("#00ff00", for: .zone(deviceId: Sample.mouseId, zone: "Logo"))
        await model.lighting.setColor("#0000ff", for: .all, brightness: 0.5)
        await model.lighting.setColor("#ffffff", for: .zone(deviceId: Sample.stripId, zone: "Left, top"))
        let calls = await fake.calls
        #expect(calls.contains("state.set_color kind:keyboard #ff0080"))
        #expect(calls.contains("state.set_color zone:\(Sample.mouseId)/Logo #00ff00"))
        #expect(calls.contains("state.set_color all #0000ff 0.5"))
        #expect(calls.contains("state.set_color zone:\(Sample.stripId)/\"Left, top\" #ffffff"))
        #expect(await eventually { model.devices.device(id: Sample.keyboardId)?.look == .staticColors(["#0000ff"]) })
    }

    @Test func effectWithParams() async {
        let (model, fake) = await loadedModel()
        await fake.clearCalls()
        await model.lighting.setEffect("rainbow-wave", params: ["period_s": .number(2)], for: .device(Sample.keyboardId))
        #expect(await fake.calls == ["state.set_effect \(Sample.keyboardId) rainbow-wave period_s=2"])
        #expect(await eventually {
            if case .effect("rainbow-wave", let p)? = model.devices.device(id: Sample.keyboardId)?.source { return p["period_s"] == .number(2) }
            return false
        })
        // Effects never go to a zone selector.
        await fake.clearCalls()
        await model.lighting.setEffect("breathing", for: .zone(deviceId: Sample.mouseId, zone: "Logo"))
        #expect(await fake.calls == ["state.set_effect \(Sample.mouseId) breathing"])
        #expect(model.lighting.source(for: .device(Sample.keyboardId)) != nil)
    }

    @Test func dragIsThrottledAndTheLastColourIsSent() async {
        let (model, fake) = await loadedModel()
        await fake.clearCalls()
        for i in 0..<50 {
            model.lighting.dragColor(Hex.string(r: UInt8(i), g: 0, b: 0), for: .all)
        }
        await model.lighting.settle()
        let sent = await fake.calls.filter { $0.hasPrefix("state.set_color") }
        #expect(sent.count >= 1 && sent.count < 10)
        #expect(sent.last == "state.set_color all #310000")
    }

    @Test func perDeviceFailuresAreCollected() async {
        let (model, fake) = await loadedModel()
        await fake.failDevice(Sample.stripId, message: "write failed")
        await model.lighting.setColor("#ff0000", for: .all)
        #expect(model.lighting.failures.map(\.name) == ["Desk strip"])
        #expect(model.lighting.failures.first?.message == "write failed")
        #expect(model.lighting.lastError == nil)
        await fake.failNext("state.off", with: OrlumError(code: .deviceIO, message: "boom"))
        await model.lighting.turnOff(.all)
        #expect(model.lighting.lastError?.message == "boom")
        model.lighting.dismissErrors()
        #expect(model.lighting.failures.isEmpty && model.lighting.lastError == nil)
    }

    @Test func allLightsOffAndBackOn() async {
        let (model, fake) = await loadedModel()
        await model.lighting.setColor("#ff0000", for: .device(Sample.keyboardId))
        await model.lighting.setEffect("rainbow-wave", for: .device(Sample.stripId), brightness: 0.4)
        #expect(await eventually { model.devices.device(id: Sample.stripId)?.brightness == 0.4 })
        let before = model.devices.lightingDevices.map { ($0.id, $0.look) }
        #expect(model.lighting.allLightsOn)

        await model.lighting.setAllLights(false)
        #expect(await eventually { !model.lighting.allLightsOn })
        #expect(model.settings.rememberedLighting?.devices.count == 4)

        await fake.clearCalls()
        await model.lighting.setAllLights(true)
        #expect(await eventually {
            model.devices.lightingDevices.map { ($0.id, $0.look) }.elementsEqual(before) { $0.0 == $1.0 && $0.1 == $1.1 }
        })
        #expect(model.settings.rememberedLighting == nil)
        let calls = await fake.calls
        #expect(calls.contains { $0.hasPrefix("state.set_effect \(Sample.stripId) rainbow-wave") })
    }

    @Test func allLightsOnWithNothingRememberedIsWarmWhite() async {
        let (model, fake) = await loadedModel()
        await fake.clearCalls()
        await model.lighting.setAllLights(true)
        #expect(await fake.calls == ["state.set_color all #fff1dc 0.7"])
    }

    @Test func allLightsBringBackTheProfile() async {
        let (model, fake) = await loadedModel()
        await model.profiles.load("evening")
        #expect(model.profiles.activeProfile == "evening")
        await model.lighting.setAllLights(false)
        #expect(model.settings.rememberedLighting?.activeProfile == "evening")
        await fake.clearCalls()
        await model.lighting.setAllLights(true)
        #expect(await fake.calls == ["profiles.load evening"])
    }

    @Test func brightnessReappliesTheLook() async {
        let (model, fake) = await loadedModel()
        await model.lighting.setColor("#123456", for: .device(Sample.keyboardId))
        #expect(await eventually { model.devices.device(id: Sample.keyboardId)?.look == .staticColors(["#123456"]) })
        await fake.clearCalls()
        await model.lighting.setBrightness(0.3, for: .device(Sample.keyboardId))
        #expect(await fake.calls == ["state.set_color \(Sample.keyboardId) #123456 0.3"])
        #expect(await eventually { model.devices.device(id: Sample.keyboardId)?.brightness == 0.3 })
    }

    @Test func changesElsewhereShowUp() async {
        let (model, fake) = await loadedModel()
        await model.profiles.load("work")
        await fake.changeElsewhere(Sample.keyboardId, source: .staticColors(["#abcdef"]))
        #expect(await eventually { model.devices.device(id: Sample.keyboardId)?.look == .staticColors(["#abcdef"]) })
        // The daemon cleared active_profile; the store reads it again.
        #expect(await eventually { model.profiles.activeProfile == nil })
        #expect(model.profiles.activeTitle == "Custom")
    }

    @Test func saveAsksBeforeOverwriting() async {
        let (model, fake) = await loadedModel()
        #expect(await model.profiles.save(displayName: "Movie night") == .saved(name: "movie-night"))
        #expect(model.profiles.profiles.contains { $0.name == "movie-night" })
        await fake.clearCalls()
        #expect(await model.profiles.save(displayName: " movie NIGHT") == .exists(name: "movie-night"))
        #expect(await fake.calls.isEmpty)
        #expect(await model.profiles.save(displayName: "Movie night", overwrite: true) == .saved(name: "movie-night"))
        #expect(await fake.calls.contains("profiles.save movie-night overwrite=true"))
        #expect(await model.profiles.save(displayName: "   ") == .failed)
    }

    @Test func renameDeleteMove() async {
        let (model, _) = await loadedModel()
        #expect(await model.profiles.rename("work", to: "Office"))
        #expect(model.profiles.profiles.first { $0.name == "work" }?.title == "Office")
        #expect(await model.profiles.move("gaming", by: -2))
        #expect(model.profiles.profiles.map(\.name) == ["gaming", "evening", "work"])
        #expect(await model.profiles.delete("evening"))
        #expect(!model.profiles.profiles.contains { $0.name == "evening" })
        #expect(!(await model.profiles.delete("nope")))
        #expect(model.profiles.lastError?.code == .notFound)
    }

    @Test func readyMadeIsAddedWithoutChangingTheLights() async {
        let (model, fake) = await loadedModel()
        let before = model.devices.devices.map(\.source)
        await fake.clearCalls()
        #expect(await model.profiles.addReadyMade(["fireplace"]) == 1)
        #expect(model.profiles.profiles.contains { $0.name == "fireplace" && $0.title == "Fireplace" })
        #expect(!model.profiles.readyMadeNotAdded.contains { $0.name == "fireplace" })
        #expect(model.devices.devices.map(\.source) == before)
        #expect(await !fake.calls.contains { $0.hasPrefix("state.") || $0.hasPrefix("profiles.load") })
    }

    @Test func loadReportsDevicesThatDidNotTakeIt() async {
        let (model, fake) = await loadedModel()
        await fake.failDevice(Sample.mouseId, message: "asleep")
        let outcome = await model.profiles.load("evening")
        #expect(outcome.succeeded)
        #expect(outcome.notOnText == "Not on Virtual Mouse")
        #expect(model.profiles.isActive("evening"))
    }

    @Test func propertiesReadWriteAndLive() async {
        let (model, fake) = await loadedModel()
        #expect(await eventually { model.properties.values[Sample.mouseId]?["pointer.dpi"] == .number(1600) })
        let sections = model.properties.sections(Sample.mouseId)
        #expect(sections.map(\.kind) == [.pointer, .battery, .power, .lighting])
        let dpi = model.properties.entry(Sample.mouseId, "pointer.dpi")
        #expect(dpi?.title == "Pointer speed" && dpi?.displayValue == "1600 dpi" && dpi?.isReadOnly == false)
        let battery = model.properties.entry(Sample.mouseId, "battery.level")
        #expect(battery?.isReadOnly == true && battery?.displayValue == "67%")

        // A slider drag: shown at once, sent throttled, last value wins.
        await fake.clearCalls()
        for dpi in stride(from: 400.0, through: 3200, by: 400) {
            model.properties.drag(Sample.mouseId, "pointer.dpi", to: .number(dpi))
        }
        #expect(model.properties.values[Sample.mouseId]?["pointer.dpi"] == .number(3200))
        await model.properties.settle()
        let sets = await fake.calls.filter { $0.hasPrefix("properties.set") }
        #expect(sets.last == "properties.set \(Sample.mouseId) pointer.dpi=3200")
        #expect(sets.count < 8)

        // A read-only reading changes through property.changed.
        await fake.send(.propertyChanged(id: Sample.mouseId, values: ["battery.level": .number(12)]))
        #expect(await eventually { model.properties.entry(Sample.mouseId, "battery.level")?.displayValue == "12%" })
        #expect(model.attentionItems.contains { $0.title.contains("battery is low") })

        // A rejected write is put back.
        await model.properties.set(Sample.mouseId, "pointer.dpi", to: .number(99999))
        #expect(model.properties.lastError?.reason == "out_of_range")
        #expect(model.properties.values[Sample.mouseId]?["pointer.dpi"] == .number(3200))
    }

    @Test func unknownNotificationsAndDeviceErrors() async {
        let (model, fake) = await loadedModel()
        await fake.send(.deviceError(id: Sample.keyboardId, code: .deviceIO, message: "write timed out"))
        #expect(await eventually { model.devices.device(id: Sample.keyboardId)?.lastError == "write timed out" })
        var changed = Sample.devices[0]
        changed.name = "Renamed Keyboard"
        await fake.send(.deviceChanged(changed))
        #expect(await eventually { model.sidebar[1].items.contains { $0.title == "Renamed Keyboard" } })
        #expect(model.devices.device(id: Sample.keyboardId)?.lastError == nil)
    }

    @Test func diagnostics() async {
        let (model, _) = await loadedModel()
        await model.diagnostics.refresh()
        #expect(model.diagnostics.status?.mode == "run")
        #expect(model.diagnostics.summary(connected: true) == "Running, version 0.1.0 · 1 warning")
        #expect(model.diagnostics.changes.first?.deviceName == "Desk strip")
        #expect(model.diagnostics.changes.first?.who == "claude-code (AI tool)")
        await model.diagnostics.rescan()
        #expect(model.diagnostics.rescanMessage == "Nothing new was found.")
    }

    @Test func effectCatalogWords() async {
        let (model, _) = await loadedModel()
        #expect(await eventually { !model.effects.effects.isEmpty })
        #expect(model.effects.effects.first?.id == "static")
        #expect(model.effects.name("strobe") == "Strobe")
        #expect(model.effects.name("rainbow-wave") == "Rainbow wave")
        let settings = model.effects.settings("strobe")
        #expect(settings.map(\.title) == ["Colour", "Random colours", "Flash rate"])
        #expect(model.effects.settings("breathing").first { $0.id == "period_s" }?.isSpeed == true)
        #expect(model.effects.settings("rainbow-wave").first { $0.id == "direction" }?.options.map(\.label)
            == ["To the left", "To the right", "Upwards", "Downwards"])
        #expect(model.effects.grouped.map(\.title) == ["Simple", "Nature", "Moving", "More"])
        #expect(model.effects.startingParams("breathing", colour: "#123456")["color"] == .color("#123456"))
        #expect(model.effects.startingParams("fire", colour: "#123456")["colors"] == .colorList(["#ff1500", "#ff6a00", "#ffc23a"]))
    }
}

@Suite("Navigation and search")
@MainActor
struct NavigationTests {
    @Test func backAndForward() {
        let nav = NavigationModel()
        #expect(!nav.canGoBack && !nav.canGoForward)
        nav.select(.lighting)
        nav.select(.device("a"))
        nav.select(.device("a"))
        #expect(nav.canGoBack)
        nav.goBack()
        #expect(nav.selection == .lighting && nav.canGoForward)
        nav.goBack()
        #expect(nav.selection == .overview && !nav.canGoBack)
        nav.goForward()
        nav.select(.profiles)
        #expect(!nav.canGoForward)
    }

    @Test func removedPagesLeaveTheHistory() {
        let nav = NavigationModel()
        nav.select(.device("a"))
        nav.select(.lighting)
        nav.select(.device("b"))
        nav.reconcile(deviceIds: ["a"], hasLights: false)
        #expect(nav.selection == .overview)
        nav.goBack()
        #expect(nav.selection == .device("a"))
    }

    @Test func searchFindsBrightnessPages() async {
        let (model, _) = await loadedModel()
        #expect(await eventually { !model.effects.effects.isEmpty })
        model.searchText = "bright"
        let destinations = Set(model.searchResults.map(\.destination))
        #expect(destinations.contains(.lighting))
        #expect(destinations.contains(.overview))
        #expect(destinations.contains(.device(Sample.keyboardId)))
        #expect(model.sidebar.flatMap(\.items).allSatisfy { [.overview, .lighting].contains($0.destination) || $0.destination.isDevice })
        let result = model.searchResults[0]
        model.open(result)
        #expect(model.navigation.selection == result.destination)
        #expect(model.navigation.focusSection == result.section)
    }

    @Test func searchSettingsAndEffects() async {
        let (model, _) = await loadedModel()
        #expect(await eventually { !model.effects.effects.isEmpty && !model.profiles.profiles.isEmpty })
        let index = model.searchIndex
        let dpi = SearchIndex.query(index, "dpi")
        #expect(dpi.first?.title == "Pointer speed" && dpi.first?.destination == .device(Sample.mouseId))
        #expect(SearchIndex.query(index, "rainbow").first?.title == "Rainbow wave")
        #expect(SearchIndex.query(index, "evening").first?.kind == .profile)
        #expect(SearchIndex.query(index, "login").first?.destination == .general)
        #expect(SearchIndex.query(index, "colour").contains { $0.destination == .device(Sample.stripId) })
        #expect(SearchIndex.query(index, "zzzz").isEmpty)
        #expect(SearchIndex.query(index, "  ").isEmpty)
        #expect(SearchIndex.query(index, "a").count <= SearchIndex.maxResults)
    }
}

extension Destination {
    var isDevice: Bool {
        if case .device = self { return true }
        return false
    }
}

@Suite("Throttle")
@MainActor
struct ThrottleTests {
    @Test func lastValueAlwaysSentAndRateBounded() async {
        var sent: [Int] = []
        let throttle = LatestWinsThrottle(interval: .milliseconds(40))
        let start = ContinuousClock.now
        for i in 0..<20 {
            throttle.post { sent.append(i) }
            try? await Task.sleep(for: .milliseconds(5))
        }
        await throttle.settle()
        let elapsed = ContinuousClock.now - start
        #expect(sent.first == 0)
        #expect(sent.last == 19)
        #expect(sent.count <= Int(elapsed / .milliseconds(40)) + 2)
        #expect(sent == sent.sorted())
    }

    @Test func oneSendAtATime() async {
        var running = 0
        var maxRunning = 0
        let throttle = LatestWinsThrottle(interval: .milliseconds(1))
        for _ in 0..<10 {
            throttle.post {
                running += 1
                maxRunning = max(maxRunning, running)
                try? await Task.sleep(for: .milliseconds(10))
                running -= 1
            }
        }
        await throttle.settle()
        #expect(maxRunning == 1)
    }

    @Test func errorsAreReportedAndTheThrottleGoesOn() async {
        var errors = 0
        var sent = 0
        let throttle = LatestWinsThrottle(interval: .milliseconds(1)) { _ in errors += 1 }
        throttle.post { throw OrlumError.internalError("x") }
        await throttle.settle()
        throttle.post { sent += 1 }
        await throttle.settle()
        #expect(errors == 1 && sent == 1)
    }

    @Test func cancelPendingDropsTheWaitingValue() async {
        var sent: [Int] = []
        let throttle = LatestWinsThrottle(interval: .milliseconds(50))
        throttle.post { sent.append(1) }
        try? await Task.sleep(for: .milliseconds(5))
        throttle.post { sent.append(2) }
        throttle.cancelPending()
        await throttle.settle()
        #expect(sent == [1])
    }
}

@Suite("Settings")
@MainActor
struct SettingsTests {
    @Test func defaultsAndPersistence() throws {
        let name = "orlum.test.\(UUID().uuidString)"
        let defaults = try #require(UserDefaults(suiteName: name))
        defer { defaults.removePersistentDomain(forName: name) }
        let a = AppSettings(defaults: defaults)
        #expect(a.showInMenuBar)
        a.showInMenuBar = false
        a.rememberedLighting = RememberedLighting(activeProfile: nil, devices: ["k": RememberedLook(source: .off, brightness: 0.5)])
        let b = AppSettings(defaults: defaults)
        #expect(!b.showInMenuBar)
        #expect(b.rememberedLighting?.devices["k"]?.brightness == 0.5)
    }
}
