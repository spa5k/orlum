// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import Foundation

/// Options of ``OrlumClient/connect(to:options:)``.
public struct ClientOptions: Sendable {
    /// Name reported in `daemon.hello` (1 to 64 characters).
    public var clientName: String
    /// Kind reported in `daemon.hello`.
    public var clientKind: ClientKind
    /// The default per-request timeout.
    public var requestTimeout: Duration
    /// The protocol version offered.
    public var protocolVersion: Int

    /// The app's defaults: "Orlum UI", kind `ui`, 5 s timeout, protocol 1.
    public init(clientName: String = "Orlum UI", clientKind: ClientKind = .ui, requestTimeout: Duration = .seconds(5),
                protocolVersion: Int = 1) {
        self.clientName = clientName
        self.clientKind = clientKind
        self.requestTimeout = requestTimeout
        self.protocolVersion = protocolVersion
    }
}

/// One connection to the daemon: Unix socket, frames, JSON-RPC 2.0.
///
/// ``connect(to:options:)`` checks the server's user before anything is sent (design D5), then calls
/// `daemon.hello`. Requests may be issued concurrently; responses are matched by id. Notifications arrive in order
/// on ``notifications`` once ``subscribe(events:)`` was called; unknown ones are dropped.
public actor OrlumClient: OrlumAPI {
    private let socket: UnixSocket
    private let options: ClientOptions
    private var nextId: Int64 = 1
    private var pending: [Int64: CheckedContinuation<JSONValue, any Error>] = [:]
    private var timeouts: [Int64: Task<Void, Never>] = [:]
    private var closedError: OrlumError?
    private var closeWaiters: [CheckedContinuation<OrlumError, Never>] = []
    private var pump: Task<Void, Never>?
    private let notificationContinuation: AsyncStream<OrlumNotification>.Continuation

    /// Known notifications, in the order the daemon sent them. Finishes when the connection closes.
    public nonisolated let notifications: AsyncStream<OrlumNotification>

    /// The `daemon.hello` result.
    public private(set) var hello = HelloResult(daemonVersion: "", capabilities: [])

    /// The endpoint this client is connected to.
    public nonisolated let endpoint: Endpoint

    private init(socket: UnixSocket, endpoint: Endpoint, options: ClientOptions) {
        self.socket = socket
        self.endpoint = endpoint
        self.options = options
        (notifications, notificationContinuation) = AsyncStream.makeStream(bufferingPolicy: .bufferingNewest(1024))
    }

    /// Connects, checks the server's user, and performs `daemon.hello`.
    ///
    /// Throws `daemon_unavailable` when no daemon listens, `permission_denied` / `untrusted_server` when the socket is
    /// served by another user (nothing is sent then), or the daemon's error for `daemon.hello`.
    public static func connect(to endpoint: Endpoint, options: ClientOptions = ClientOptions()) async throws -> OrlumClient {
        let socket = try UnixSocket.connect(path: endpoint.path)
        do {
            try Trust.check(serverUID: try socket.peerUID())
        } catch {
            socket.shutdown()
            socket.close()
            throw error
        }
        let client = OrlumClient(socket: socket, endpoint: endpoint, options: options)
        await client.startReader()
        do {
            let hello: HelloResult = try await client.call("daemon.hello", [
                "protocol": .number(Double(options.protocolVersion)),
                "client": .object(["name": .string(options.clientName), "kind": .string(options.clientKind.wireName)]),
            ])
            await client.setHello(hello)
            return client
        } catch {
            await client.close()
            throw error
        }
    }

    private func setHello(_ value: HelloResult) {
        hello = value
    }

    /// True when the daemon advertised `capability` in `daemon.hello`.
    public func has(_ capability: String) -> Bool { hello.has(capability) }

    /// True until the connection is lost or closed.
    public var isConnected: Bool { closedError == nil }

    // MARK: Reader

    private enum ReaderEvent: Sendable {
        case frame(Data)
        case ended(OrlumError)
    }

    private func startReader() {
        let (events, continuation) = AsyncStream.makeStream(of: ReaderEvent.self)
        let socket = self.socket
        let thread = Thread {
            var decoder = FrameDecoder()
            var why = OrlumError.unavailable("the daemon closed the connection", reason: ErrorReason.closed)
            reading: while true {
                do {
                    let bytes = try socket.read(max: 64 * 1024)
                    if bytes.isEmpty { break reading }
                    decoder.append(bytes)
                    while let frame = try decoder.next() {
                        continuation.yield(.frame(frame))
                    }
                } catch let error as OrlumError {
                    why = error.code == .invalidParams
                        ? OrlumError(code: .internalError, message: "the daemon sent a bad frame: \(error.message)",
                                     reason: error.reason)
                        : error
                    break reading
                } catch {
                    why = .unavailable("lost the connection to the daemon: \(error)")
                    break reading
                }
            }
            continuation.yield(.ended(why))
            continuation.finish()
        }
        thread.name = "Orlum socket reader"
        thread.start()
        pump = Task { [weak self] in
            for await event in events {
                guard let self else { return }
                switch event {
                case .frame(let data): await self.dispatch(data)
                case .ended(let why): await self.finish(why)
                }
            }
        }
    }

    private func dispatch(_ data: Data) {
        guard let message = try? JSONDecoder().decode(JSONValue.self, from: data), case .object(let root) = message else {
            return
        }
        let id = root["id"].flatMap { $0 == .null ? nil : $0 }
        if id != nil || root["result"] != nil || root["error"] != nil {
            guard let number = id?.doubleValue else { return }
            let key = Int64(number)
            guard let continuation = pending.removeValue(forKey: key) else { return }
            timeouts.removeValue(forKey: key)?.cancel()
            if let error = root["error"], case .object = error {
                continuation.resume(throwing: Self.error(from: error))
            } else {
                continuation.resume(returning: root["result"] ?? .null)
            }
            return
        }
        guard let method = root["method"]?.stringValue else { return }
        if let notification = OrlumNotification.decode(method: method, params: root["params"] ?? .object([:])) {
            notificationContinuation.yield(notification)
        }
    }

    static func error(from value: JSONValue) -> OrlumError {
        let message = value["message"]?.stringValue ?? "daemon error"
        let data = value["data"]
        let retry = data?["retry_after_ms"]?.doubleValue.map { Int($0) }
        return OrlumError(code: ErrorCode(wireName: data?["code"]?.stringValue ?? "internal"),
                          message: message,
                          reason: data?["reason"]?.stringValue,
                          hint: data?["hint"]?.stringValue,
                          retryAfterMs: retry)
    }

    private func finish(_ why: OrlumError) {
        guard closedError == nil else { return }
        closedError = why
        socket.shutdown()
        socket.close()
        for (_, continuation) in pending { continuation.resume(throwing: why) }
        pending.removeAll()
        for (_, task) in timeouts { task.cancel() }
        timeouts.removeAll()
        notificationContinuation.finish()
        for waiter in closeWaiters { waiter.resume(returning: why) }
        closeWaiters.removeAll()
    }

    /// Closes the connection. Pending calls fail with `daemon_unavailable`.
    public func close() {
        guard closedError == nil else { return }
        // Wake the reader; it reports the end, which runs `finish`. Mark closed now so no more writes happen.
        let why = OrlumError.unavailable("the connection was closed by the app", reason: ErrorReason.closed)
        socket.shutdown()
        closedError = why
        for (_, continuation) in pending { continuation.resume(throwing: why) }
        pending.removeAll()
        for (_, task) in timeouts { task.cancel() }
        timeouts.removeAll()
        notificationContinuation.finish()
        for waiter in closeWaiters { waiter.resume(returning: why) }
        closeWaiters.removeAll()
        let pump = self.pump
        let socket = self.socket
        Task {
            await pump?.value
            socket.close()
        }
    }

    /// Waits until the connection ends and returns why.
    public func waitUntilClosed() async -> OrlumError {
        if let closedError { return closedError }
        return await withCheckedContinuation { closeWaiters.append($0) }
    }

    // MARK: Calls

    /// Calls `method` with `params` and decodes the result as `R`.
    public func call<R: Decodable & Sendable>(_ method: String, _ params: [String: JSONValue] = [:],
                                              timeout: Duration? = nil) async throws -> R {
        let result = try await callRaw(method, params, timeout: timeout)
        do {
            return try result.decode(R.self)
        } catch {
            throw OrlumError.internalError("malformed \(method) result from the daemon: \(error)")
        }
    }

    /// Calls `method` and returns the raw result.
    public func callRaw(_ method: String, _ params: [String: JSONValue] = [:], timeout: Duration? = nil) async throws -> JSONValue {
        if let closedError { throw closedError }
        let id = nextId
        nextId += 1
        let envelope: JSONValue = .object([
            "jsonrpc": .string("2.0"), "id": .number(Double(id)), "method": .string(method), "params": .object(params),
        ])
        let payload = try JSONEncoder().encode(envelope)
        let frame = try Framing.encode(payload)
        let limit = timeout ?? options.requestTimeout
        return try await withCheckedThrowingContinuation { continuation in
            pending[id] = continuation
            do {
                try socket.writeAll(frame)
            } catch {
                pending.removeValue(forKey: id)?.resume(throwing: error)
                return
            }
            timeouts[id] = Task { [weak self] in
                try? await Task.sleep(for: limit)
                guard !Task.isCancelled else { return }
                await self?.expire(id, method: method, after: limit)
            }
        }
    }

    private func expire(_ id: Int64, method: String, after limit: Duration) {
        timeouts.removeValue(forKey: id)
        guard let continuation = pending.removeValue(forKey: id) else { return }
        let ms = limit.components.seconds * 1000 + limit.components.attoseconds / 1_000_000_000_000_000
        continuation.resume(throwing: OrlumError.unavailable("the daemon did not answer \(method) within \(ms) ms",
                                                             reason: ErrorReason.timeout))
    }
}
