// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Concurrent;
using System.Diagnostics.CodeAnalysis;
using System.IO.Pipes;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Win32.SafeHandles;

namespace Orlum.Client;

/// <summary>Options for <see cref="OrlumClient.ConnectAsync"/>.</summary>
public sealed record OrlumClientOptions
{
    /// <summary>Test instance; defaults to <c>ORLUM_INSTANCE</c> (null = the service pipe).</summary>
    public string? Instance { get; init; } = PipeName.InstanceFromEnvironment();

    /// <summary>Name reported in <c>daemon.hello</c>.</summary>
    public string ClientName { get; init; } = "Orlum UI";

    /// <summary>Kind reported in <c>daemon.hello</c> (see <see cref="ClientKinds"/>).</summary>
    public string ClientKind { get; init; } = ClientKinds.Ui;

    /// <summary>How long to keep retrying while the pipe is busy (Rust client default: 2 s).</summary>
    public TimeSpan ConnectTimeout { get; init; } = TimeSpan.FromSeconds(2);

    /// <summary>Per-request timeout (Rust client default: 5 s).</summary>
    public TimeSpan RequestTimeout { get; init; } = TimeSpan.FromSeconds(5);
}

/// <summary>
/// One connection to the Orlum daemon over its named pipe (design D3). Thread-safe: requests may be
/// issued concurrently; writes are serialized and one background reader demultiplexes responses (by id)
/// and notifications. <see cref="NotificationReceived"/> and <see cref="Disconnected"/> are raised on the
/// reader thread — marshal to the UI thread yourself (the app's ConnectionService does this).
/// </summary>
public sealed class OrlumClient : IAsyncDisposable, IDisposable
{
    public const int ProtocolVersion = 1;

    private readonly NamedPipeClientStream _pipe;
    private readonly TimeSpan _requestTimeout;
    [SuppressMessage("Usage", "CA2213", Justification = "SemaphoreSlim owns no OS handle unless AvailableWaitHandle is used; disposing it would make an in-flight CallRawAsync's Release() throw ObjectDisposedException.")]
    private readonly SemaphoreSlim _writeLock = new(1, 1);
    private readonly ConcurrentDictionary<long, TaskCompletionSource<JsonElement>> _pending = new();
    private readonly CancellationTokenSource _cts = new();
    private long _nextId;
    private Task? _reader;
    private OrlumException? _closed;
    private int _disconnectRaised;
    private bool _disposed;

    private OrlumClient(NamedPipeClientStream pipe, string? instance, TimeSpan requestTimeout)
    {
        _pipe = pipe;
        Instance = instance;
        _requestTimeout = requestTimeout;
    }

    /// <summary>The test instance this client is connected to (null = the service).</summary>
    public string? Instance { get; }

    /// <summary>Result of the <c>daemon.hello</c> handshake.</summary>
    public HelloResult Hello { get; private set; } = new();

    /// <summary>Capabilities advertised by the daemon in <c>daemon.hello</c>.</summary>
    public IReadOnlyList<string> Capabilities => Hello.Capabilities;

    /// <summary>Event names confirmed by the most recent <see cref="SubscribeAsync"/> call on this connection.</summary>
    public IReadOnlyList<string> SubscribedEvents { get; private set; } = [];

    /// <summary>True until the connection is lost or disposed.</summary>
    public bool IsConnected => _closed is null && !_disposed;

    /// <summary>Raised on the reader thread for every known notification (unknown ones are ignored).</summary>
    public event EventHandler<OrlumNotification>? NotificationReceived;

    /// <summary>Raised once, on the reader thread, when the connection is lost (not when disposed by the owner).</summary>
    public event EventHandler<OrlumException>? Disconnected;

    /// <summary>Whether the daemon advertised a capability group in <c>daemon.hello</c> (e.g. <c>state.effect</c>).</summary>
    public bool HasCapability(string name) => Hello.Capabilities.Contains(name);

    /// <summary>
    /// Open the pipe, verify the server (<see cref="PipeTrust.Verify"/>) before sending anything, then perform
    /// <c>daemon.hello</c>. Call <see cref="SubscribeAsync"/> afterwards to receive notifications.
    /// Throws <see cref="OrlumException"/> (daemon_unavailable, permission_denied/untrusted_server, ...).
    /// </summary>
    public static async Task<OrlumClient> ConnectAsync(OrlumClientOptions? options = null, CancellationToken ct = default)
    {
        options ??= new OrlumClientOptions();
        if (options.Instance is not null)
        {
            PipeName.ValidateInstance(options.Instance);
        }
        if (!OperatingSystem.IsWindows())
        {
            throw OrlumException.Unavailable("the Orlum service is only available on Windows");
        }
        var pipe = await OpenAsync(options.Instance, options.ConnectTimeout, ct).ConfigureAwait(false);
        var client = new OrlumClient(pipe, options.Instance, options.RequestTimeout);
        try
        {
            // The reader outlives this connect call, so it must not stop when the caller's token fires.
            client._reader = Task.Run(client.ReaderLoopAsync, CancellationToken.None);
            client.Hello = await client.CallAsync<HelloResult>("daemon.hello",
                new HelloParams(ProtocolVersion, new HelloClient(options.ClientName, options.ClientKind)), ct).ConfigureAwait(false);
            return client;
        }
        catch
        {
            await client.DisposeAsync().ConfigureAwait(false);
            throw;
        }
    }

    [System.Runtime.Versioning.SupportedOSPlatform("windows")]
    private static async Task<NamedPipeClientStream> OpenAsync(string? instance, TimeSpan connectTimeout, CancellationToken ct)
    {
        var name = PipeName.For(instance);
        var deadline = DateTime.UtcNow + connectTimeout;
        while (true)
        {
            ct.ThrowIfCancellationRequested();
            using var handle = Native.CreateFileW(name, Native.GENERIC_READ | Native.GENERIC_WRITE, 0, IntPtr.Zero, Native.OPEN_EXISTING,
                Native.FILE_FLAG_OVERLAPPED | Native.SECURITY_SQOS_PRESENT | Native.SECURITY_IDENTIFICATION, IntPtr.Zero);
            if (!handle.IsInvalid)
            {
                SafePipeHandle? pipeHandle = null;
                try
                {
                    pipeHandle = new SafePipeHandle(handle.DangerousGetHandle(), ownsHandle: true);
                    handle.SetHandleAsInvalid(); // ownership moved to pipeHandle
                    PipeTrust.Verify(pipeHandle, instance);
                    var stream = new NamedPipeClientStream(PipeDirection.InOut, isAsync: true, isConnected: true, pipeHandle);
                    pipeHandle = null; // ownership moved to stream
                    return stream;
                }
                finally
                {
                    pipeHandle?.Dispose(); // verification failed: close without sending anything
                }
            }
            var err = Marshal.GetLastPInvokeError();
            switch (err)
            {
                case Native.ERROR_PIPE_BUSY:
                    if (DateTime.UtcNow >= deadline)
                    {
                        throw OrlumException.Unavailable(
                            $"the daemon pipe {name} stayed busy for {(int)connectTimeout.TotalMilliseconds} ms",
                            ErrorReasons.Busy, "the daemon is overloaded; retry in a moment");
                    }
                    await Task.Delay(50, ct).ConfigureAwait(false);
                    continue;
                case Native.ERROR_FILE_NOT_FOUND:
                    throw OrlumException.Unavailable($"the Orlum daemon is not running (no pipe {name})",
                        hint: ServiceQuery.UnavailableHint(instance));
                case Native.ERROR_ACCESS_DENIED:
                    throw new OrlumException(ErrorCodes.PermissionDenied, $"access to the daemon pipe {name} was denied",
                        hint: "the service only accepts interactive users; run from an interactive session");
                default:
                    throw OrlumException.Unavailable(
                        $"cannot open the daemon pipe {name}: {Marshal.GetPInvokeErrorMessage(err)}",
                        hint: ServiceQuery.UnavailableHint(instance));
            }
        }
    }

    // ------------------------------------------------------------------ typed methods

    public Task<StatusResult> GetStatusAsync(CancellationToken ct = default)
        => CallAsync<StatusResult>("daemon.status", new { }, ct);

    /// <summary><c>devices.list</c>. <paramref name="waitScan"/> waits for the initial scan.</summary>
    public async Task<IReadOnlyList<DeviceSummary>> ListDevicesAsync(string? selector = null, bool? waitScan = null, CancellationToken ct = default)
        => (await CallAsync<DevicesListResult>("devices.list", new { selector, wait_scan = waitScan }, ct).ConfigureAwait(false)).Devices;

    /// <summary><c>devices.get</c>: full details incl. <see cref="DeviceDetail.ModeParams"/> and LED lists.</summary>
    public async Task<DeviceDetail> GetDeviceAsync(string id, CancellationToken ct = default)
        => (await CallAsync<DevicesGetResult>("devices.get", new { id }, ct).ConfigureAwait(false)).Device;

    public Task<DevicesRescanResult> RescanAsync(CancellationToken ct = default)
        => CallAsync<DevicesRescanResult>("devices.rescan", new { }, ct);

    public Task<StateGetResult> GetStateAsync(string? selector = null, CancellationToken ct = default)
        => CallAsync<StateGetResult>("state.get", new { selector }, ct);

    /// <summary><c>state.set_color</c>. <paramref name="color"/> accepts any colour input (#rrggbb, names, 2700k, ...).</summary>
    public Task<MutationResult> SetColorAsync(string selector, string color, float? brightness = null, bool? wait = null, CancellationToken ct = default)
        => CallAsync<MutationResult>("state.set_color", new { selector, color, brightness, wait }, ct);

    public Task<MutationResult> SetModeAsync(string selector, string modeName, ModeSettings? parameters = null, float? brightness = null, bool? wait = null, CancellationToken ct = default)
        => CallAsync<MutationResult>("state.set_mode", new { selector, mode_name = modeName, @params = parameters, brightness, wait }, ct);

    /// <summary>
    /// <c>state.set_effect</c>. Parameter values may be <c>bool</c>, <c>double</c>, a <c>"#rrggbb"</c> string,
    /// a <c>string[]</c> of colours, an enum string, or a <see cref="JsonElement"/>/<see cref="JsonNode"/>.
    /// </summary>
    public Task<MutationResult> SetEffectAsync(string selector, string effectId, IReadOnlyDictionary<string, object?>? parameters = null, float? brightness = null, bool? wait = null, CancellationToken ct = default)
        => CallAsync<MutationResult>("state.set_effect", new { selector, effect_id = effectId, @params = parameters, brightness, wait }, ct);

    public Task<MutationResult> OffAsync(string selector, bool? wait = null, CancellationToken ct = default)
        => CallAsync<MutationResult>("state.off", new { selector, wait }, ct);

    public async Task<IReadOnlyList<EffectInfo>> ListEffectsAsync(CancellationToken ct = default)
        => (await CallAsync<EffectsListResult>("effects.list", new { }, ct).ConfigureAwait(false)).Effects;

    public async Task<IReadOnlyList<ProfileSummary>> ListProfilesAsync(CancellationToken ct = default)
        => (await CallAsync<ProfilesListResult>("profiles.list", new { }, ct).ConfigureAwait(false)).Profiles;

    /// <summary>The looks that come with Orlum (requires <see cref="Client.Capabilities.ReadyMadeProfiles"/>).</summary>
    public async Task<IReadOnlyList<ReadyMadeProfile>> ListReadyMadeProfilesAsync(CancellationToken ct = default)
        => (await CallAsync<ProfilesReadyMadeResult>("profiles.ready_made", new { }, ct).ConfigureAwait(false)).Profiles;

    /// <summary>
    /// Save ready-made profiles by name (requires <see cref="Client.Capabilities.ReadyMadeProfiles"/>). No light changes;
    /// profiles that exist are kept.
    /// </summary>
    public Task<ProfilesAddResult> AddProfilesAsync(IEnumerable<string> names, CancellationToken ct = default)
        => CallAsync<ProfilesAddResult>("profiles.add", new { names = names.ToArray(), overwrite = false }, ct);

    public Task<MutationResult> LoadProfileAsync(string name, bool? wait = null, CancellationToken ct = default)
        => CallAsync<MutationResult>("profiles.load", new { name, wait }, ct);

    /// <summary>
    /// <c>profiles.save</c>. Fails with <c>already_exists</c> when the name exists and <paramref name="overwrite"/> is false.
    /// Optional metadata fields (<paramref name="displayName"/>, <paramref name="icon"/>, <paramref name="order"/>) require
    /// the <c>scene_meta</c> capability; when omitted on overwrite, stored metadata is preserved.
    /// </summary>
    public Task<ProfilesSaveResult> SaveProfileAsync(
        string name,
        bool overwrite,
        string? selector = null,
        string? displayName = null,
        string? icon = null,
        int? order = null,
        CancellationToken ct = default)
        => CallAsync<ProfilesSaveResult>("profiles.save",
            new { name, overwrite, selector, display_name = displayName, icon, order }, ct);

    /// <summary>
    /// <c>profiles.set_meta</c> (requires <see cref="Client.Capabilities.ProfileMeta"/>): update profile metadata
    /// without changing saved sources or <c>active_profile</c>. Each field is three-state:
    /// <see cref="MetaField{T}.Unchanged"/> leaves it alone, <see cref="MetaField{T}.Clear"/> clears it, and
    /// <see cref="MetaField{T}.Set"/> sets a new value.
    /// </summary>
    public Task<ProfileSummary> SetProfileMetaAsync(
        string name,
        MetaField<string> displayName = default,
        MetaField<string> icon = default,
        MetaField<int> order = default,
        CancellationToken ct = default)
    {
        var p = new JsonObject { ["name"] = name };
        if (displayName.IsSpecified)
        {
            p["display_name"] = displayName.IsClear ? null : JsonValue.Create(displayName.Value);
        }
        if (icon.IsSpecified)
        {
            p["icon"] = icon.IsClear ? null : JsonValue.Create(icon.Value);
        }
        if (order.IsSpecified)
        {
            p["order"] = order.IsClear ? null : JsonValue.Create(order.Value);
        }
        return CallAsync<ProfileSummary>("profiles.set_meta", p, ct);
    }

    public Task DeleteProfileAsync(string name, CancellationToken ct = default)
        => CallAsync<JsonElement>("profiles.delete", new { name }, ct);

    /// <summary>
    /// <c>properties.get</c> (requires <see cref="Client.Capabilities.Properties"/>): read non-lighting property
    /// values without changing any device.
    /// </summary>
    public Task<PropertiesGetResult> GetPropertiesAsync(
        string? selector = null,
        IEnumerable<string>? ids = null,
        CancellationToken ct = default)
        => CallAsync<PropertiesGetResult>("properties.get", new { selector, ids = ids?.ToArray() }, ct);

    /// <summary>
    /// <c>properties.set</c> (requires <see cref="Client.Capabilities.Properties"/>): write one or more
    /// non-lighting properties (all-or-nothing per device). Values may be <c>bool</c>, <c>double</c>/<c>int</c>,
    /// a <c>string</c>, or a <see cref="JsonElement"/>/<see cref="JsonNode"/>.
    /// </summary>
    public Task<MutationResult> SetPropertiesAsync(
        string selector,
        IReadOnlyDictionary<string, object?> values,
        CancellationToken ct = default)
        => CallAsync<MutationResult>("properties.set", new { selector, values }, ct);

    /// <summary>Convenience wrapper over <see cref="SetPropertiesAsync"/> for changing a single property.</summary>
    public Task<MutationResult> SetPropertyAsync(
        string selector,
        string propertyId,
        object? value,
        CancellationToken ct = default)
        => SetPropertiesAsync(selector, new Dictionary<string, object?> { [propertyId] = value }, ct);

    public Task<ConflictsResult> GetConflictsAsync(CancellationToken ct = default)
        => CallAsync<ConflictsResult>("diagnostics.conflicts", new { }, ct);

    /// <summary><c>packs.list</c>: the protocol packs added to this PC, one being tried out first.</summary>
    public Task<PacksListResult> ListPacksAsync(CancellationToken ct = default)
        => CallAsync<PacksListResult>("packs.list", new { }, ct);

    /// <summary>
    /// <c>events.subscribe</c> (null = all non-volatile events; name <see cref="EventNames.PropertyChanged"/>
    /// explicitly to opt in to volatile readings). May be called repeatedly on the same connection to replace
    /// the active event list. Attach <see cref="NotificationReceived"/> first.
    /// </summary>
    public async Task<SubscribeResult> SubscribeAsync(IEnumerable<string>? events = null, CancellationToken ct = default)
    {
        var result = await CallAsync<SubscribeResult>("events.subscribe", new { events = events?.ToArray() }, ct).ConfigureAwait(false);
        SubscribedEvents = result.Subscribed;
        return result;
    }

    // ------------------------------------------------------------------ JSON-RPC core

    /// <summary>Generic JSON-RPC call. <paramref name="parameters"/> is serialized with <see cref="OrlumJson.Options"/>.</summary>
    public async Task<T> CallAsync<T>(string method, object? parameters, CancellationToken ct = default)
    {
        var result = await CallRawAsync(method, parameters, ct).ConfigureAwait(false);
        if (typeof(T) == typeof(JsonElement))
        {
            return (T)(object)result;
        }
        try
        {
            return result.Deserialize<T>(OrlumJson.Options)
                ?? throw new OrlumException(ErrorCodes.Internal, $"empty {method} result from the daemon");
        }
        catch (JsonException e)
        {
            throw new OrlumException(ErrorCodes.Internal, $"malformed {method} result from the daemon: {e.Message}", inner: e);
        }
    }

    private async Task<JsonElement> CallRawAsync(string method, object? parameters, CancellationToken ct)
    {
        ObjectDisposedException.ThrowIf(_disposed, this);
        if (_closed is not null)
        {
            throw _closed;
        }
        var id = Interlocked.Increment(ref _nextId);
        var envelope = new JsonObject
        {
            ["jsonrpc"] = "2.0",
            ["id"] = id,
            ["method"] = method,
            ["params"] = parameters is JsonNode node
                ? node.DeepClone()
                : JsonSerializer.SerializeToNode(parameters ?? new { }, OrlumJson.Options),
        };
        var bytes = JsonSerializer.SerializeToUtf8Bytes(envelope, OrlumJson.Options);
        if (bytes.Length > Framing.MaxFrame)
        {
            throw new OrlumException(ErrorCodes.InvalidParams,
                $"{method} request is {bytes.Length} bytes, over the {Framing.MaxFrame}-byte frame limit", ErrorReasons.FrameTooLarge);
        }

        var tcs = new TaskCompletionSource<JsonElement>(TaskCreationOptions.RunContinuationsAsynchronously);
        _pending[id] = tcs;
        using var timeout = CancellationTokenSource.CreateLinkedTokenSource(ct);
        timeout.CancelAfter(_requestTimeout);
        try
        {
            if (_closed is not null)
            {
                throw _closed;
            }
            await _writeLock.WaitAsync(timeout.Token).ConfigureAwait(false);
            try
            {
                await Framing.WriteFrameAsync(_pipe, bytes, timeout.Token).ConfigureAwait(false);
            }
            catch (IOException e)
            {
                throw _closed ?? OrlumException.Unavailable($"lost the connection to the daemon: {e.Message}", inner: e);
            }
            catch (ObjectDisposedException e)
            {
                throw _closed ?? OrlumException.Unavailable("the connection to the daemon was closed", inner: e);
            }
            finally
            {
                _writeLock.Release();
            }
            return await tcs.Task.WaitAsync(timeout.Token).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (!ct.IsCancellationRequested)
        {
            throw OrlumException.Unavailable(
                $"the daemon did not answer {method} within {(int)_requestTimeout.TotalMilliseconds} ms", ErrorReasons.Timeout);
        }
        finally
        {
            _pending.TryRemove(id, out _);
        }
    }

    private async Task ReaderLoopAsync()
    {
        OrlumException why;
        try
        {
            while (true)
            {
                var frame = await Framing.ReadFrameAsync(_pipe, _cts.Token).ConfigureAwait(false);
                if (frame is null)
                {
                    why = OrlumException.Unavailable("the daemon closed the connection");
                    break;
                }
                Dispatch(frame);
            }
        }
        catch (OrlumException e) when (e.Reason == ErrorReasons.FrameTooLarge)
        {
            why = new OrlumException(ErrorCodes.Internal, $"the daemon sent an oversized frame: {e.Message}", ErrorReasons.FrameTooLarge);
        }
        catch (Exception e)
        {
            why = OrlumException.Unavailable($"lost the connection to the daemon: {e.Message}", inner: e);
        }
        Close(why);
    }

    private void Close(OrlumException why)
    {
        Interlocked.CompareExchange(ref _closed, why, null);
        var closed = _closed!;
        foreach (var kv in _pending)
        {
            if (_pending.TryRemove(kv.Key, out var tcs))
            {
                tcs.TrySetException(closed);
            }
        }
        try
        {
            _pipe.Dispose();
        }
        catch
        {
            // ignore
        }
        if (!_disposed && Interlocked.Exchange(ref _disconnectRaised, 1) == 0)
        {
            try
            {
                Disconnected?.Invoke(this, closed);
            }
            catch
            {
                // handler failures must not kill the reader
            }
        }
    }

    private void Dispatch(byte[] frame)
    {
        JsonDocument doc;
        try
        {
            doc = JsonDocument.Parse(frame);
        }
        catch (JsonException)
        {
            return; // undecodable frame: ignore, like the Rust client
        }
        using (doc)
        {
            var root = doc.RootElement;
            if (root.ValueKind != JsonValueKind.Object)
            {
                return;
            }
            var hasId = root.TryGetProperty("id", out var idEl) && idEl.ValueKind != JsonValueKind.Null;
            var isResponse = hasId || root.TryGetProperty("result", out _) || root.TryGetProperty("error", out _);
            if (isResponse)
            {
                if (!hasId || idEl.ValueKind != JsonValueKind.Number || !idEl.TryGetInt64(out var id))
                {
                    return;
                }
                if (!_pending.TryRemove(id, out var tcs))
                {
                    return;
                }
                if (root.TryGetProperty("error", out var err) && err.ValueKind == JsonValueKind.Object)
                {
                    tcs.TrySetException(FromRpcError(err));
                }
                else
                {
                    tcs.TrySetResult(root.TryGetProperty("result", out var res) ? res.Clone() : default);
                }
                return;
            }
            if (!root.TryGetProperty("method", out var m) || m.ValueKind != JsonValueKind.String)
            {
                return;
            }
            var p = root.TryGetProperty("params", out var pe) ? pe : default;
            OrlumNotification? n;
            try
            {
                n = DecodeNotification(m.GetString()!, p);
            }
            catch (Exception)
            {
                n = null; // undecodable: skip
            }
            if (n is null)
            {
                return;
            }
            try
            {
                NotificationReceived?.Invoke(this, n);
            }
            catch
            {
                // handler failures must not kill the reader
            }
        }
    }

    private static OrlumNotification? DecodeNotification(string method, JsonElement p)
    {
        var o = OrlumJson.Options;
        string Str(string key) => p.TryGetProperty(key, out var v) && v.ValueKind == JsonValueKind.String ? v.GetString()! : "";
        return method switch
        {
            EventNames.DeviceAdded => new DeviceAddedNotification(p.GetProperty("device").Deserialize<DeviceSummary>(o)!),
            EventNames.DeviceChanged => new DeviceChangedNotification(p.GetProperty("device").Deserialize<DeviceSummary>(o)!),
            EventNames.DeviceRemoved => new DeviceRemovedNotification(Str("id")),
            EventNames.DeviceError => new DeviceErrorNotification(Str("id"), Str("code"), Str("message")),
            EventNames.StateChanged => new StateChangedNotification(
                Str("id"),
                p.TryGetProperty("source", out var s) ? s.Deserialize<Source>(o) : null,
                p.TryGetProperty("brightness", out var b) && b.ValueKind == JsonValueKind.Number ? b.GetSingle() : 1f),
            EventNames.ProfileChanged => new ProfileChangedNotification(
                Str("name"),
                p.TryGetProperty("action", out var a) ? a.Deserialize<ProfileAction>(o) : ProfileAction.Unknown),
            EventNames.PropertyChanged => DecodePropertyChanged(Str("id"), p),
            _ => null,
        };
    }

    private static PropertyChangedNotification DecodePropertyChanged(string id, JsonElement p)
    {
        var values = new Dictionary<string, JsonElement>();
        if (p.TryGetProperty("values", out var ve) && ve.ValueKind == JsonValueKind.Object)
        {
            foreach (var prop in ve.EnumerateObject())
            {
                values[prop.Name] = prop.Value.Clone();
            }
        }
        return new PropertyChangedNotification(id, values);
    }

    private static OrlumException FromRpcError(JsonElement err)
    {
        var message = err.TryGetProperty("message", out var m) && m.ValueKind == JsonValueKind.String ? m.GetString()! : "daemon error";
        string code = ErrorCodes.Internal;
        string? reason = null, hint = null;
        if (err.TryGetProperty("data", out var data) && data.ValueKind == JsonValueKind.Object)
        {
            if (data.TryGetProperty("code", out var c) && c.ValueKind == JsonValueKind.String)
            {
                code = c.GetString()!;
            }
            if (data.TryGetProperty("reason", out var r) && r.ValueKind == JsonValueKind.String)
            {
                reason = r.GetString();
            }
            if (data.TryGetProperty("hint", out var h) && h.ValueKind == JsonValueKind.String)
            {
                hint = h.GetString();
            }
        }
        return new OrlumException(code, message, reason, hint);
    }

    // ------------------------------------------------------------------ disposal

    public async ValueTask DisposeAsync()
    {
        if (_disposed)
        {
            return;
        }
        _disposed = true;
        Close(OrlumException.Unavailable("the connection was closed by the client"));
        _cts.Cancel();
        if (_reader is not null)
        {
            try
            {
                await _reader.ConfigureAwait(false);
            }
            catch
            {
                // ignore
            }
        }
        _cts.Dispose();
    }

    public void Dispose() => DisposeAsync().AsTask().GetAwaiter().GetResult();
}
