// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.ObjectModel;
using System.Globalization;
using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>Details of a rejected <c>properties.set</c> attempt, for showing an InfoBar with the daemon's hint.</summary>
public sealed record PropertyRejection(
    string DeviceId,
    string PropertyId,
    string Message,
    string? Hint,
    string Code,
    string? Reason);

/// <summary>Settings of the devices the app handles itself instead of the service (<see cref="LightingStore.IsLocal"/>).</summary>
public interface ILocalProperties
{
    bool Owns(string deviceId);

    /// <summary>Change a setting; an <see cref="OrlumException"/> says why it didn't work.</summary>
    Task SetAsync(string deviceId, string propertyId, JsonElement value);
}

/// <summary>Event payload raised by <see cref="PropertyStore.ValuesChanged"/> when one or more values update on a device.</summary>
public sealed class PropertyValuesChangedEventArgs(string deviceId, IReadOnlyCollection<string> propertyIds) : EventArgs
{
    public string DeviceId { get; } = deviceId;

    public IReadOnlyCollection<string> PropertyIds { get; } = propertyIds;
}

/// <summary>
/// Observable view of one non-lighting property on a device: its <see cref="PropertySpec"/>, current value,
/// availability, and formatted display text. Owned and updated by <see cref="PropertyStore"/> on the UI thread.
/// </summary>
public sealed partial class PropertyEntry : ObservableObject
{
    public PropertyEntry(string deviceId, PropertySpec spec)
    {
        DeviceId = deviceId;
        Spec = spec;
    }

    /// <summary>Owning device id.</summary>
    public string DeviceId { get; }

    /// <summary>Property id (e.g. <c>pointer.dpi</c>).</summary>
    public string Id => Spec.Id;

    /// <summary>Latest descriptor for this property.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(DisplayValue))]
    public partial PropertySpec Spec { get; internal set; }

    /// <summary>Latest known value (optimistic during a pending write, otherwise daemon-confirmed), or null if unread/unavailable.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(BoolValue), nameof(NumberValue), nameof(EnumValue), nameof(DisplayValue), nameof(HasValue))]
    public partial JsonElement? Value { get; internal set; }

    /// <summary>True when the daemon reported this property in <c>unavailable</c>.</summary>
    [ObservableProperty]
    public partial bool IsUnavailable { get; internal set; }

    /// <summary>The value as it was last read, kept when the device can't give one now.</summary>
    public JsonElement? LastValue { get; private set; }

    /// <summary>When <see cref="LastValue"/> was read.</summary>
    public DateTimeOffset? LastReadAt { get; private set; }

    /// <summary>
    /// What to show for a reading: the current value, else the last one with its age ("67% · 5 min ago"), else null.
    /// </summary>
    public string? Reading =>
        HasValue ? DisplayValue
        : LastValue is { } last && LastReadAt is { } at ? $"{FormatDisplay(Spec, last)} · {DeviceWording.Age(at, DateTimeOffset.Now)}"
        : null;

    /// <summary>Live readings (battery, link, polling rate) are never shown as current once they can't be read.</summary>
    private bool KeepsStaleValue => Spec.IsWritable || Spec.Group is PropertyGroup.Sensors or PropertyGroup.Fans;

    internal void Remember(JsonElement value, DateTimeOffset at)
    {
        LastValue = value;
        LastReadAt = at;
        OnPropertyChanged(nameof(Reading));
    }

    /// <summary>Mark the property as not readable now. Returns true when the current value was dropped.</summary>
    internal bool MarkUnavailable()
    {
        IsUnavailable = true;
        if (KeepsStaleValue)
        {
            return false;
        }
        Value = null;
        OnPropertyChanged(nameof(Reading));
        return true;
    }

    /// <summary>True while a write for this property is queued or in flight.</summary>
    [ObservableProperty]
    public partial bool IsPendingWrite { get; internal set; }

    /// <summary>True when <see cref="Value"/> holds a non-null JSON value.</summary>
    public bool HasValue => Value is { ValueKind: not JsonValueKind.Null and not JsonValueKind.Undefined };

    /// <summary>Current boolean value, or null if not a boolean.</summary>
    public bool? BoolValue => Value switch
    {
        { ValueKind: JsonValueKind.True } => true,
        { ValueKind: JsonValueKind.False } => false,
        _ => null,
    };

    /// <summary>Current numeric value, or null if not a number.</summary>
    public double? NumberValue => Value is { ValueKind: JsonValueKind.Number } el && el.TryGetDouble(out var v) ? v : null;

    /// <summary>Current enum option value string (coercing numeric JSON values like <c>1000</c> to <c>"1000"</c>).</summary>
    public string? EnumValue => Value switch
    {
        { ValueKind: JsonValueKind.String } el => el.GetString(),
        { ValueKind: JsonValueKind.Number } el when el.TryGetDouble(out var v) => FormatNumber(v),
        _ => null,
    };

    /// <summary>Plain-language display value with unit or option label, mirroring <c>PropertySpec::display</c>.</summary>
    public string DisplayValue => FormatDisplay(Spec, Value);

    /// <summary>Format a property value according to its descriptor (unit suffix or enum option label).</summary>
    public static string FormatDisplay(PropertySpec spec, JsonElement? value)
    {
        if (value is not { } el || el.ValueKind is JsonValueKind.Null or JsonValueKind.Undefined)
        {
            return "";
        }
        return el.ValueKind switch
        {
            JsonValueKind.True => "On",
            JsonValueKind.False => "Off",
            JsonValueKind.Number when el.TryGetDouble(out var v) => FormatNumberWithUnit(v, spec.Unit),
            JsonValueKind.String => FormatEnum(spec, el.GetString() ?? ""),
            _ => el.GetRawText(),
        };
    }

    private static string FormatEnum(PropertySpec spec, string raw)
    {
        foreach (var opt in spec.Options)
        {
            if (string.Equals(opt.Value, raw, StringComparison.Ordinal))
            {
                return opt.Label;
            }
        }
        return raw;
    }

    private static string FormatNumberWithUnit(double value, PropertyUnit? unit)
    {
        var num = FormatNumber(value);
        if (unit is null or PropertyUnit.Unknown)
        {
            return num;
        }
        var suffix = PropertyUnitUtil.Suffix(unit);
        return unit is PropertyUnit.Percent or PropertyUnit.Celsius
            ? $"{num}{suffix}"
            : $"{num} {suffix}";
    }

    internal static string FormatNumber(double v)
    {
        if (Math.Abs(v - Math.Truncate(v)) == 0.0 && Math.Abs(v) < 1e15)
        {
            return ((long)v).ToString(CultureInfo.InvariantCulture);
        }
        return v.ToString("0.0", CultureInfo.InvariantCulture);
    }
}

/// <summary>
/// App-wide observable store of per-device non-lighting property descriptors and values (design D6, D8, D12; task 3.5).
/// Applies <c>property.changed</c> notifications, throttles <c>properties.set</c> with latest-wins semantics,
/// reverts optimistic values on rejection, and manages the visibility-driven <c>property.changed</c> subscription
/// so the daemon stops volatile polling whenever the window is hidden. UI thread only.
/// </summary>
public sealed partial class PropertyStore : ObservableObject, IDisposable
{
    /// <summary>Default latest-wins throttle interval for property writes (same 50 ms as colour).</summary>
    public static readonly TimeSpan DefaultWriteInterval = TimeSpan.FromMilliseconds(50);

    private readonly record struct PropKey(string DeviceId, string PropertyId);
    private readonly record struct PendingWrite(JsonElement Value, long Version);

    private readonly ConnectionService _connection;
    private readonly LightingStore _lightingStore;
    private readonly CapabilityService _capabilities;
    private readonly TimeSpan _writeInterval;

    private readonly Dictionary<string, ObservableCollection<PropertyEntry>> _entriesByDevice = new(StringComparer.Ordinal);
    private readonly Dictionary<PropKey, PropertyEntry> _entryIndex = [];
    private readonly Dictionary<PropKey, JsonElement> _confirmedValues = [];
    private readonly Dictionary<PropKey, LatestWinsThrottle<PendingWrite>> _throttles = [];
    private readonly Dictionary<PropKey, long> _writeVersions = [];

    private bool _isWindowVisible;
    private int _liveLeaseCount;
    private bool _hasSyncedSubscription;
    private bool _lastSubscribedPropertyChanged;
    private readonly SemaphoreSlim _subscriptionGate = new(1, 1);
    private bool _disposed;
    private Microsoft.UI.Dispatching.DispatcherQueueTimer? _refresh;
    private static readonly TimeSpan RefreshInterval = TimeSpan.FromSeconds(30);

    public PropertyStore(
        ConnectionService connection,
        LightingStore lightingStore,
        CapabilityService capabilities,
        TimeSpan? writeInterval = null)
    {
        ArgumentNullException.ThrowIfNull(connection);
        ArgumentNullException.ThrowIfNull(lightingStore);
        ArgumentNullException.ThrowIfNull(capabilities);

        _connection = connection;
        _lightingStore = lightingStore;
        _capabilities = capabilities;
        _writeInterval = writeInterval ?? DefaultWriteInterval;

        _connection.Connected += OnConnected;
        _connection.Disconnected += OnDisconnected;
        _connection.NotificationReceived += OnNotificationReceived;
        _lightingStore.Refreshed += OnLightingStoreRefreshed;
        _lightingStore.LocalDevicesChanged += OnLocalDevicesChanged;
        _capabilities.Changed += OnCapabilitiesChanged;

        SyncAllDescriptorsFromLightingStore();
    }

    /// <summary>Takes the writes for the devices the app handles itself.</summary>
    public ILocalProperties? Local { get; set; }

    /// <summary>The current values of a device the app handles itself.</summary>
    public void ApplyLocalValues(string deviceId, IReadOnlyDictionary<string, JsonElement> values) => ApplyPropertyChanged(deviceId, values);

    /// <summary>True while this store is subscribed to <c>property.changed</c> (volatile readings active).</summary>
    [ObservableProperty]
    public partial bool IsSubscribedToPropertyChanges { get; private set; }

    /// <summary>True while a full <see cref="RefreshAllAsync"/> is in flight.</summary>
    [ObservableProperty]
    public partial bool IsLoading { get; private set; }

    /// <summary>Raised when one or more property values change on a device (from <c>properties.get</c>, <c>property.changed</c>, or writes).</summary>
    public event EventHandler<PropertyValuesChangedEventArgs>? ValuesChanged;

    /// <summary>Raised when a device's property descriptor list changes.</summary>
    public event EventHandler<string>? DescriptorsChanged;

    /// <summary>Raised when a <c>properties.set</c> write is rejected and reverted.</summary>
    public event EventHandler<PropertyRejection>? PropertyRejected;

    /// <summary>
    /// Pure helper deciding the <c>events.subscribe</c> list for visibility-driven polling (design D8, D12):
    /// includes <see cref="EventNames.PropertyChanged"/> only when something visible needs it AND the daemon
    /// advertised the <c>properties</c> capability.
    /// </summary>
    public static IReadOnlyList<string> ComputeSubscriptionEvents(bool wantsPropertyChanged, bool hasPropertiesCapability) =>
        wantsPropertyChanged && hasPropertiesCapability
            ? EventNames.AllEvents
            : EventNames.BaseEvents;

    // ------------------------------------------------------------------ visibility-driven subscription (D8)

    /// <summary>Whether any visible consumer currently wants live <c>property.changed</c> updates.</summary>
    public bool WantsLiveUpdates => _isWindowVisible || _liveLeaseCount > 0;

    /// <summary>
    /// Notify the store whether the main window is visible (design D8). When visible (and the daemon supports
    /// <c>properties</c>), re-subscribes with <c>property.changed</c> and refreshes current values. When hidden,
    /// re-subscribes without <c>property.changed</c> so the daemon stops volatile polling.
    /// </summary>
    public Task SetWindowVisibleAsync(bool isVisible, CancellationToken ct = default)
    {
        if (_disposed)
        {
            return Task.CompletedTask;
        }
        var wasWanting = WantsLiveUpdates;
        _isWindowVisible = isVisible;
        return SyncSubscriptionAsync(refreshIfActivated: !wasWanting && WantsLiveUpdates, ct: ct);
    }

    /// <summary>
    /// Acquire a reference-counted lease requesting live <c>property.changed</c> updates. Dispose the returned
    /// handle when the visible consumer leaves; when all leases and window visibility are off, the store
    /// re-subscribes without <c>property.changed</c>.
    /// </summary>
    public IDisposable AcquireLiveSubscription()
    {
        ObjectDisposedException.ThrowIf(_disposed, this);
        var wasWanting = WantsLiveUpdates;
        _liveLeaseCount++;
        SyncSubscriptionAsync(refreshIfActivated: !wasWanting && WantsLiveUpdates).SafeFireAndForget("SyncSubscription");
        return new LiveSubscriptionLease(this);
    }

    private void ReleaseLiveLease()
    {
        if (_disposed)
        {
            return;
        }
        _liveLeaseCount = Math.Max(0, _liveLeaseCount - 1);
        SyncSubscriptionAsync(refreshIfActivated: false).SafeFireAndForget("SyncSubscription");
    }

    private async Task SyncSubscriptionAsync(bool refreshIfActivated, bool force = false, CancellationToken ct = default)
    {
        if (_disposed)
        {
            return;
        }
        await _subscriptionGate.WaitAsync(ct);
        try
        {
            var wantPropChanged = WantsLiveUpdates && _capabilities.HasProperties;
            var events = ComputeSubscriptionEvents(WantsLiveUpdates, _capabilities.HasProperties);
            if (!force && _hasSyncedSubscription && wantPropChanged == _lastSubscribedPropertyChanged)
            {
                return;
            }
            _hasSyncedSubscription = true;
            _lastSubscribedPropertyChanged = wantPropChanged;

            KeepReadingsCurrent(wantPropChanged);
            try
            {
                await _connection.SetSubscriptionAsync(events, ct);
                IsSubscribedToPropertyChanges = _connection.IsConnected && wantPropChanged;
            }
            catch (OrlumException)
            {
                IsSubscribedToPropertyChanges = false;
                return;
            }
            catch (OperationCanceledException)
            {
                return;
            }
        }
        finally
        {
            _subscriptionGate.Release();
        }

        if (refreshIfActivated && _connection.IsConnected && _capabilities.HasProperties)
        {
            await RefreshAllAsync(ct);
        }
    }

    /// <summary>
    /// While values are on screen, read them again now and then: no notification says a value can no longer be read
    /// (a headset switched off, a mouse gone idle), and the ages of last readings move on.
    /// </summary>
    private void KeepReadingsCurrent(bool on)
    {
        if (_refresh is null)
        {
            _refresh = Microsoft.UI.Dispatching.DispatcherQueue.GetForCurrentThread()?.CreateTimer();
            if (_refresh is null)
            {
                return;
            }
            _refresh.Interval = RefreshInterval;
            _refresh.Tick += (_, _) => RefreshAllAsync().SafeFireAndForget("RefreshAll");
        }
        if (on)
        {
            _refresh.Start();
        }
        else
        {
            _refresh.Stop();
        }
    }

    // ------------------------------------------------------------------ descriptor & value queries

    /// <summary>Return the observable collection of property entries for <paramref name="deviceId"/>.</summary>
    public ReadOnlyObservableCollection<PropertyEntry> GetDeviceEntries(string deviceId)
    {
        if (!_entriesByDevice.TryGetValue(deviceId, out var list))
        {
            list = [];
            _entriesByDevice[deviceId] = list;
        }
        return new ReadOnlyObservableCollection<PropertyEntry>(list);
    }

    /// <summary>Return the current property descriptors for <paramref name="deviceId"/> (empty when unsupported or unknown).</summary>
    public IReadOnlyList<PropertySpec> GetSpecs(string deviceId)
    {
        if (!_capabilities.HasProperties || !_entriesByDevice.TryGetValue(deviceId, out var list))
        {
            return [];
        }
        return list.Select(e => e.Spec).ToList();
    }

    /// <summary>Look up one property descriptor on <paramref name="deviceId"/>.</summary>
    public PropertySpec? GetSpec(string deviceId, string propertyId) =>
        _capabilities.HasProperties && _entryIndex.TryGetValue(new PropKey(deviceId, propertyId), out var entry)
            ? entry.Spec
            : null;

    /// <summary>Look up one observable <see cref="PropertyEntry"/> on <paramref name="deviceId"/>.</summary>
    public PropertyEntry? GetEntry(string deviceId, string propertyId) =>
        _entryIndex.TryGetValue(new PropKey(deviceId, propertyId), out var entry) ? entry : null;

    /// <summary>Snapshot of current values for <paramref name="deviceId"/>.</summary>
    public IReadOnlyDictionary<string, JsonElement> GetValues(string deviceId)
    {
        var result = new Dictionary<string, JsonElement>(StringComparer.Ordinal);
        if (!_entriesByDevice.TryGetValue(deviceId, out var list))
        {
            return result;
        }
        foreach (var entry in list)
        {
            if (entry.Value is { } val && entry.HasValue)
            {
                result[entry.Id] = val.Clone();
            }
        }
        return result;
    }

    /// <summary>Snapshot of property ids currently marked unavailable on <paramref name="deviceId"/>.</summary>
    public IReadOnlySet<string> GetUnavailable(string deviceId)
    {
        var result = new HashSet<string>(StringComparer.Ordinal);
        if (!_entriesByDevice.TryGetValue(deviceId, out var list))
        {
            return result;
        }
        foreach (var entry in list)
        {
            if (entry.IsUnavailable)
            {
                result.Add(entry.Id);
            }
        }
        return result;
    }

    /// <summary>Try to read the current value of <paramref name="propertyId"/> on <paramref name="deviceId"/>.</summary>
    public bool TryGetValue(string deviceId, string propertyId, out JsonElement value)
    {
        if (_entryIndex.TryGetValue(new PropKey(deviceId, propertyId), out var entry)
            && entry.Value is { } v && entry.HasValue)
        {
            value = v.Clone();
            return true;
        }
        value = default;
        return false;
    }

    // ------------------------------------------------------------------ reads (properties.get)

    /// <summary>
    /// Reload property values for all connected devices via <c>properties.get</c>.
    /// No-op when disconnected or when the daemon lacks the <c>properties</c> capability.
    /// </summary>
    public async Task RefreshAllAsync(CancellationToken ct = default)
    {
        if (_disposed || !_capabilities.HasProperties || _connection.Client is not { IsConnected: true } client)
        {
            return;
        }
        IsLoading = true;
        try
        {
            var result = await client.GetPropertiesAsync(selector: null, ids: null, ct: ct);
            ApplyGetResult(result);
        }
        catch (OrlumException)
        {
            // Keep existing values if a transient error occurs.
        }
        catch (OperationCanceledException)
        {
            // Cancelled.
        }
        finally
        {
            IsLoading = false;
        }
    }

    /// <summary>
    /// Reload property values for one device (or a subset of its property ids) via <c>properties.get</c>.
    /// No-op when disconnected or when the daemon lacks the <c>properties</c> capability.
    /// </summary>
    public async Task RefreshDeviceAsync(string deviceId, IEnumerable<string>? ids = null, CancellationToken ct = default)
    {
        if (_disposed || !_capabilities.HasProperties || _connection.Client is not { IsConnected: true } client)
        {
            return;
        }
        try
        {
            var result = await client.GetPropertiesAsync(selector: deviceId, ids: ids, ct: ct);
            ApplyGetResult(result);
        }
        catch (OrlumException)
        {
            // Ignore transient read errors; descriptors remain intact.
        }
        catch (OperationCanceledException)
        {
            // Cancelled.
        }
    }

    /// <summary>
    /// One-shot battery read for hidden-window low-battery notifications (design D8: at most once every 10 minutes).
    /// Returns an empty dictionary without calling IPC if no device has <c>battery.level</c> or <c>properties</c>
    /// is unsupported.
    /// </summary>
    public async Task<IReadOnlyDictionary<string, double>> ReadBatteryLevelsAsync(CancellationToken ct = default)
    {
        var levels = new Dictionary<string, double>(StringComparer.Ordinal);
        if (_disposed || !_capabilities.HasProperties || _connection.Client is not { IsConnected: true } client)
        {
            return levels;
        }
        var hasAnyBattery = _entryIndex.Keys.Any(k => string.Equals(k.PropertyId, PropertyIds.BatteryLevel, StringComparison.Ordinal));
        if (!hasAnyBattery)
        {
            return levels;
        }
        try
        {
            var result = await client.GetPropertiesAsync(selector: null, ids: [PropertyIds.BatteryLevel], ct: ct);
            ApplyGetResult(result);
            foreach (var dev in result.Devices)
            {
                if (dev.Values.TryGetValue(PropertyIds.BatteryLevel, out var el)
                    && el.ValueKind == JsonValueKind.Number
                    && el.TryGetDouble(out var pct))
                {
                    levels[dev.Id] = pct;
                }
            }
        }
        catch (OrlumException)
        {
            // Ignore transient read errors while hidden.
        }
        catch (OperationCanceledException)
        {
            // Cancelled.
        }
        return levels;
    }

    // ------------------------------------------------------------------ writes (properties.set + throttle + revert)

    /// <summary>
    /// Optimistically update <paramref name="propertyId"/> on <paramref name="deviceId"/> and send
    /// <c>properties.set</c> through a per-property latest-wins throttle (design D6). If the daemon rejects
    /// the write, the value reverts to the last confirmed value and <see cref="PropertyRejected"/> is raised.
    /// </summary>
    public void SetProperty(string deviceId, string propertyId, object value)
    {
        ArgumentException.ThrowIfNullOrEmpty(deviceId);
        ArgumentException.ThrowIfNullOrEmpty(propertyId);
        ArgumentNullException.ThrowIfNull(value);

        if (_disposed)
        {
            return;
        }
        if (!ValidateWritable(deviceId, propertyId, out var entry))
        {
            return;
        }

        var key = new PropKey(deviceId, propertyId);
        var jsonValue = ToClonedJsonElement(value);
        var version = NextWriteVersion(key);

        if (entry is not null)
        {
            entry.Value = jsonValue.Clone();
            entry.IsUnavailable = false;
            entry.IsPendingWrite = true;
            ValuesChanged?.Invoke(this, new PropertyValuesChangedEventArgs(deviceId, [propertyId]));
        }

        var throttle = GetOrCreateThrottle(key);
        throttle.Post(new PendingWrite(jsonValue, version));
    }

    /// <summary>
    /// Optimistically update <paramref name="propertyId"/> and immediately send <c>properties.set</c>
    /// (cancelling any queued throttled write for the same property). Returns true if accepted (applied or deferred),
    /// false if rejected (in which case the value is reverted and <see cref="PropertyRejected"/> is raised).
    /// </summary>
    public async Task<bool> SetPropertyImmediateAsync(string deviceId, string propertyId, object value, CancellationToken ct = default)
    {
        ArgumentException.ThrowIfNullOrEmpty(deviceId);
        ArgumentException.ThrowIfNullOrEmpty(propertyId);
        ArgumentNullException.ThrowIfNull(value);

        if (_disposed)
        {
            return false;
        }
        if (!ValidateWritable(deviceId, propertyId, out var entry))
        {
            return false;
        }

        var key = new PropKey(deviceId, propertyId);
        if (_throttles.TryGetValue(key, out var existingThrottle))
        {
            existingThrottle.CancelPending();
        }

        var jsonValue = ToClonedJsonElement(value);
        var version = NextWriteVersion(key);

        if (entry is not null)
        {
            entry.Value = jsonValue.Clone();
            entry.IsUnavailable = false;
            entry.IsPendingWrite = true;
            ValuesChanged?.Invoke(this, new PropertyValuesChangedEventArgs(deviceId, [propertyId]));
        }

        return await SendWriteAsync(key, new PendingWrite(jsonValue, version), ct);
    }

    private bool ValidateWritable(string deviceId, string propertyId, out PropertyEntry? entry)
    {
        _entryIndex.TryGetValue(new PropKey(deviceId, propertyId), out entry);

        if (!_capabilities.HasProperties)
        {
            PropertyRejected?.Invoke(this, new PropertyRejection(
                deviceId,
                propertyId,
                "The running Orlum service does not support device settings yet.",
                "Update the Orlum service to change device settings.",
                ErrorCodes.Unsupported,
                null));
            return false;
        }

        if (entry is not null && !entry.Spec.IsWritable)
        {
            PropertyRejected?.Invoke(this, new PropertyRejection(
                deviceId,
                propertyId,
                $"{entry.Spec.Label} is read-only and can't be changed.",
                null,
                ErrorCodes.InvalidParams,
                ErrorReasons.ReadOnly));
            return false;
        }

        return true;
    }

    private LatestWinsThrottle<PendingWrite> GetOrCreateThrottle(PropKey key)
    {
        if (!_throttles.TryGetValue(key, out var throttle))
        {
            throttle = new LatestWinsThrottle<PendingWrite>(
                _writeInterval,
                (write, ct) => SendWriteAsync(key, write, ct));
            _throttles[key] = throttle;
        }
        return throttle;
    }

    private async Task<bool> SendWriteAsync(PropKey key, PendingWrite write, CancellationToken ct)
    {
        if (_disposed)
        {
            return false;
        }
        if (Local?.Owns(key.DeviceId) == true)
        {
            return await SendLocalWriteAsync(Local, key, write);
        }
        if (!_capabilities.HasProperties || _connection.Client is not { IsConnected: true } client)
        {
            RevertIfLatest(key, write.Version);
            PropertyRejected?.Invoke(this, new PropertyRejection(
                key.DeviceId,
                key.PropertyId,
                "Not connected to the Orlum service.",
                "Wait for the connection to come back and try again.",
                ErrorCodes.DaemonUnavailable,
                null));
            return false;
        }

        try
        {
            var result = await client.SetPropertiesAsync(
                key.DeviceId,
                new Dictionary<string, object?> { [key.PropertyId] = write.Value },
                ct);

            var outcome = result.Devices.FirstOrDefault(d => string.Equals(d.Id, key.DeviceId, StringComparison.Ordinal));
            if (outcome is { Outcome: Outcome.Applied or Outcome.Deferred })
            {
                Accept(key, write);
                return true;
            }

            RevertIfLatest(key, write.Version);
            PropertyRejected?.Invoke(this, new PropertyRejection(
                key.DeviceId,
                key.PropertyId,
                outcome?.Message ?? "The device rejected that change.",
                null,
                outcome?.Code ?? ErrorCodes.Internal,
                null));
            return false;
        }
        catch (OperationCanceledException)
        {
            // Cancelled by a newer write or disposal.
            return false;
        }
        catch (OrlumException ex)
        {
            Reject(key, write, ex);
            return false;
        }
    }

    private async Task<bool> SendLocalWriteAsync(ILocalProperties local, PropKey key, PendingWrite write)
    {
        try
        {
            await local.SetAsync(key.DeviceId, key.PropertyId, write.Value);
            Accept(key, write);
            return true;
        }
        catch (OrlumException ex)
        {
            Reject(key, write, ex);
            return false;
        }
    }

    private void Accept(PropKey key, PendingWrite write)
    {
        _confirmedValues[key] = write.Value.Clone();
        if (IsLatestWrite(key, write.Version) && _entryIndex.TryGetValue(key, out var accepted))
        {
            accepted.IsPendingWrite = false;
        }
    }

    private void Reject(PropKey key, PendingWrite write, OrlumException ex)
    {
        RevertIfLatest(key, write.Version);
        PropertyRejected?.Invoke(this, new PropertyRejection(
            key.DeviceId,
            key.PropertyId,
            ex.Message,
            ex.Hint,
            ex.Code,
            ex.Reason));
    }

    private long NextWriteVersion(PropKey key)
    {
        var next = _writeVersions.TryGetValue(key, out var cur) ? cur + 1 : 1;
        _writeVersions[key] = next;
        return next;
    }

    private bool IsLatestWrite(PropKey key, long version) =>
        _writeVersions.TryGetValue(key, out var cur) && cur == version;

    private void RevertIfLatest(PropKey key, long version)
    {
        if (!IsLatestWrite(key, version))
        {
            return;
        }
        if (_entryIndex.TryGetValue(key, out var entry))
        {
            entry.Value = _confirmedValues.TryGetValue(key, out var confirmed) ? confirmed.Clone() : null;
            entry.IsPendingWrite = false;
            ValuesChanged?.Invoke(this, new PropertyValuesChangedEventArgs(key.DeviceId, [key.PropertyId]));
        }
    }

    private static JsonElement ToClonedJsonElement(object value) =>
        value is JsonElement el
            ? el.Clone()
            : JsonSerializer.SerializeToElement(value, OrlumJson.Options);

    // ------------------------------------------------------------------ applying daemon events & snapshots

    private void OnConnected(object? sender, EventArgs e)
    {
        SyncSubscriptionAsync(refreshIfActivated: false, force: true).SafeFireAndForget("SyncSubscription");
    }

    private void OnDisconnected(object? sender, OrlumException e)
    {
        IsSubscribedToPropertyChanges = false;
        foreach (var throttle in _throttles.Values)
        {
            throttle.CancelPending();
        }
        foreach (var entry in _entryIndex.Values)
        {
            entry.IsPendingWrite = false;
        }
    }

    private void OnCapabilitiesChanged(object? sender, EventArgs e)
    {
        SyncAllDescriptorsFromLightingStore();
        SyncSubscriptionAsync(refreshIfActivated: _capabilities.HasProperties && WantsLiveUpdates).SafeFireAndForget("SyncSubscription");
    }

    private void OnLightingStoreRefreshed(object? sender, EventArgs e)
    {
        SyncAllDescriptorsFromLightingStore();
        if (_capabilities.HasProperties && WantsLiveUpdates)
        {
            RefreshAllAsync().SafeFireAndForget("RefreshAll");
        }
    }

    private void OnLocalDevicesChanged(object? sender, EventArgs e) => SyncAllDescriptorsFromLightingStore();

    private void OnNotificationReceived(object? sender, OrlumNotification notification)
    {
        switch (notification)
        {
            case DeviceAddedNotification added:
                SyncDeviceDescriptors(added.Device);
                if (_capabilities.HasProperties && WantsLiveUpdates && added.Device.Properties.Count > 0)
                {
                    RefreshDeviceAsync(added.Device.Id).SafeFireAndForget("RefreshDevice");
                }
                break;
            case DeviceChangedNotification changed:
                SyncDeviceDescriptors(changed.Device);
                break;
            case DeviceRemovedNotification removed:
                RemoveDevice(removed.Id);
                break;
            case PropertyChangedNotification propChanged:
                ApplyPropertyChanged(propChanged.Id, propChanged.Values);
                break;
        }
    }

    private void SyncAllDescriptorsFromLightingStore()
    {
        var liveIds = new HashSet<string>(StringComparer.Ordinal);
        foreach (var dev in _lightingStore.Devices)
        {
            liveIds.Add(dev.Id);
            SyncDeviceDescriptors(dev.Summary);
        }
        var stale = _entriesByDevice.Keys.Where(id => !liveIds.Contains(id)).ToList();
        foreach (var id in stale)
        {
            RemoveDevice(id);
        }
    }

    private void SyncDeviceDescriptors(DeviceSummary device)
    {
        var specs = _capabilities.HasProperties ? device.Properties : [];
        if (!_entriesByDevice.TryGetValue(device.Id, out var list))
        {
            if (specs.Count == 0)
            {
                return;
            }
            list = [];
            _entriesByDevice[device.Id] = list;
        }

        var specIds = specs.Select(s => s.Id).ToHashSet(StringComparer.Ordinal);
        var changed = false;

        for (var i = list.Count - 1; i >= 0; i--)
        {
            if (!specIds.Contains(list[i].Id))
            {
                var key = new PropKey(device.Id, list[i].Id);
                list.RemoveAt(i);
                _entryIndex.Remove(key);
                _confirmedValues.Remove(key);
                if (_throttles.Remove(key, out var throttle))
                {
                    throttle.Dispose();
                }
                _writeVersions.Remove(key);
                changed = true;
            }
        }

        for (var i = 0; i < specs.Count; i++)
        {
            var spec = specs[i];
            var key = new PropKey(device.Id, spec.Id);
            if (_entryIndex.TryGetValue(key, out var existing))
            {
                if (existing.Spec != spec)
                {
                    existing.Spec = spec;
                    changed = true;
                }
                var idx = list.IndexOf(existing);
                if (idx != i && i < list.Count)
                {
                    list.Move(idx, i);
                    changed = true;
                }
            }
            else
            {
                var entry = new PropertyEntry(device.Id, spec);
                if (_confirmedValues.TryGetValue(key, out var confirmed))
                {
                    entry.Value = confirmed.Clone();
                }
                _entryIndex[key] = entry;
                list.Insert(Math.Min(i, list.Count), entry);
                changed = true;
            }
        }

        if (changed)
        {
            DescriptorsChanged?.Invoke(this, device.Id);
        }
    }

    private void RemoveDevice(string deviceId)
    {
        if (!_entriesByDevice.Remove(deviceId, out var list))
        {
            return;
        }
        foreach (var entry in list)
        {
            var key = new PropKey(deviceId, entry.Id);
            _entryIndex.Remove(key);
            _confirmedValues.Remove(key);
            if (_throttles.Remove(key, out var throttle))
            {
                throttle.Dispose();
            }
            _writeVersions.Remove(key);
        }
        DescriptorsChanged?.Invoke(this, deviceId);
    }

    private void ApplyGetResult(PropertiesGetResult result)
    {
        foreach (var dev in result.Devices)
        {
            var updatedIds = new List<string>();
            foreach (var (propId, val) in dev.Values)
            {
                var key = new PropKey(dev.Id, propId);
                var cloned = val.Clone();
                _confirmedValues[key] = cloned;
                if (_entryIndex.TryGetValue(key, out var entry))
                {
                    if (!entry.IsPendingWrite)
                    {
                        entry.Value = cloned.Clone();
                    }
                    entry.IsUnavailable = false;
                    entry.Remember(cloned.Clone(), DateTimeOffset.Now);
                    updatedIds.Add(propId);
                }
            }
            foreach (var propId in dev.Unavailable)
            {
                var key = new PropKey(dev.Id, propId);
                if (_entryIndex.TryGetValue(key, out var entry))
                {
                    if (dev.Last is { } lastRead && lastRead.TryGetValue(propId, out var last))
                    {
                        entry.Remember(last.Value.Clone(), last.At);
                    }
                    if (entry.MarkUnavailable())
                    {
                        _confirmedValues.Remove(key);
                    }
                    updatedIds.Add(propId);
                }
            }
            if (updatedIds.Count > 0)
            {
                ValuesChanged?.Invoke(this, new PropertyValuesChangedEventArgs(dev.Id, updatedIds));
            }
        }
    }

    private void ApplyPropertyChanged(string deviceId, IReadOnlyDictionary<string, JsonElement> values)
    {
        if (values.Count == 0)
        {
            return;
        }
        var updatedIds = new List<string>(values.Count);
        foreach (var (propId, val) in values)
        {
            var key = new PropKey(deviceId, propId);
            var cloned = val.Clone();
            _confirmedValues[key] = cloned;
            if (_entryIndex.TryGetValue(key, out var entry))
            {
                if (!entry.IsPendingWrite)
                {
                    entry.Value = cloned.Clone();
                }
                entry.IsUnavailable = false;
                entry.Remember(cloned.Clone(), DateTimeOffset.Now);
                updatedIds.Add(propId);
            }
        }
        if (updatedIds.Count > 0)
        {
            ValuesChanged?.Invoke(this, new PropertyValuesChangedEventArgs(deviceId, updatedIds));
        }
    }

    public void Dispose()
    {
        if (_disposed)
        {
            return;
        }
        _disposed = true;
        _refresh?.Stop();
        _connection.Connected -= OnConnected;
        _connection.Disconnected -= OnDisconnected;
        _connection.NotificationReceived -= OnNotificationReceived;
        _lightingStore.Refreshed -= OnLightingStoreRefreshed;
        _lightingStore.LocalDevicesChanged -= OnLocalDevicesChanged;
        _capabilities.Changed -= OnCapabilitiesChanged;
        foreach (var throttle in _throttles.Values)
        {
            throttle.Dispose();
        }
        _throttles.Clear();
        _subscriptionGate.Dispose();
    }

    private sealed class LiveSubscriptionLease(PropertyStore owner) : IDisposable
    {
        private int _released;

        public void Dispose()
        {
            if (Interlocked.Exchange(ref _released, 1) == 0)
            {
                owner.ReleaseLiveLease();
            }
        }
    }
}
