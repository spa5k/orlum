// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Testing
@testable import OrlumKit

@Suite("Endpoint")
struct EndpointTests {
    @Test func defaultAndInstancePaths() throws {
        #expect(try Endpoint.forInstance(nil, home: "/Users/a").path == "/Users/a/Library/Application Support/Orlum/orlum.sock")
        let dev = try Endpoint.forInstance("dev", home: "/Users/a")
        #expect(dev.path == "/Users/a/Library/Application Support/Orlum/orlum-dev.sock")
        #expect(dev.instance == "dev")
    }

    @Test func instanceFromEnvironment() throws {
        #expect(try Endpoint.fromEnvironment(["ORLUM_INSTANCE": "s1test"], home: "/h").path.hasSuffix("orlum-s1test.sock"))
        #expect(try Endpoint.fromEnvironment(["ORLUM_INSTANCE": ""], home: "/h").instance == nil)
        #expect(try Endpoint.fromEnvironment([:], home: "/h").instance == nil)
    }

    @Test func invalidInstances() {
        for bad in ["Dev", "a b", "", String(repeating: "a", count: 33), "../x", "dev_1"] {
            #expect(throws: OrlumError.self) { try Endpoint.validateInstance(bad) }
        }
        #expect(throws: Never.self) { try Endpoint.validateInstance("a-1") }
    }

    @Test func realHomeIsAbsolute() {
        #expect(Endpoint.realHomeDirectory().hasPrefix("/"))
    }
}

@Suite("ServiceControl", .serialized)
struct ServiceControlTests {
    /// A fake `orlumd` that logs its arguments and exits with `ORLUM_FAKE_<VERB>` or 0.
    private func fakeDaemon(installExit: Int32, startExit: Int32 = 0) throws -> (URL, URL) {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("orlumd-fake-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let log = dir.appendingPathComponent("log")
        let script = dir.appendingPathComponent("orlumd")
        try """
        #!/bin/sh
        echo "$@" >> "\(log.path)"
        case "$1" in
          install)
            if [ "$2" = "--force" ]; then exit 0; fi
            if [ \(installExit) -eq 9 ]; then
              echo '{"schema":"orlum.v1","ok":false,"error":{"code":"already_exists","message":"the agent is installed","hint":"use --force"}}' >&2
            fi
            exit \(installExit) ;;
          start) echo "starting" >&2; exit \(startExit) ;;
          stop) exit 3 ;;
        esac
        exit 1
        """.write(to: script, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: script.path)
        return (script, log)
    }

    private func calls(_ log: URL) -> [String] {
        ((try? String(contentsOf: log, encoding: .utf8)) ?? "").split(separator: "\n").map(String.init)
    }

    @Test func turnOnInstallsWhenNotInstalled() async throws {
        let (script, log) = try fakeDaemon(installExit: 0)
        let control = ServiceControl(daemonURL: script, home: "/nonexistent")
        let r = try await control.turnOn()
        #expect(r.succeeded && r.error == nil)
        #expect(calls(log) == ["install"])
    }

    @Test func turnOnStartsWhenTheAgentExists() async throws {
        let (script, log) = try fakeDaemon(installExit: 9)
        let control = ServiceControl(daemonURL: script, home: "/nonexistent")
        let r = try await control.turnOn()
        #expect(r.arguments == ["start"] && r.succeeded && r.stderr == "starting")
        #expect(calls(log) == ["install", "start"])
    }

    /// Writes an agent plist that runs `program` under a temporary home, and returns that home.
    private func homeWithAgent(running program: String) throws -> URL {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("home-\(UUID().uuidString)")
        let plist = ServiceControl(daemonURL: nil, home: home.path).agentPlistURL
        try FileManager.default.createDirectory(at: plist.deletingLastPathComponent(), withIntermediateDirectories: true)
        let data = try PropertyListSerialization.data(
            fromPropertyList: ["Label": ServiceControl.agentLabel, "ProgramArguments": [program, "run"]],
            format: .xml, options: 0)
        try data.write(to: plist)
        return home
    }

    @Test func turnOnRewritesAnAgentThatPointsAtAMovedApp() async throws {
        let (script, log) = try fakeDaemon(installExit: 9)
        let home = try homeWithAgent(running: "/Users/someone/Downloads/Orlum.app/Contents/Helpers/orlumd")
        let control = ServiceControl(daemonURL: script, home: home.path)
        #expect(control.agentProgram == "/Users/someone/Downloads/Orlum.app/Contents/Helpers/orlumd")
        #expect(control.agentPointsElsewhere)
        let r = try await control.turnOn()
        #expect(r.succeeded)
        #expect(calls(log) == ["install --force"])
    }

    @Test func turnOnKeepsAnAgentThatPointsAtThisApp() async throws {
        let (script, log) = try fakeDaemon(installExit: 9)
        let home = try homeWithAgent(running: script.path)
        let control = ServiceControl(daemonURL: script, home: home.path)
        #expect(!control.agentPointsElsewhere)
        _ = try await control.turnOn()
        #expect(calls(log) == ["install", "start"])
    }

    @Test func failuresCarryTheirErrorCode() async throws {
        let (script, _) = try fakeDaemon(installExit: 9)
        let control = ServiceControl(daemonURL: script, home: "/nonexistent")
        let install = try await control.install()
        #expect(install.exitCode == 9)
        #expect(install.error?.code == .alreadyExists)
        #expect(install.error?.message == "the agent is installed")
        #expect(install.error?.hint == "use --force")
        let stop = try await control.stop()
        #expect(stop.error?.code == .notFound)
        #expect(try await control.install(force: true).succeeded)
    }

    @Test func plainErrorAndHintLinesAreRead() {
        let r = ServiceCommandResult(arguments: ["start"], exitCode: 3,
                                     stderr: "error: the Orlum launchd agent is not installed\nhint: install it with `orlumd install`")
        #expect(r.error?.code == .notFound)
        #expect(r.error?.message == "the Orlum launchd agent is not installed")
        #expect(r.error?.hint == "install it with `orlumd install`")
    }

    @Test func missingDaemon() async {
        let control = ServiceControl(daemonURL: nil, home: "/nonexistent")
        do {
            _ = try await control.start()
            Issue.record("ran nothing")
        } catch let e as OrlumError {
            #expect(e.code == .notFound)
        } catch {
            Issue.record("unexpected \(error)")
        }
    }

    @Test func agentPlist() throws {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("home-\(UUID().uuidString)")
        let control = ServiceControl(daemonURL: nil, home: home.path)
        #expect(control.agentPlistURL.path.hasSuffix("Library/LaunchAgents/io.github.spa5k.orlum.daemon.plist"))
        #expect(!control.isAgentInstalled)
        try FileManager.default.createDirectory(at: control.agentPlistURL.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data().write(to: control.agentPlistURL)
        #expect(control.isAgentInstalled)
    }

    @Test func locateDaemonFromTheEnvironment() throws {
        let (script, _) = try fakeDaemon(installExit: 0)
        let found = ServiceControl.locateDaemon(bundle: .main, environment: ["ORLUM_DAEMON_PATH": script.path, "PATH": ""])
        #expect(found?.path == script.path)
        let viaPath = ServiceControl.locateDaemon(bundle: .main, environment: ["PATH": script.deletingLastPathComponent().path])
        #expect(viaPath?.path == script.path)
    }
}
