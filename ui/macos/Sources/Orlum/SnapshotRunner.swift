// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

#if DEBUG
import AppKit
import OrlumAppCore
import OrlumKit
import SwiftUI

/// Debug builds only: renders every page into PNGs and runs interaction checks, then quits.
///
/// - `--snapshot <dir>`: on the fake daemon (or the real one with `--live`), writes `<appearance>-<page>.png` for every
///   page and state, in light and dark.
/// - `--exercise <dir>` with `--live`: changes lights, profiles and a property through the app's model and checks
///   each with the `orlum` CLI (`ORLUM_CLI`), then waits for a change made from the CLI to show in the model. Writes
///   `exercise.log`.
@MainActor
enum SnapshotRunner {
    struct Options {
        var directory: URL
        var live: Bool
        var exercise: Bool
        var turnOn: Bool
        var reconnect: Bool
    }

    static func options() -> Options? {
        let args = CommandLine.arguments
        func value(_ flag: String) -> String? {
            guard let i = args.firstIndex(of: flag), i + 1 < args.count else { return nil }
            return args[i + 1]
        }
        let dir = value("--snapshot") ?? value("--exercise") ?? value("--turn-on-check") ?? value("--reconnect-check")
        guard let dir else { return nil }
        return Options(directory: URL(fileURLWithPath: dir), live: args.contains("--live") || args.contains("--turn-on-check") || args.contains("--reconnect-check"),
                       exercise: args.contains("--exercise"), turnOn: args.contains("--turn-on-check"),
                       reconnect: args.contains("--reconnect-check"))
    }

    static func runIfAsked(model: AppModel, router: DetailRouter) async {
        guard let options = options() else { return }
        try? FileManager.default.createDirectory(at: options.directory, withIntermediateDirectories: true)
        let runner = Runner(model: model, router: router, options: options)
        if options.reconnect {
            await runner.reconnectCheck()
        } else if options.turnOn {
            await runner.turnOnCheck()
        } else if options.exercise {
            await runner.exercise()
        } else {
            await runner.snapshots()
        }
        NSApp.terminate(nil)
    }
}

@MainActor
private final class Runner {
    let model: AppModel
    let router: DetailRouter
    let options: SnapshotRunner.Options
    var log: [String] = []

    init(model: AppModel, router: DetailRouter, options: SnapshotRunner.Options) {
        self.model = model
        self.router = router
        self.options = options
    }

    // MARK: Snapshots

    func snapshots() async {
        await waitLoaded()
        guard let window = await mainWindow() else { return say("no window") }
        window.setContentSize(NSSize(width: 880, height: 640))
        window.center()
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        await settle(0.5)
        say("active=\(NSApp.isActive) key=\(window.isKeyWindow)")
        for (name, appearance) in [("light", NSAppearance.Name.aqua), ("dark", .darkAqua)] {
            NSApp.appearance = NSAppearance(named: appearance)
            await settle(0.6)
            if model.isConnected {
                await connectedPages(prefix: name, window: window)
            } else {
                await shoot(window, "\(name)-turned-off", .overview)
                await shoot(window, "\(name)-turned-off-service", .service)
                await shoot(window, "\(name)-turned-off-general", .general)
            }
        }
        say("done")
        writeLog()
    }

    private func connectedPages(prefix: String, window: NSWindow) async {
        await shoot(window, "\(prefix)-overview", .overview)
        var seenKinds = Set<String>()
        for d in model.devices.devices {
            let key = options.live ? d.id : "\(d.kind.wireName)-\(d.status.wireName)"
            guard seenKinds.insert(key).inserted else { continue }
            await shoot(window, "\(prefix)-device-\(safe(options.live ? d.name : key))", .device(d.id))
        }
        if let mouse = model.devices.devices.first(where: { $0.kind == .mouse && $0.status == .ok }) {
            await shoot(window, "\(prefix)-about-device", .device(mouse.id), sub: [.aboutDevice(mouse.id)])
        }
        // Lighting with a colour, then with effects (this changes the lights of the daemon in use).
        await model.lighting.setColor("#1f5bff", for: .all)
        await shoot(window, "\(prefix)-lighting-colour", .lighting)
        await model.lighting.setEffect("rainbow-wave", params: model.effects.startingParams("rainbow-wave", colour: nil), for: .all)
        await shoot(window, "\(prefix)-lighting-effect", .lighting)
        await model.lighting.setEffect("gradient", params: model.effects.startingParams("gradient", colour: nil), for: .all)
        await shoot(window, "\(prefix)-lighting-effect-colours", .lighting)
        if let kb = model.devices.devices.first(where: { $0.kind == .keyboard && $0.status == .ok }), !kb.hardwareModes.isEmpty {
            await model.devices.loadDetail(id: kb.id)
            await model.lighting.setMode(kb.hardwareModes.last ?? "", for: .device(kb.id))
            await shoot(window, "\(prefix)-device-mode", .device(kb.id))
        }
        await model.lighting.setColor("#ff7a00", for: .all)
        await shoot(window, "\(prefix)-profiles", .profiles)
        await shoot(window, "\(prefix)-ready-made", .profiles, sub: [.readyMade])
        await shoot(window, "\(prefix)-general", .general)
        await shoot(window, "\(prefix)-service", .service, wait: 1.2)
        await shoot(window, "\(prefix)-about", .about)

        model.searchText = ProcessInfo.processInfo.environment["ORLUM_SNAPSHOT_SEARCH"] ?? "bright"
        await shoot(window, "\(prefix)-search", .overview)
        if let first = model.searchResults.first(where: { $0.destination != .overview }) {
            say("opening search result \(first.title) / \(first.subtitle ?? "") section=\(first.section ?? "-")")
            model.open(first)
            await settle(1.0)
            capture(window, "\(prefix)-search-opened")
        }
        model.searchText = ""

        window.setContentSize(NSSize(width: RootView.minimumSize.width, height: RootView.minimumSize.height))
        await shoot(window, "\(prefix)-min-overview", .overview)
        if let mouse = model.devices.devices.first(where: { $0.kind == .mouse && $0.status == .ok }) {
            await shoot(window, "\(prefix)-min-device", .device(mouse.id))
        }
        await shoot(window, "\(prefix)-min-lighting", .lighting)
        await shoot(window, "\(prefix)-min-service", .service, wait: 1.2)
        window.setContentSize(NSSize(width: 880, height: 640))

        if let fake = model.backend as? FakeOrlumBackend {
            await fake.setConnected(false)
            await shoot(window, "\(prefix)-turned-off", .overview)
            await fake.setConnected(true)
            await settle(0.8)
        }
    }

    private func shoot(_ window: NSWindow, _ name: String, _ destination: Destination, sub: [SubPage] = [], wait: Double = 0.8) async {
        model.navigation.select(destination)
        await settle(0.2)
        router.path = sub
        await settle(wait)
        capture(window, name)
    }

    private func capture(_ window: NSWindow, _ name: String) {
        if ProcessInfo.processInfo.environment["ORLUM_SNAPSHOT_SCREENCAPTURE"] == "1" {
            let url = options.directory.appendingPathComponent("\(name).png")
            let out = run("/usr/sbin/screencapture", ["-x", "-o", "-l\(window.windowNumber)", url.path])
            say("screencapture \(name): \(out.isEmpty ? "ok" : out)")
            return
        }
        guard let view = window.contentView?.superview ?? window.contentView else { return }
        view.layoutSubtreeIfNeeded()
        let rect = view.bounds
        guard let rep = view.bitmapImageRepForCachingDisplay(in: rect) else { return say("no bitmap for \(name)") }
        view.cacheDisplay(in: rect, to: rep)
        let url = options.directory.appendingPathComponent("\(name).png")
        do {
            try rep.representation(using: .png, properties: [:])?.write(to: url)
            say("wrote \(url.lastPathComponent)")
        } catch {
            say("could not write \(name): \(error)")
        }
    }

    // MARK: Interaction checks against the real daemon

    func exercise() async {
        await waitLoaded()
        guard model.isConnected else {
            say("FAIL not connected: \(model.problem?.title ?? "?")")
            return writeLog()
        }
        let l = model.lighting
        guard let strip = model.devices.devices.first(where: { $0.kind == .ledStrip && $0.status == .ok }) ?? l.devices(for: .all).first else {
            say("FAIL no device with lights")
            return writeLog()
        }
        say("device under test: \(strip.name) \(strip.id)")

        await l.setColor("#ff0000", for: .device(strip.id))
        await cliCheck("1 set colour", ["--json", "state", strip.id], expect: "#ff0000")

        await l.setEffect("rainbow-wave", params: model.effects.startingParams("rainbow-wave", colour: nil), for: .device(strip.id))
        var params = model.effects.params("rainbow-wave", current: [:])
        params["period_s"] = .number(2.5)
        for p in stride(from: 4.0, through: 2.5, by: -0.25) {
            params["period_s"] = .number(p)
            l.dragEffect("rainbow-wave", params: params, for: .device(strip.id))
            try? await Task.sleep(for: .milliseconds(5))
        }
        await l.settle()
        await cliCheck("2 effect and setting", ["--json", "state", strip.id], expect: "\"period_s\":2.5")

        await l.setColor("#00ff00", for: .all)
        await l.setBrightness(0.5, for: .all)
        await cliCheck("3 brightness", ["--json", "state", strip.id], expect: "\"brightness\":0.5")

        await l.setAllLights(false)
        await cliCheck("4a all lights off", ["--json", "state"], expect: "\"kind\":\"off\"")
        await l.setAllLights(true)
        await cliCheck("4b all lights on again", ["--json", "state", strip.id], expect: "#00ff00")

        let saved = await model.profiles.save(displayName: "UI check")
        say("5a save -> \(saved)")
        await cliCheck("5a profile saved", ["--json", "profile", "list"], expect: "ui-check")
        await l.setColor("#0000ff", for: .all)
        let loaded = await model.profiles.load("ui-check")
        say("5b load -> \(loaded)")
        await cliCheck("5b profile loaded", ["--json", "state", strip.id], expect: "#00ff00")
        let again = await model.profiles.save(displayName: "UI check")
        say("5c save again without overwrite -> \(again) (expected exists)")

        if let mouse = model.devices.devices.first(where: { d in d.summary.properties.contains { $0.id == "pointer.dpi" && $0.isWritable } }) {
            let spec = mouse.summary.properties.first { $0.id == "pointer.dpi" }
            let target = (spec?.max ?? 3200) >= 3200 ? 3200.0 : (spec?.min ?? 800)
            await model.properties.set(mouse.id, "pointer.dpi", to: .number(target))
            await cliCheck("6 pointer speed", ["--json", "prop", "get", mouse.id], expect: "\"pointer.dpi\":\(Int(target))")
        } else {
            say("6 SKIP no device with pointer.dpi")
        }

        // A change made from the CLI shows up in the app's model.
        let cli = ProcessInfo.processInfo.environment["ORLUM_CLI"] ?? "orlum"
        let out = run(cli, ["--json", "color", strip.id, "#123456"])
        say("7 CLI set colour: \(out.trimmingCharacters(in: .whitespacesAndNewlines))")
        var seen = false
        for _ in 0..<100 {
            if model.devices.device(id: strip.id)?.staticColor == "#123456" { seen = true; break }
            try? await Task.sleep(for: .milliseconds(50))
        }
        say(seen ? "PASS 7 the app's model shows the CLI's colour" : "FAIL 7 the app's model did not follow the CLI")

        _ = await model.profiles.delete("ui-check")
        await cliCheck("8 profile deleted", ["--json", "profile", "list"], expect: "ui-check", negate: true)
        say("done")
        writeLog()
    }

    /// "Turn On Orlum" end to end: no agent installed; runs the model's action and waits for the connection.
    func turnOnCheck() async {
        await settle(1.5)
        say("before: problem=\(model.problem?.title ?? "none") agentInstalled=\(model.agentInstalled) daemon=\(model.service?.daemonURL?.path ?? "nil")")
        await model.turnOnOrlum()
        say("after turnOn: serviceError=\(model.serviceError?.message ?? "none") agentInstalled=\(model.agentInstalled)")
        for _ in 0..<200 where !model.isLoaded {
            try? await Task.sleep(for: .milliseconds(100))
        }
        say(model.isConnected ? "PASS connected to \(model.hello?.daemonVersion ?? "?") with \(model.devices.devices.count) devices"
            : "FAIL not connected: \(model.problem?.title ?? "?")")
        if let window = await mainWindow() {
            NSApp.appearance = NSAppearance(named: .aqua)
            await shoot(window, "turn-on-connected", .overview)
        }
        say("done")
        writeLog()
    }

    /// The daemon stops and starts again while the app is open: the app shows the problem, then reconnects by itself.
    func reconnectCheck() async {
        await waitLoaded()
        say("start: connected=\(model.isConnected) devices=\(model.devices.devices.count)")
        say("READY: stop the daemon now")
        var sawDown = false
        for _ in 0..<600 {
            if !model.isConnected, !sawDown {
                sawDown = true
                say("disconnected: \(model.problem?.title ?? "?")")
                if let window = await mainWindow() { await shoot(window, "reconnect-down", .overview) }
            }
            if sawDown, model.isConnected, model.isLoaded {
                say("PASS reconnected by itself with \(model.devices.devices.count) devices")
                if let window = await mainWindow() { await shoot(window, "reconnect-up", .overview) }
                break
            }
            try? await Task.sleep(for: .milliseconds(100))
        }
        if !(sawDown && model.isConnected) { say("FAIL down=\(sawDown) connected=\(model.isConnected)") }
        say("done")
        writeLog()
    }

    private func cliCheck(_ step: String, _ args: [String], expect: String, negate: Bool = false) async {
        let cli = ProcessInfo.processInfo.environment["ORLUM_CLI"] ?? "orlum"
        var out = ""
        for _ in 0..<20 {
            out = run(cli, args).replacingOccurrences(of: " ", with: "")
            if out.contains(expect) != negate { break }
            try? await Task.sleep(for: .milliseconds(100))
        }
        let ok = out.contains(expect) != negate
        say("\(ok ? "PASS" : "FAIL") \(step): `orlum \(args.joined(separator: " "))` \(negate ? "lacks" : "has") \(expect)")
        if !ok { say("  output: \(out.prefix(600))") }
    }

    private func run(_ path: String, _ args: [String]) -> String {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: path)
        p.arguments = args
        let pipe = Pipe()
        p.standardOutput = pipe
        p.standardError = pipe
        do { try p.run() } catch { return "could not run \(path): \(error)" }
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        p.waitUntilExit()
        return String(decoding: data, as: UTF8.self)
    }

    // MARK: Plumbing

    private func waitLoaded() async {
        for _ in 0..<150 {
            if model.isLoaded, !model.effects.effects.isEmpty { break }
            if model.problem != nil, !(model.problem?.isWaiting ?? false), model.connection != .idle { break }
            try? await Task.sleep(for: .milliseconds(100))
        }
        await settle(0.5)
    }

    private func mainWindow() async -> NSWindow? {
        for _ in 0..<50 {
            if let w = NSApp.windows.first(where: { $0.isVisible && $0.contentView != nil && $0.styleMask.contains(.titled) }) { return w }
            try? await Task.sleep(for: .milliseconds(100))
        }
        return nil
    }

    private func settle(_ seconds: Double) async {
        try? await Task.sleep(for: .milliseconds(Int(seconds * 1000)))
    }

    private func safe(_ s: String) -> String {
        String(s.lowercased().map { $0.isLetter || $0.isNumber ? $0 : "-" })
    }

    private func say(_ line: String) {
        log.append(line)
        FileHandle.standardError.write(Data("[snapshot] \(line)\n".utf8))
    }

    private func writeLog() {
        let name = options.reconnect ? "reconnect.log" : options.turnOn ? "turn-on.log" : options.exercise ? "exercise.log" : "snapshot.log"
        try? log.joined(separator: "\n").write(to: options.directory.appendingPathComponent(name), atomically: true, encoding: .utf8)
    }
}
#endif
