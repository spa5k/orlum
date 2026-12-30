// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation

/// The daemon's methods the app uses, typed.
///
/// ``OrlumClient`` (one connection), ``Connection`` (the current connection, reconnecting) and the app's in-memory
/// fake implement it, so stores and previews never depend on a live daemon.
public protocol OrlumAPI: Sendable {
    /// `daemon.status`.
    func status() async throws -> DaemonStatus
    /// `devices.list`.
    func listDevices(selector: String?) async throws -> [DeviceSummary]
    /// `devices.get`: modes with their parameters and the lights of every zone.
    func device(id: String) async throws -> DeviceDetail
    /// `devices.rescan`.
    func rescan() async throws -> RescanResult
    /// `state.get`.
    func state(selector: String?) async throws -> StateSnapshot
    /// `state.set_color`. `color` takes any colour input of the daemon (`#rrggbb`, names, `2700k`, ...).
    func setColor(selector: String, color: String, brightness: Double?, wait: Bool?) async throws -> MutationResult
    /// `state.set_mode`.
    func setMode(selector: String, modeName: String, params: ModeSettings?, brightness: Double?, wait: Bool?) async throws -> MutationResult
    /// `state.set_effect`.
    func setEffect(selector: String, effectId: String, params: [String: ParamValue]?, brightness: Double?, wait: Bool?) async throws -> MutationResult
    /// `state.off`.
    func off(selector: String, wait: Bool?) async throws -> MutationResult
    /// `effects.list`.
    func effects() async throws -> [EffectInfo]
    /// `profiles.list`.
    func profiles() async throws -> [ProfileSummary]
    /// `profiles.load`.
    func loadProfile(name: String, wait: Bool?) async throws -> MutationResult
    /// `profiles.save`. Fails with `already_exists` when the profile exists and `overwrite` is false.
    func saveProfile(name: String, overwrite: Bool, selector: String?, displayName: String?, icon: String?, order: Int?) async throws -> ProfileSaveResult
    /// `profiles.delete`.
    func deleteProfile(name: String) async throws
    /// `profiles.set_meta`: returns the updated summary.
    func setProfileMeta(name: String, displayName: MetaField<String>, icon: MetaField<String>, order: MetaField<Int>) async throws -> ProfileSummary
    /// `profiles.ready_made`.
    func readyMadeProfiles() async throws -> [ReadyMadeProfile]
    /// `profiles.add`: saves ready-made profiles; the lights do not change.
    func addProfiles(names: [String], overwrite: Bool) async throws -> ProfileAddResult
    /// `events.subscribe`. nil subscribes to every event except volatile readings.
    func subscribe(events: [String]?) async throws -> SubscribeResult
    /// `properties.get`.
    func properties(selector: String?, ids: [String]?) async throws -> [DeviceProperties]
    /// `properties.set`.
    func setProperties(selector: String, values: [String: ParamValue]) async throws -> MutationResult
    /// `diagnostics.conflicts`.
    func conflicts() async throws -> ConflictsResult
}

extension OrlumAPI {
    /// `devices.list` for every device.
    public func listDevices() async throws -> [DeviceSummary] { try await listDevices(selector: nil) }
    /// `state.get` for every device.
    public func state() async throws -> StateSnapshot { try await state(selector: nil) }
    /// `state.set_color` without brightness or wait.
    public func setColor(selector: String, color: String, brightness: Double? = nil) async throws -> MutationResult {
        try await setColor(selector: selector, color: color, brightness: brightness, wait: nil)
    }
    /// `state.set_effect` without wait.
    public func setEffect(selector: String, effectId: String, params: [String: ParamValue]? = nil,
                          brightness: Double? = nil) async throws -> MutationResult {
        try await setEffect(selector: selector, effectId: effectId, params: params, brightness: brightness, wait: nil)
    }
    /// `state.set_mode` without wait.
    public func setMode(selector: String, modeName: String, params: ModeSettings? = nil,
                        brightness: Double? = nil) async throws -> MutationResult {
        try await setMode(selector: selector, modeName: modeName, params: params, brightness: brightness, wait: nil)
    }
    /// `state.off` without wait.
    public func off(selector: String) async throws -> MutationResult { try await off(selector: selector, wait: nil) }
    /// `profiles.load`, waiting for the devices.
    public func loadProfile(name: String) async throws -> MutationResult { try await loadProfile(name: name, wait: true) }
    /// `properties.set` for one property.
    public func setProperty(selector: String, id: String, value: ParamValue) async throws -> MutationResult {
        try await setProperties(selector: selector, values: [id: value])
    }
}

extension JSONValue {
    /// Builds an object from pairs, leaving out nil values.
    static func compact(_ pairs: [(String, JSONValue?)]) -> [String: JSONValue] {
        var o: [String: JSONValue] = [:]
        for (k, v) in pairs { if let v { o[k] = v } }
        return o
    }

    static func opt(_ s: String?) -> JSONValue? { s.map { .string($0) } }
    static func opt(_ d: Double?) -> JSONValue? { d.map { .number($0) } }
    static func opt(_ b: Bool?) -> JSONValue? { b.map { .bool($0) } }
    static func opt(_ i: Int?) -> JSONValue? { i.map { .number(Double($0)) } }
    static func strings(_ a: [String]?) -> JSONValue? { a.map { .array($0.map { .string($0) }) } }

    static func meta<T>(_ field: MetaField<T>, _ encode: (T) -> JSONValue) -> JSONValue? {
        switch field {
        case .unchanged: nil
        case .clear: .null
        case .set(let v): encode(v)
        }
    }
}

extension OrlumClient {
    public func status() async throws -> DaemonStatus { try await call("daemon.status") }

    public func listDevices(selector: String?) async throws -> [DeviceSummary] {
        struct R: Decodable, Sendable { var devices: [DeviceSummary] }
        let r: R = try await call("devices.list", JSONValue.compact([("selector", .opt(selector))]))
        return r.devices
    }

    public func device(id: String) async throws -> DeviceDetail {
        struct R: Decodable, Sendable { var device: DeviceDetail }
        let r: R = try await call("devices.get", ["id": .string(id)])
        return r.device
    }

    public func rescan() async throws -> RescanResult { try await call("devices.rescan", timeout: .seconds(30)) }

    public func state(selector: String?) async throws -> StateSnapshot {
        try await call("state.get", JSONValue.compact([("selector", .opt(selector))]))
    }

    public func setColor(selector: String, color: String, brightness: Double?, wait: Bool?) async throws -> MutationResult {
        try await call("state.set_color", JSONValue.compact([
            ("selector", .string(selector)), ("color", .string(color)), ("brightness", .opt(brightness)), ("wait", .opt(wait)),
        ]), timeout: Self.timeout(wait: wait))
    }

    public func setMode(selector: String, modeName: String, params: ModeSettings?, brightness: Double?, wait: Bool?) async throws -> MutationResult {
        let p = try params.map { try JSONValue.from($0) }
        return try await call("state.set_mode", JSONValue.compact([
            ("selector", .string(selector)), ("mode_name", .string(modeName)), ("params", p),
            ("brightness", .opt(brightness)), ("wait", .opt(wait)),
        ]), timeout: Self.timeout(wait: wait))
    }

    public func setEffect(selector: String, effectId: String, params: [String: ParamValue]?, brightness: Double?, wait: Bool?) async throws -> MutationResult {
        let p = try params.map { try JSONValue.from($0) }
        return try await call("state.set_effect", JSONValue.compact([
            ("selector", .string(selector)), ("effect_id", .string(effectId)), ("params", p),
            ("brightness", .opt(brightness)), ("wait", .opt(wait)),
        ]), timeout: Self.timeout(wait: wait))
    }

    public func off(selector: String, wait: Bool?) async throws -> MutationResult {
        try await call("state.off", JSONValue.compact([("selector", .string(selector)), ("wait", .opt(wait))]),
                       timeout: Self.timeout(wait: wait))
    }

    public func effects() async throws -> [EffectInfo] {
        struct R: Decodable, Sendable { var effects: [EffectInfo] }
        let r: R = try await call("effects.list")
        return r.effects
    }

    public func profiles() async throws -> [ProfileSummary] {
        struct R: Decodable, Sendable { var profiles: [ProfileSummary] }
        let r: R = try await call("profiles.list")
        return r.profiles
    }

    public func loadProfile(name: String, wait: Bool?) async throws -> MutationResult {
        try await call("profiles.load", JSONValue.compact([("name", .string(name)), ("wait", .opt(wait))]),
                       timeout: Self.timeout(wait: wait))
    }

    public func saveProfile(name: String, overwrite: Bool, selector: String?, displayName: String?, icon: String?,
                            order: Int?) async throws -> ProfileSaveResult {
        try await call("profiles.save", JSONValue.compact([
            ("name", .string(name)), ("overwrite", .bool(overwrite)), ("selector", .opt(selector)),
            ("display_name", .opt(displayName)), ("icon", .opt(icon)), ("order", .opt(order)),
        ]))
    }

    public func deleteProfile(name: String) async throws {
        _ = try await callRaw("profiles.delete", ["name": .string(name)])
    }

    public func setProfileMeta(name: String, displayName: MetaField<String>, icon: MetaField<String>,
                               order: MetaField<Int>) async throws -> ProfileSummary {
        try await call("profiles.set_meta", JSONValue.compact([
            ("name", .string(name)),
            ("display_name", JSONValue.meta(displayName) { .string($0) }),
            ("icon", JSONValue.meta(icon) { .string($0) }),
            ("order", JSONValue.meta(order) { .number(Double($0)) }),
        ]))
    }

    public func readyMadeProfiles() async throws -> [ReadyMadeProfile] {
        struct R: Decodable, Sendable { var profiles: [ReadyMadeProfile] }
        let r: R = try await call("profiles.ready_made")
        return r.profiles
    }

    public func addProfiles(names: [String], overwrite: Bool) async throws -> ProfileAddResult {
        try await call("profiles.add", ["names": .array(names.map { .string($0) }), "overwrite": .bool(overwrite)])
    }

    public func subscribe(events: [String]?) async throws -> SubscribeResult {
        try await call("events.subscribe", JSONValue.compact([("events", .strings(events))]))
    }

    public func properties(selector: String?, ids: [String]?) async throws -> [DeviceProperties] {
        struct R: Decodable, Sendable { var devices: [DeviceProperties] }
        let r: R = try await call("properties.get", JSONValue.compact([("selector", .opt(selector)), ("ids", .strings(ids))]))
        return r.devices
    }

    public func setProperties(selector: String, values: [String: ParamValue]) async throws -> MutationResult {
        try await call("properties.set", ["selector": .string(selector), "values": try JSONValue.from(values)])
    }

    public func conflicts() async throws -> ConflictsResult { try await call("diagnostics.conflicts") }

    /// Mutations that wait for the devices get longer than the default timeout.
    private static func timeout(wait: Bool?) -> Duration? { wait == true ? .seconds(15) : nil }
}
