// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using H.NotifyIcon.Core;
using Orlum.Client;
using Microsoft.UI.Dispatching;

namespace Orlum.App.Services;

/// <summary>
/// Low-battery and device-disconnected notifications (task 5.2, design D8, spec "Live readings follow window
/// visibility"), shown from the tray icon and only when the matching setting in <see cref="App.Settings"/> is on.
/// <list type="bullet">
/// <item>Low battery: a device whose <c>battery.level</c> drops below 15 % gets one notification, and no other until it
/// has charged above 20 % (hysteresis). Levels come from the property store while the window is visible; while it is
/// hidden (no <c>property.changed</c> subscription) one <c>properties.get</c> for <c>battery.level</c> is made every ten
/// minutes, and only when low-battery notifications are on.</item>
/// <item>Device disconnected: a device the daemon removes, or that goes offline, while the service is connected.</item>
/// </list>
/// For development only (with <c>ORLUM_UI_DEV</c> set), <c>ORLUM_UI_LOW_BATTERY_PERCENT</c> raises the
/// threshold and <c>ORLUM_UI_BATTERY_CHECK_SECONDS</c> shortens the hidden-window check, to try this out with the
/// virtual mouse. UI thread only.
/// </summary>
public sealed class NotificationService : IDisposable
{
    /// <summary>Below this level a battery is low.</summary>
    public const double DefaultLowPercent = 15;

    /// <summary>A device can be notified again once it has charged above this level.</summary>
    public const double HysteresisPercent = 5;

    /// <summary>How often battery levels are read while the window is hidden.</summary>
    public static readonly TimeSpan DefaultHiddenCheckInterval = TimeSpan.FromMinutes(10);

    private readonly DispatcherQueueTimer _timer;
    private readonly HashSet<string> _lowNotified = new(StringComparer.Ordinal);
    private readonly HashSet<string> _offlineNotified = new(StringComparer.Ordinal);
    private readonly Dictionary<string, DeviceStatus> _status = new(StringComparer.Ordinal);
    private readonly HashSet<DeviceItem> _watched = [];
    private bool _checking;
    private bool _disposed;

    public NotificationService(DispatcherQueue dispatcher)
    {
        LowPercent = DevNumber("ORLUM_UI_LOW_BATTERY_PERCENT") is { } low and > 0 and < 100 ? low : DefaultLowPercent;
        HiddenCheckInterval = DevNumber("ORLUM_UI_BATTERY_CHECK_SECONDS") is { } s and >= 5
            ? TimeSpan.FromSeconds(s)
            : DefaultHiddenCheckInterval;

        _timer = dispatcher.CreateTimer();
        _timer.Interval = HiddenCheckInterval;
        _timer.IsRepeating = true;
        _timer.Tick += (_, _) => CheckBatteriesAsync().SafeFireAndForget("CheckBatteries");

        App.Properties.ValuesChanged += OnValuesChanged;
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.WindowVisibilityChanged += OnVisibilityChanged;
        App.Settings.Changed += OnSettingsChanged;
        App.Connection.PropertyChanged += OnConnectionChanged;
        App.Capabilities.Changed += OnCapabilitiesChanged;
        WatchDevices();
        UpdateTimer();
    }

    /// <summary>The low-battery threshold in percent.</summary>
    public double LowPercent { get; }

    /// <summary>Hidden-window battery check interval.</summary>
    public TimeSpan HiddenCheckInterval { get; }

    private static NotificationSettings Prefs => App.Settings.Current.Notifications;

    // ------------------------------------------------------------------ low battery

    private void OnValuesChanged(object? sender, PropertyValuesChangedEventArgs e)
    {
        if (e.PropertyIds.Contains(PropertyIds.BatteryLevel)
            && App.Properties.GetEntry(e.DeviceId, PropertyIds.BatteryLevel) is { NumberValue: { } level })
        {
            Evaluate(e.DeviceId, level);
        }
    }

    /// <summary>Apply the threshold with hysteresis: notify once below <see cref="LowPercent"/>, re-arm above it plus 5.</summary>
    private void Evaluate(string deviceId, double level)
    {
        if (level > LowPercent + HysteresisPercent)
        {
            _lowNotified.Remove(deviceId);
            return;
        }
        if (level >= LowPercent || !Prefs.LowBattery || !_lowNotified.Add(deviceId))
        {
            return;
        }
        var name = App.Store.FindDevice(deviceId)?.Name ?? "A device";
        var pct = Math.Round(level).ToString(CultureInfo.CurrentCulture);
        Show($"{name}: battery low", $"{pct}% left. Charge it soon.", NotificationIcon.Warning);
    }

    private void OnVisibilityChanged(object? sender, EventArgs e) => UpdateTimer();

    private void OnSettingsChanged(object? sender, UiSettings e) => UpdateTimer();

    private void OnCapabilitiesChanged(object? sender, EventArgs e) => UpdateTimer();

    private void OnConnectionChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(ConnectionService.IsConnected))
        {
            UpdateTimer();
        }
    }

    /// <summary>The hidden-window check runs only while hidden, connected and with low-battery notifications on.</summary>
    private void UpdateTimer()
    {
        var run = !_disposed && !App.IsWindowVisible && App.Connection.IsConnected && Prefs.LowBattery && App.Capabilities.HasProperties;
        if (run && !_timer.IsRunning)
        {
            _timer.Start();
        }
        else if (!run && _timer.IsRunning)
        {
            _timer.Stop();
        }
    }

    private async Task CheckBatteriesAsync()
    {
        if (_checking || App.IsWindowVisible || !Prefs.LowBattery)
        {
            return;
        }
        _checking = true;
        try
        {
            // The store applies the values (raising ValuesChanged); evaluate the answer as well in case nothing changed.
            foreach (var (id, level) in await App.Properties.ReadBatteryLevelsAsync())
            {
                Evaluate(id, level);
            }
        }
        finally
        {
            _checking = false;
        }
    }

    // ------------------------------------------------------------------ disconnected

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e)
    {
        foreach (var gone in e.OldItems?.OfType<DeviceItem>() ?? [])
        {
            if (!App.Store.Devices.Contains(gone))
            {
                Disconnected(gone);
                _status.Remove(gone.Id);
                _lowNotified.Remove(gone.Id);
            }
        }
        WatchDevices();
    }

    private void WatchDevices()
    {
        var current = App.Store.Devices.ToHashSet();
        foreach (var gone in _watched.Where(d => !current.Contains(d)).ToList())
        {
            gone.PropertyChanged -= OnDevicePropertyChanged;
            _watched.Remove(gone);
        }
        foreach (var d in current.Where(d => _watched.Add(d)))
        {
            d.PropertyChanged += OnDevicePropertyChanged;
            _status[d.Id] = d.Status;
            if (d.Status != DeviceStatus.Offline)
            {
                _offlineNotified.Remove(d.Id);
            }
        }
    }

    private void OnDevicePropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (sender is not DeviceItem d || e.PropertyName != nameof(DeviceItem.Status))
        {
            return;
        }
        var before = _status.GetValueOrDefault(d.Id, DeviceStatus.Ok);
        _status[d.Id] = d.Status;
        if (d.Status == DeviceStatus.Offline && before != DeviceStatus.Offline)
        {
            Disconnected(d);
        }
        else if (d.Status != DeviceStatus.Offline)
        {
            _offlineNotified.Remove(d.Id);
        }
    }

    private void Disconnected(DeviceItem d)
    {
        // A lost service connection is not a device unplugged; the app says that separately. A wireless device going
        // to sleep is not either.
        if (DeviceWording.IsAsleep(d.Status, d.Kind, d.Id) ||
            !App.Connection.IsConnected || !Prefs.DeviceDisconnected || !_offlineNotified.Add(d.Id))
        {
            return;
        }
        Show($"{d.Name} disconnected", d.Zones.Count > 0
                ? "Orlum can't reach it any more. Its lights come back when it is plugged in again."
                : "Orlum can't reach it any more. Plug it in again to use it.",
            NotificationIcon.Info);
    }

    // ------------------------------------------------------------------ helpers

    private static void Show(string title, string message, NotificationIcon icon) =>
        App.Current.Tray?.Notify(title, message, icon);

    private static double? DevNumber(string name) =>
        Environment.GetEnvironmentVariable("ORLUM_UI_DEV") is { Length: > 0 }
        && double.TryParse(Environment.GetEnvironmentVariable(name), NumberStyles.Float, CultureInfo.InvariantCulture, out var v)
            ? v
            : null;

    public void Dispose()
    {
        if (_disposed)
        {
            return;
        }
        _disposed = true;
        _timer.Stop();
        App.Properties.ValuesChanged -= OnValuesChanged;
        App.Store.Devices.CollectionChanged -= OnDevicesChanged;
        App.WindowVisibilityChanged -= OnVisibilityChanged;
        App.Settings.Changed -= OnSettingsChanged;
        App.Connection.PropertyChanged -= OnConnectionChanged;
        App.Capabilities.Changed -= OnCapabilitiesChanged;
        foreach (var d in _watched)
        {
            d.PropertyChanged -= OnDevicePropertyChanged;
        }
        _watched.Clear();
    }
}
