// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation

/// A notification from the daemon. Unknown notification names are dropped before they get here.
public enum OrlumNotification: Sendable, Hashable {
    case deviceAdded(DeviceSummary)
    case deviceChanged(DeviceSummary)
    case deviceRemoved(id: String)
    case deviceError(id: String, code: ErrorCode, message: String)
    case stateChanged(id: String, source: Source?, brightness: Double)
    case profileChanged(name: String, action: ProfileAction)
    /// Only the values that changed.
    case propertyChanged(id: String, values: [String: ParamValue])

    /// Every notification name the daemon sends.
    public static let allNames = [
        "device.added", "device.changed", "device.removed", "device.error", "state.changed", "profile.changed",
        "property.changed",
    ]

    /// The wire name.
    public var method: String {
        switch self {
        case .deviceAdded: "device.added"
        case .deviceChanged: "device.changed"
        case .deviceRemoved: "device.removed"
        case .deviceError: "device.error"
        case .stateChanged: "state.changed"
        case .profileChanged: "profile.changed"
        case .propertyChanged: "property.changed"
        }
    }

    /// Decodes a notification; nil for an unknown name or params that do not decode.
    public static func decode(method: String, params: JSONValue) -> OrlumNotification? {
        do {
            switch method {
            case "device.added":
                return .deviceAdded(try params["device"].orNull.decode(DeviceSummary.self))
            case "device.changed":
                return .deviceChanged(try params["device"].orNull.decode(DeviceSummary.self))
            case "device.removed":
                guard let id = params["id"]?.stringValue else { return nil }
                return .deviceRemoved(id: id)
            case "device.error":
                guard let id = params["id"]?.stringValue else { return nil }
                return .deviceError(id: id, code: ErrorCode(wireName: params["code"]?.stringValue ?? "internal"),
                                    message: params["message"]?.stringValue ?? "")
            case "state.changed":
                guard let id = params["id"]?.stringValue else { return nil }
                let source: Source? = switch params["source"] {
                case nil, .null?: nil
                case let value?: try value.decode(Source.self)
                }
                return .stateChanged(id: id, source: source, brightness: params["brightness"]?.doubleValue ?? 1)
            case "profile.changed":
                guard let name = params["name"]?.stringValue else { return nil }
                return .profileChanged(name: name, action: ProfileAction(wireName: params["action"]?.stringValue ?? ""))
            case "property.changed":
                guard let id = params["id"]?.stringValue else { return nil }
                let values = try params["values"].orNull.decode([String: ParamValue].self)
                return .propertyChanged(id: id, values: values)
            default:
                return nil
            }
        } catch {
            return nil
        }
    }
}

extension Optional where Wrapped == JSONValue {
    var orNull: JSONValue { self ?? .null }
}
