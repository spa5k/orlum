// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation
import Testing
@testable import OrlumKit

/// Decodes real payloads: CLI `--json` output of the Rust daemon code (`Fixtures/`, made with
/// `orlum --json --standalone --virtual ...`) and the examples of docs/protocol.md and docs/agents.md.
@Suite("Decoding")
struct DecodingTests {
    private func fixture(_ name: String) throws -> JSONValue {
        let url = try #require(Bundle.module.url(forResource: name, withExtension: "json", subdirectory: "Fixtures"))
        let envelope = try JSONDecoder().decode(JSONValue.self, from: Data(contentsOf: url))
        return try #require(envelope["data"])
    }

    private func decode<T: Decodable>(_ type: T.Type, _ json: String) throws -> T {
        try JSONDecoder().decode(T.self, from: Data(json.utf8))
    }

    @Test func devicesListFromTheVirtualDaemon() throws {
        let devices = try #require(fixture("devices.list")["devices"]).decode([DeviceSummary].self)
        #expect(devices.count == 9)
        let strip = try #require(devices.first { $0.id == "virtual:0000:0001:strip0" })
        #expect(strip.kind == .ledStrip)
        #expect(strip.zones.first?.resizable == ResizableRange(min: 1, max: 300))
        #expect(strip.caps.resizableZones)
        #expect(strip.driver == "virtual")
        let mouse = try #require(devices.first { $0.kind == .mouse })
        #expect(mouse.firmwareVersion == "1.2.0")
        let dpi = try #require(mouse.properties.first { $0.id == "pointer.dpi" })
        #expect(dpi.access == .readWrite && dpi.unit == .dpi && dpi.step == 400 && dpi.persistence == .device)
        let link = try #require(mouse.properties.first { $0.id == "connection.link" })
        #expect(link.type == .enumeration && link.volatile && link.options.count == 3)
        #expect(devices.contains { $0.kind == .system })
    }

    @Test func deviceDetailWithModeParamsAndLeds() throws {
        let detail = try #require(fixture("devices.get")["devices"]).decode([DeviceDetail].self)[0]
        #expect(detail.summary.name == "Virtual Keyboard")
        let breathing = try #require(detail.modeParams.first { $0.name == "Breathing" })
        #expect(breathing.params.speed == RangeSpec(start: 0, end: 100))
        #expect(breathing.params.colors == RangeSpec(start: 1, end: 2))
        #expect(detail.zoneLeds.first?.leds.first?.name == "Esc")
    }

    @Test func effectsWithEveryParamType() throws {
        let effects = try #require(fixture("effects.list")["effects"]).decode([EffectInfo].self)
        #expect(effects.count >= 18)
        let staticEffect = try #require(effects.first { $0.id == "static" })
        #expect(staticEffect.params.first?.kind == .color)
        #expect(staticEffect.params.first?.defaultValue == .color("#ffffff"))
        let wave = try #require(effects.first { $0.id == "rainbow-wave" })
        #expect(wave.params.contains { if case .enumeration(let o) = $0.kind { o.contains("right") } else { false } })
        #expect(wave.params.first { $0.key == "direction" }?.defaultValue == .string("right"))
        let gradient = try #require(effects.first { $0.id == "gradient" })
        let colors = try #require(gradient.params.first { $0.key == "colors" })
        #expect(colors.kind == .colorList(minLength: 2, maxLength: 8))
        #expect(colors.defaultValue == .colorList(["#ff0000", "#0000ff"]))
        let period = try #require(effects.first { $0.id == "breathing" }?.params.first { $0.key == "period_s" })
        if case .number(let lo, let hi, let step, _) = period.kind {
            #expect(lo == 0.5 && hi == 30 && step == 0.1)
        } else {
            Issue.record("period_s is not a number")
        }
        let bool = try decode(ParamSpec.self, #"{"key":"mirror","label":"Mirror","default":true,"type":"bool"}"#)
        #expect(bool.kind == .bool && bool.defaultValue == .bool(true))
    }

    @Test func stateWithNullSources() throws {
        let state = try fixture("state.get").decode(StateSnapshot.self)
        #expect(state.devices.count == 9)
        #expect(state.devices.allSatisfy { $0.source == nil && $0.brightness == 1 })
        #expect(state.activeProfile == nil)
    }

    @Test func sourceVariants() throws {
        #expect(try decode(Source.self, #"{"kind":"off"}"#) == .off)
        #expect(try decode(Source.self, ##"{"kind":"static","colors":["#ff0000","#00ff00"]}"##) == .staticColors(["#ff0000", "#00ff00"]))
        #expect(try decode(Source.self, #"{"kind":"hardware_mode","mode_name":"Wave","params":{"speed":3,"direction":"left"}}"#)
            == .hardwareMode(name: "Wave", params: ModeSettings(speed: 3, direction: .left)))
        #expect(try decode(Source.self, #"{"kind":"effect","effect_id":"rainbow-wave","params":{"period_s":4,"direction":"right"}}"#)
            == .effect(id: "rainbow-wave", params: ["period_s": .number(4), "direction": .string("right")]))
        #expect(try decode(Source.self, #"{"kind":"external"}"#) == .external)
        #expect(try decode(Source.self, #"{"kind":"hologram","depth":3}"#) == .unknown(kind: "hologram"))
        // Round trip.
        let s = Source.effect(id: "gradient", params: ["colors": .colorList(["#ff0000", "#0000ff"]), "speed": .number(0.5)])
        #expect(try JSONDecoder().decode(Source.self, from: JSONEncoder().encode(s)) == s)
    }

    @Test func mutationResultFromAgentsDoc() throws {
        let r = try decode(MutationResult.self, """
        {"devices":[{"id":"virtual:0000:0001:strip0","outcome":"applied"},
                    {"id":"virtual:0000:0002:kbd0","outcome":"failed","code":"device_io","message":"write failed"},
                    {"id":"x","outcome":"teleported"}]}
        """)
        #expect(r.anyTookEffect)
        #expect(r.failures.map(\.id) == ["virtual:0000:0002:kbd0"])
        #expect(r.failures.first?.code == .deviceIO)
        #expect(r.devices[2].outcome == .unknown("teleported"))
    }

    @Test func daemonStatusFromProtocolDoc() throws {
        let s = try decode(DaemonStatus.self, """
        {"daemon_version":"0.1.0","protocol":1,"pid":1234,"mode":"service","started_at":"2026-01-01T00:00:00Z","uptime_s":42,
         "instance":null,"data_dir":"C:\\\\ProgramData\\\\Orlum","log_dir":"C:\\\\ProgramData\\\\Orlum\\\\logs","scan":"complete",
         "devices":{"total":5,"by_status":{"ok":4,"error":1}},
         "clients":[{"name":"orlum-cli","kind":"cli","connected_at":"2026-01-01T00:00:40Z"}],
         "last_changes":[{"device_id":"virtual:0000:0000:strip","client":"mcp:claude-code","method":"state.set_color","at":"2026-01-01T00:00:41Z"}],
         "warnings":[{"code":"config_unknown_key","message":"...","hint":"..."}]}
        """)
        #expect(s.uptimeSeconds == 42 && s.devices.byStatus["error"] == 1)
        #expect(s.clients.first?.kind == .cli)
        #expect(s.lastChanges.first?.client == "mcp:claude-code")
        #expect(s.warnings.first?.hint == "...")
    }

    @Test func profilesWithPreviewAndLook() throws {
        let list = try decode([ProfileSummary].self, """
        [{"name":"evening","modified":"2026-01-01T00:00:00Z","device_count":2,"valid":true,"display_name":"Evening","icon":"moon","order":30,
          "preview":{"colors":["#ff8800","#000000"],"lights_on":true,"look":{"source":{"kind":"effect","effect_id":"candle","params":{}},"brightness":0.8}}},
         {"name":"broken","modified":"2026-01-01T00:00:00Z","valid":false,"error":"bad toml"}]
        """)
        #expect(list[0].title == "Evening")
        #expect(list[0].preview?.look?.source == .effect(id: "candle", params: [:]))
        #expect(list[1].title == "broken" && list[1].valid == false && list[1].preview == nil)
        let ready = try decode(ReadyMadeProfile.self, """
        {"name":"fireplace","display_name":"Fireplace","description":"Warm flames","icon":"fire","source":{"kind":"effect","effect_id":"fire","params":{}},"brightness":0.8}
        """)
        #expect(ready.displayName == "Fireplace" && ready.brightness == 0.8)
    }

    @Test func propertySpecFromProtocolDocAndValues() throws {
        let spec = try decode(PropertySpec.self, """
        {"id": "pointer.dpi", "group": "pointer", "label": "Pointer speed", "access": "read_write",
         "type": "number", "min": 400, "max": 6400, "step": 400, "unit": "dpi", "volatile": false, "persistence": "device"}
        """)
        #expect(spec.isWritable && spec.group == .pointer && spec.min == 400)
        let future = try decode(PropertySpec.self, #"{"id":"rgb.sync","group":"lighting","label":"Sync","access":"write_only","type":"slider","unit":"lux","persistence":"cloud"}"#)
        #expect(future.group == .unknown("lighting") && future.access == .unknown("write_only") && future.unit == .unknown("lux"))
        let props = try decode(DeviceProperties.self, """
        {"id":"m","values":{"pointer.dpi":1600,"battery.charging":false,"pointer.polling_rate_hz":"1000","x":"#00ff00"},
         "unavailable":["battery.level"],"last":{"battery.level":{"value":67,"at":"2026-01-01T00:00:00Z"}}}
        """)
        #expect(props.values["pointer.dpi"] == .number(1600))
        #expect(props.values["battery.charging"] == .bool(false))
        #expect(props.values["pointer.polling_rate_hz"] == .string("1000"))
        #expect(props.values["x"] == .color("#00ff00"))
        #expect(props.last["battery.level"]?.value == .number(67))
    }

    @Test func helloIgnoresUnknownFields() throws {
        let h = try decode(HelloResult.self, #"{"protocol":1,"daemon_version":"0.1.0","capabilities":["devices","scene_meta"],"future":{"a":1}}"#)
        #expect(h.has("scene_meta") && !h.has("hue"))
    }

    @Test func notifications() throws {
        let added = OrlumNotification.decode(method: "device.added", params: try JSONDecoder().decode(JSONValue.self, from: Data("""
        {"device":{"id":"virtual:0000:0004:mouse0","kind":"mouse","vendor":"Orlum","name":"Virtual Mouse","location":"l","status":"ok","zones":[],"min_frame_interval_ms":16}}
        """.utf8)))
        guard case .deviceAdded(let d)? = added else { Issue.record("not decoded"); return }
        #expect(d.kind == .mouse)
        let state = OrlumNotification.decode(method: "state.changed", params: .object([
            "id": .string("k"), "source": .object(["kind": .string("static"), "colors": .array([.string("#ff0000")])]), "brightness": .number(1),
        ]))
        #expect(state == .stateChanged(id: "k", source: .staticColors(["#ff0000"]), brightness: 1))
        #expect(OrlumNotification.decode(method: "state.changed", params: .object(["id": .string("k"), "source": .null, "brightness": .number(0.5)]))
            == .stateChanged(id: "k", source: nil, brightness: 0.5))
        #expect(OrlumNotification.decode(method: "profile.changed", params: .object(["name": .string("p"), "action": .string("updated")]))
            == .profileChanged(name: "p", action: .updated))
        #expect(OrlumNotification.decode(method: "property.changed", params: .object(["id": .string("m"), "values": .object(["pointer.dpi": .number(800)])]))
            == .propertyChanged(id: "m", values: ["pointer.dpi": .number(800)]))
        #expect(OrlumNotification.decode(method: "device.error", params: .object(["id": .string("m"), "code": .string("device_io"), "message": .string("x")]))
            == .deviceError(id: "m", code: .deviceIO, message: "x"))
        #expect(OrlumNotification.decode(method: "brand.new", params: .object([:])) == nil)
        #expect(OrlumNotification.decode(method: "device.added", params: .object(["device": .string("nonsense")])) == nil)
    }

    @Test func rpcErrorMapping() {
        let e = OrlumClient.error(from: .object([
            "code": .number(-32010), "message": .string("too many"),
            "data": .object(["code": .string("rate_limited"), "hint": .string("wait"), "retry_after_ms": .number(100)]),
        ]))
        #expect(e.code == .rateLimited && e.hint == "wait" && e.retryAfterMs == 100 && e.message == "too many")
        let unknown = OrlumClient.error(from: .object(["message": .string("?"), "data": .object(["code": .string("quantum_flux")])]))
        #expect(unknown.code == .unknown("quantum_flux") && unknown.code.exitCode == 1)
    }

    @Test func paramValuesEncodeAsUntypedJSON() throws {
        let values: [String: ParamValue] = ["a": .bool(true), "b": .number(1.5), "c": .color("#ff0000"), "d": .colorList(["#000000"]), "e": .string("left")]
        let json = try JSONValue.from(values)
        #expect(json["a"] == .bool(true))
        #expect(json["b"] == .number(1.5))
        #expect(json["c"] == .string("#ff0000"))
        #expect(json["d"] == .array([.string("#000000")]))
        #expect(json["e"] == .string("left"))
        // Whole numbers go out without a fraction, so u32 fields on the daemon accept them.
        let data = try JSONEncoder().encode(JSONValue.number(1))
        #expect(String(decoding: data, as: UTF8.self) == "1")
    }

    @Test func hexHelpers() {
        #expect(Hex.isStrictHex6("#A0b1c2"))
        #expect(!Hex.isStrictHex6("a0b1c2") && !Hex.isStrictHex6("#fff"))
        #expect(Hex.normalized("#F80") == "#ff8800")
        #expect(Hex.normalized("ff8800") == "#ff8800")
        #expect(Hex.normalized("red") == nil)
        #expect(Hex.string(red: 1, green: 0.5, blue: 0) == "#ff8000")
    }
}
