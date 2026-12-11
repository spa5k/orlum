// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Collections.ObjectModel;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Diagnostics;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Lightsmith.App.Converters;
using Lightsmith.App.Services;
using Lightsmith.Client;
using Microsoft.UI;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace Lightsmith.App.ViewModels;

/// <summary>One entry in the Device Detail colour-target zone picker.</summary>
public sealed record ZoneTargetItem(string Selector, string Label, string? ZoneName)
{
    public override string ToString() => Label;
}

/// <summary>Display row for the Device Detail zones list.</summary>
public sealed record ZoneDisplayItem(string Name, string ShapeLabel, string LedCountText);

/// <summary>
/// Device detail page view model (task 4.2): live device state, 50 ms latest-wins throttled
/// colour &amp; brightness, hardware mode params from <c>devices.get</c>, effects, zones, and Off.
/// </summary>
public sealed partial class DeviceDetailViewModel : ViewModelBase
{
    private static readonly TimeSpan ThrottleInterval = TimeSpan.FromMilliseconds(50);
    private static readonly TimeSpan FeedbackGuardWindow = TimeSpan.FromMilliseconds(500);

    private readonly LatestWinsThrottle<Func<CancellationToken, Task>> _throttle;
    private DeviceItem? _attachedDevice;
    private bool _subscribed;
    private bool _initialModeSynced;
    private bool _initialEffectSynced;
    private long _lastUserColorTick;
    private long _lastUserBrightnessTick;
    private string _currentPickerHex = "#ffffff";
    private int _detailLoadVersion;

    public DeviceDetailViewModel()
    {
        _throttle = new LatestWinsThrottle<Func<CancellationToken, Task>>(
            ThrottleInterval,
            (work, ct) => work(ct),
            OnThrottleError);
    }

    public ObservableCollection<ZoneTargetItem> ZoneTargets { get; } = [];
    public ObservableCollection<ZoneDisplayItem> ZoneRows { get; } = [];
    public ObservableCollection<ModeInfo> HardwareModes { get; } = [];
    public ObservableCollection<EffectInfo> Effects => Store.Effects;

    /// <summary>Live swatch brush updated from <see cref="Device"/> so XAML bindings stay valid even if detached.</summary>
    public SolidColorBrush SwatchBrush { get; } = new(DeviceItem.NeutralSwatch);

    [ObservableProperty]
    public partial string DeviceId { get; private set; } = "";

    /// <summary>The live store item for <see cref="DeviceId"/> (null if unknown/removed).</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsDevicePresent), nameof(IsDeviceMissing))]
    public partial DeviceItem? Device { get; private set; }

    /// <summary>Full detail from <c>devices.get</c> (null while loading or unavailable).</summary>
    [ObservableProperty]
    public partial DeviceDetail? Detail { get; private set; }

    [ObservableProperty]
    public partial bool IsLoadingDetail { get; private set; }

    [ObservableProperty]
    public partial string DeviceName { get; private set; } = "";

    [ObservableProperty]
    public partial string DeviceSubtitle { get; private set; } = "";

    [ObservableProperty]
    public partial string DeviceKind { get; private set; } = "";

    [ObservableProperty]
    public partial DeviceStatus DeviceStatus { get; private set; } = DeviceStatus.Offline;

    [ObservableProperty]
    public partial string? DeviceHint { get; private set; }

    [ObservableProperty]
    public partial string SourceText { get; private set; } = "";

    [ObservableProperty]
    public partial bool ShowZoneSelector { get; private set; }

    [ObservableProperty]
    public partial int SelectedZoneIndex { get; set; }

    [ObservableProperty]
    public partial bool HasZones { get; private set; }

    [ObservableProperty]
    public partial bool SupportsDirect { get; private set; }

    [ObservableProperty]
    public partial bool HasHardwareModes { get; private set; }

    [ObservableProperty]
    public partial bool IsHardwareModeActive { get; private set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(BrightnessLabel))]
    public partial double BrightnessPercent { get; set; } = 100;

    [ObservableProperty]
    public partial int SelectedModeIndex { get; set; } = -1;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(SelectedEffectDescription), nameof(HasSelectedEffect))]
    public partial int SelectedEffectIndex { get; set; } = -1;

    [ObservableProperty]
    public partial bool IsMutating { get; private set; }

    // InfoBar state
    [ObservableProperty]
    public partial bool InfoBarOpen { get; set; }

    [ObservableProperty]
    public partial InfoBarSeverity InfoBarSeverity { get; private set; } = InfoBarSeverity.Informational;

    [ObservableProperty]
    public partial string InfoBarTitle { get; private set; } = "";

    [ObservableProperty]
    public partial string InfoBarMessage { get; private set; } = "";

    public bool IsDevicePresent => Device is not null;
    public bool IsDeviceMissing => Device is null;

    public string BrightnessLabel => $"{Math.Round(BrightnessPercent)} %";

    public float CurrentBrightness => (float)Math.Clamp(BrightnessPercent / 100.0, 0.0, 1.0);

    public ModeInfo? SelectedMode =>
        SelectedModeIndex >= 0 && SelectedModeIndex < HardwareModes.Count
            ? HardwareModes[SelectedModeIndex]
            : null;

    public EffectInfo? SelectedEffect =>
        SelectedEffectIndex >= 0 && SelectedEffectIndex < Effects.Count
            ? Effects[SelectedEffectIndex]
            : null;

    public bool HasSelectedEffect => SelectedEffect is not null;
    public string SelectedEffectDescription => SelectedEffect?.Description ?? "";

    public ZoneTargetItem? SelectedZoneTarget =>
        SelectedZoneIndex >= 0 && SelectedZoneIndex < ZoneTargets.Count
            ? ZoneTargets[SelectedZoneIndex]
            : null;

    /// <summary>Raised when the page should update <c>ColorPicker.Color</c> without sending.</summary>
    public event EventHandler<Color>? ColorPickerSyncRequested;

    /// <summary>Raised when the page should rebuild the hardware mode parameter controls.</summary>
    public event EventHandler<ModeInfo?>? ModeParamsChanged;

    /// <summary>Raised when the page should rebuild the effect <c>ParamEditor</c>.</summary>
    public event EventHandler<(EffectInfo? Effect, IReadOnlyDictionary<string, System.Text.Json.JsonElement>? Values)>? EffectParamsChanged;

    /// <summary>Raised when the page should sync the brightness slider without sending.</summary>
    public event EventHandler<double>? BrightnessSyncRequested;

    public void Load(string deviceId)
    {
        _throttle.CancelPending();
        DeviceId = deviceId;
        Detail = null;
        _initialModeSynced = false;
        _initialEffectSynced = false;
        InfoBarOpen = false;

        SubscribeStore();
        AttachDevice(Store.FindDevice(deviceId), isInitial: true);
        _ = FetchDetailAsync();
    }

    public void Unload()
    {
        _detailLoadVersion++;
        _throttle.CancelPending();
        DetachDevice();
        UnsubscribeStore();
    }

    public void OnZoneSelectionChanged()
    {
        SyncColorPickerFromSource(force: true);
    }

    public void OnSelectedModeChanged()
    {
        ModeParamsChanged?.Invoke(this, SelectedMode);
    }

    public void OnSelectedEffectChanged()
    {
        var effect = SelectedEffect;
        IReadOnlyDictionary<string, System.Text.Json.JsonElement>? existing = null;
        if (effect is not null && Device?.Source is EffectSource es && string.Equals(es.EffectId, effect.Id, StringComparison.Ordinal))
        {
            existing = es.Params;
        }
        EffectParamsChanged?.Invoke(this, (effect, existing));
    }

    /// <summary>Queue a live colour change through the 50 ms latest-wins throttle.</summary>
    public void QueueColorChange(Color color)
    {
        if (Device is null)
        {
            return;
        }
        var hex = ColorUtil.ToHex(color.R, color.G, color.B);
        _currentPickerHex = hex;
        _lastUserColorTick = Stopwatch.GetTimestamp();
        var selector = SelectedZoneTarget?.Selector ?? DeviceId;
        var brightness = CurrentBrightness;

        _throttle.Post(ct => SendThrottledColorAsync(selector, hex, brightness, ct));
    }

    /// <summary>Queue a brightness change through the shared 50 ms latest-wins throttle.</summary>
    public void QueueBrightnessChange(double percent)
    {
        BrightnessPercent = Math.Clamp(percent, 0, 100);
        if (Device is null)
        {
            return;
        }
        _lastUserBrightnessTick = Stopwatch.GetTimestamp();
        var brightness = CurrentBrightness;
        var source = Device.Source;

        switch (source)
        {
            case StaticSource s:
            {
                var color = s.Colors.Count > 0 ? s.Colors[0] : _currentPickerHex;
                _throttle.Post(ct => SendThrottledColorAsync(DeviceId, color, brightness, ct));
                break;
            }
            case EffectSource e:
            {
                var dict = new Dictionary<string, object?>(e.Params.Count, StringComparer.Ordinal);
                foreach (var kv in e.Params)
                {
                    dict[kv.Key] = kv.Value;
                }
                var effectId = e.EffectId;
                _throttle.Post(ct => SendThrottledEffectAsync(DeviceId, effectId, dict, brightness, ct));
                break;
            }
            case HardwareModeSource:
                // Contract: brightness is stored but not applied for hardware modes; skip sending.
                break;
            default:
                // Unmanaged / Off / External: brightness will be applied on next colour or effect change.
                break;
        }
    }

    [RelayCommand]
    private async Task TurnOffAsync()
    {
        if (string.IsNullOrEmpty(DeviceId))
        {
            return;
        }
        _throttle.CancelPending();
        IsMutating = true;
        try
        {
            var result = await Connection.RequireClient().OffAsync(DeviceId);
            ReportMutationResult(result, "Turn off", showOnSuccess: false);
        }
        catch (LightsmithException ex)
        {
            ShowException(ex, "Turn off");
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, "Turn off failed", ex.Message);
        }
        finally
        {
            IsMutating = false;
        }
    }

    public async Task ApplyHardwareModeAsync(ModeSettings settings)
    {
        var mode = SelectedMode;
        if (mode is null || string.IsNullOrEmpty(DeviceId))
        {
            return;
        }
        _throttle.CancelPending();
        IsMutating = true;
        try
        {
            var result = await Connection.RequireClient().SetModeAsync(DeviceId, mode.Name, settings);
            ReportMutationResult(result, $"Mode \"{mode.Name}\"", showOnSuccess: true);
        }
        catch (LightsmithException ex)
        {
            ShowException(ex, $"Mode \"{mode.Name}\"");
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, $"Mode \"{mode.Name}\" failed", ex.Message);
        }
        finally
        {
            IsMutating = false;
        }
    }

    public async Task ApplyEffectAsync(IReadOnlyDictionary<string, object?> parameters)
    {
        var effect = SelectedEffect;
        if (effect is null || string.IsNullOrEmpty(DeviceId))
        {
            return;
        }
        _throttle.CancelPending();
        IsMutating = true;
        try
        {
            var result = await Connection.RequireClient().SetEffectAsync(
                DeviceId,
                effect.Id,
                parameters,
                CurrentBrightness);
            ReportMutationResult(result, $"Effect \"{effect.Name}\"", showOnSuccess: true);
        }
        catch (LightsmithException ex)
        {
            ShowException(ex, $"Effect \"{effect.Name}\"");
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, $"Effect \"{effect.Name}\" failed", ex.Message);
        }
        finally
        {
            IsMutating = false;
        }
    }

    [RelayCommand]
    private void GoBack() => Navigation.GoBack();

    private async Task SendThrottledColorAsync(string selector, string hex, float brightness, CancellationToken ct)
    {
        var result = await Connection.RequireClient().SetColorAsync(selector, hex, brightness, wait: false, ct: ct);
        ReportMutationResult(result, "Set colour", showOnSuccess: false);
    }

    private async Task SendThrottledEffectAsync(string selector, string effectId, IReadOnlyDictionary<string, object?> parameters, float brightness, CancellationToken ct)
    {
        var result = await Connection.RequireClient().SetEffectAsync(selector, effectId, parameters, brightness, wait: false, ct: ct);
        ReportMutationResult(result, "Set brightness", showOnSuccess: false);
    }

    private void OnThrottleError(Exception ex)
    {
        if (ex is LightsmithException le)
        {
            ShowException(le, "Live update");
        }
        else
        {
            ShowInfo(InfoBarSeverity.Error, "Live update failed", ex.Message);
        }
    }

    private async Task FetchDetailAsync()
    {
        var version = ++_detailLoadVersion;
        if (string.IsNullOrEmpty(DeviceId) || !Connection.IsConnected)
        {
            return;
        }

        IsLoadingDetail = true;
        try
        {
            var detail = await Connection.RequireClient().GetDeviceAsync(DeviceId);
            if (version != _detailLoadVersion)
            {
                return;
            }
            Detail = detail;
            RebuildHardwareModes();
            SyncColorPickerFromSource(force: false);
        }
        catch (LightsmithException ex) when (ex.Code == ErrorCodes.NotFound)
        {
            if (version == _detailLoadVersion)
            {
                Detail = null;
                RebuildHardwareModes();
            }
        }
        catch (LightsmithException ex)
        {
            if (version == _detailLoadVersion)
            {
                ShowException(ex, "Load device details");
            }
        }
        catch (Exception ex)
        {
            if (version == _detailLoadVersion)
            {
                ShowInfo(InfoBarSeverity.Error, "Load device details failed", ex.Message);
            }
        }
        finally
        {
            if (version == _detailLoadVersion)
            {
                IsLoadingDetail = false;
            }
        }
    }

    private void SubscribeStore()
    {
        if (_subscribed)
        {
            return;
        }
        _subscribed = true;
        Store.Devices.CollectionChanged += OnStoreDevicesChanged;
        Store.Effects.CollectionChanged += OnStoreEffectsChanged;
        Store.Refreshed += OnStoreRefreshed;
        Store.DeviceError += OnStoreDeviceError;
    }

    private void UnsubscribeStore()
    {
        if (!_subscribed)
        {
            return;
        }
        _subscribed = false;
        Store.Devices.CollectionChanged -= OnStoreDevicesChanged;
        Store.Effects.CollectionChanged -= OnStoreEffectsChanged;
        Store.Refreshed -= OnStoreRefreshed;
        Store.DeviceError -= OnStoreDeviceError;
    }

    private void AttachDevice(DeviceItem? item, bool isInitial)
    {
        if (ReferenceEquals(_attachedDevice, item))
        {
            if (item is not null)
            {
                CopyDeviceSummary();
                CopyDeviceState(forceSyncControls: isInitial);
            }
            return;
        }

        DetachDevice();
        _attachedDevice = item;
        Device = item;

        if (item is not null)
        {
            item.PropertyChanged += OnDevicePropertyChanged;
            CopyDeviceSummary();
            CopyDeviceState(forceSyncControls: true);
            RebuildHardwareModes();
            SyncEffectSelection(preferSource: true);
        }
        else
        {
            Detail = null;
            DeviceName = string.IsNullOrEmpty(DeviceName) ? DeviceId : DeviceName;
            ZoneTargets.Clear();
            ZoneRows.Clear();
            HardwareModes.Clear();
            ShowZoneSelector = false;
            HasZones = false;
            SupportsDirect = false;
            HasHardwareModes = false;
        }
    }

    private void DetachDevice()
    {
        if (_attachedDevice is not null)
        {
            _attachedDevice.PropertyChanged -= OnDevicePropertyChanged;
            _attachedDevice = null;
        }
    }

    private void OnStoreDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e)
    {
        var found = Store.FindDevice(DeviceId);
        var wasMissing = _attachedDevice is null;
        AttachDevice(found, isInitial: wasMissing);
        if (wasMissing && found is not null)
        {
            _initialModeSynced = false;
            _initialEffectSynced = false;
            _ = FetchDetailAsync();
        }
    }

    private void OnStoreEffectsChanged(object? sender, NotifyCollectionChangedEventArgs e)
    {
        SyncEffectSelection(preferSource: !_initialEffectSynced);
    }

    private void OnStoreRefreshed(object? sender, EventArgs e)
    {
        var found = Store.FindDevice(DeviceId);
        var wasMissing = _attachedDevice is null;
        AttachDevice(found, isInitial: wasMissing);
        if (found is not null)
        {
            _ = FetchDetailAsync();
        }
        SyncEffectSelection(preferSource: !_initialEffectSynced);
    }

    private void OnStoreDeviceError(object? sender, DeviceErrorNotification e)
    {
        if (string.Equals(e.Id, DeviceId, StringComparison.Ordinal))
        {
            ShowInfo(InfoBarSeverity.Error, $"Device error ({e.Code})", e.Message);
        }
    }

    private void OnDevicePropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (_attachedDevice is null)
        {
            return;
        }

        switch (e.PropertyName)
        {
            case nameof(DeviceItem.Summary):
            case nameof(DeviceItem.Name):
            case nameof(DeviceItem.Vendor):
            case nameof(DeviceItem.Kind):
            case nameof(DeviceItem.Status):
            case nameof(DeviceItem.Hint):
            case nameof(DeviceItem.Zones):
            case nameof(DeviceItem.Modes):
                CopyDeviceSummary();
                RebuildHardwareModes();
                break;
            case nameof(DeviceItem.Source):
            case nameof(DeviceItem.Brightness):
            case nameof(DeviceItem.SourceText):
            case nameof(DeviceItem.SwatchColor):
                CopyDeviceState(forceSyncControls: false);
                break;
        }
    }

    private void CopyDeviceSummary()
    {
        var dev = _attachedDevice;
        if (dev is null)
        {
            return;
        }

        DeviceName = dev.Name;
        DeviceKind = dev.Kind;
        var kindText = DeviceKindToTextConverter.Text(dev.Kind);
        DeviceSubtitle = string.IsNullOrWhiteSpace(dev.Vendor)
            ? kindText
            : $"{dev.Vendor} · {kindText}";
        DeviceStatus = dev.Status;
        DeviceHint = dev.Hint;
        SupportsDirect = dev.Summary.Caps.Direct;

        RebuildZones(dev.Zones);
    }

    private void CopyDeviceState(bool forceSyncControls)
    {
        var dev = _attachedDevice;
        if (dev is null)
        {
            return;
        }

        SourceText = dev.SourceText;
        SwatchBrush.Color = dev.SwatchColor;
        IsHardwareModeActive = dev.Source is HardwareModeSource;

        var brightnessGuardActive = !forceSyncControls
            && (_throttle.IsActive
                || (_lastUserBrightnessTick != 0 && Stopwatch.GetElapsedTime(_lastUserBrightnessTick) < FeedbackGuardWindow));
        if (!brightnessGuardActive)
        {
            var pct = Math.Round(Math.Clamp(dev.Brightness, 0f, 1f) * 100.0);
            if (forceSyncControls || Math.Abs(BrightnessPercent - pct) >= 0.5)
            {
                BrightnessPercent = pct;
                BrightnessSyncRequested?.Invoke(this, pct);
            }
        }

        SyncColorPickerFromSource(force: forceSyncControls);

        if (!_initialModeSynced && dev.Source is HardwareModeSource && HardwareModes.Count > 0)
        {
            SelectActiveHardwareMode();
        }
        if (!_initialEffectSynced && dev.Source is EffectSource && Effects.Count > 0)
        {
            SyncEffectSelection(preferSource: true);
        }
    }

    private void SyncColorPickerFromSource(bool force)
    {
        var dev = _attachedDevice;
        if (dev?.Source is not StaticSource staticSource || staticSource.Colors.Count == 0)
        {
            return;
        }

        if (!force)
        {
            var colorGuardActive = _throttle.IsActive
                || (_lastUserColorTick != 0 && Stopwatch.GetElapsedTime(_lastUserColorTick) < FeedbackGuardWindow);
            if (colorGuardActive)
            {
                return;
            }
        }

        var hex = PickHexForSelectedZone(staticSource);
        if (hex is not null && ColorUtil.TryParseHex(hex, out var r, out var g, out var b))
        {
            _currentPickerHex = ColorUtil.ToHex(r, g, b);
            ColorPickerSyncRequested?.Invoke(this, Color.FromArgb(255, r, g, b));
        }
    }

    private string? PickHexForSelectedZone(StaticSource source)
    {
        if (source.Colors.Count == 0)
        {
            return null;
        }
        if (source.Colors.Count == 1)
        {
            return source.Colors[0];
        }

        var selectedZone = SelectedZoneTarget?.ZoneName;
        if (selectedZone is not null && _attachedDevice is not null)
        {
            var offset = 0;
            foreach (var z in _attachedDevice.Zones)
            {
                if (string.Equals(z.Name, selectedZone, StringComparison.OrdinalIgnoreCase))
                {
                    return offset < source.Colors.Count ? source.Colors[offset] : source.Colors[0];
                }
                offset += Math.Max(0, z.LedCount);
            }
        }
        return source.Colors[0];
    }

    private void RebuildZones(IReadOnlyList<ZoneSummary> zones)
    {
        var sameZones = ZoneRows.Count == zones.Count && ZoneTargets.Count == zones.Count + 1;
        if (sameZones)
        {
            for (var i = 0; i < zones.Count; i++)
            {
                var countText = zones[i].LedCount == 1 ? "1 LED" : $"{zones[i].LedCount} LEDs";
                if (ZoneRows[i].Name != zones[i].Name
                    || ZoneRows[i].LedCountText != countText
                    || ZoneRows[i].ShapeLabel != FormatShape(zones[i].Shape))
                {
                    sameZones = false;
                    break;
                }
            }
        }
        if (sameZones)
        {
            return;
        }

        var prevSelector = SelectedZoneTarget?.Selector;

        ZoneTargets.Clear();
        ZoneTargets.Add(new ZoneTargetItem(DeviceId, "Whole device", null));
        foreach (var z in zones)
        {
            var countLabel = z.LedCount == 1 ? "1 LED" : $"{z.LedCount} LEDs";
            ZoneTargets.Add(new ZoneTargetItem(BuildZoneSelector(DeviceId, z.Name), $"{z.Name} ({countLabel})", z.Name));
        }

        ShowZoneSelector = zones.Count > 1;
        var restored = prevSelector is not null
            ? ZoneTargets.ToList().FindIndex(t => string.Equals(t.Selector, prevSelector, StringComparison.Ordinal))
            : -1;
        SelectedZoneIndex = restored >= 0 ? restored : 0;

        ZoneRows.Clear();
        foreach (var z in zones)
        {
            var countText = z.LedCount == 1 ? "1 LED" : $"{z.LedCount} LEDs";
            ZoneRows.Add(new ZoneDisplayItem(z.Name, FormatShape(z.Shape), countText));
        }
        HasZones = ZoneRows.Count > 0;
    }

    private void RebuildHardwareModes()
    {
        var prevName = SelectedMode?.Name;
        HardwareModes.Clear();

        if (Detail is not null && Detail.ModeParams.Count > 0)
        {
            foreach (var mode in Detail.ModeParams)
            {
                if (!string.Equals(mode.Name, "Direct", StringComparison.OrdinalIgnoreCase))
                {
                    HardwareModes.Add(mode);
                }
            }
        }
        else if (_attachedDevice is not null)
        {
            foreach (var name in _attachedDevice.Modes)
            {
                if (!string.Equals(name, "Direct", StringComparison.OrdinalIgnoreCase))
                {
                    HardwareModes.Add(new ModeInfo { Name = name });
                }
            }
        }

        HasHardwareModes = (_attachedDevice?.Summary.Caps.HardwareModes ?? false) || HardwareModes.Count > 0;

        if (HardwareModes.Count == 0)
        {
            SelectedModeIndex = -1;
            ModeParamsChanged?.Invoke(this, null);
            return;
        }

        if (!_initialModeSynced && _attachedDevice?.Source is HardwareModeSource)
        {
            SelectActiveHardwareMode();
            return;
        }

        var idx = prevName is not null
            ? HardwareModes.ToList().FindIndex(m => string.Equals(m.Name, prevName, StringComparison.OrdinalIgnoreCase))
            : -1;
        SelectedModeIndex = idx >= 0 ? idx : 0;
        ModeParamsChanged?.Invoke(this, SelectedMode);
    }

    private void SelectActiveHardwareMode()
    {
        if (HardwareModes.Count == 0)
        {
            return;
        }

        var activeName = (_attachedDevice?.Source as HardwareModeSource)?.ModeName;
        var idx = activeName is not null
            ? HardwareModes.ToList().FindIndex(m => string.Equals(m.Name, activeName, StringComparison.OrdinalIgnoreCase))
            : -1;
        if (idx >= 0)
        {
            _initialModeSynced = true;
            SelectedModeIndex = idx;
        }
        else if (SelectedModeIndex < 0)
        {
            SelectedModeIndex = 0;
        }
        ModeParamsChanged?.Invoke(this, SelectedMode);
    }

    private void SyncEffectSelection(bool preferSource)
    {
        if (Effects.Count == 0)
        {
            SelectedEffectIndex = -1;
            EffectParamsChanged?.Invoke(this, (null, null));
            return;
        }

        if (preferSource && _attachedDevice?.Source is EffectSource es)
        {
            var idx = Effects.ToList().FindIndex(ef => string.Equals(ef.Id, es.EffectId, StringComparison.Ordinal));
            if (idx >= 0)
            {
                _initialEffectSynced = true;
                SelectedEffectIndex = idx;
                EffectParamsChanged?.Invoke(this, (Effects[idx], es.Params));
                return;
            }
        }

        if (SelectedEffectIndex < 0 || SelectedEffectIndex >= Effects.Count)
        {
            SelectedEffectIndex = 0;
        }
        OnSelectedEffectChanged();
    }

    private void ReportMutationResult(MutationResult result, string actionLabel, bool showOnSuccess)
    {
        var hasIssue = result.Devices.Any(d => d.Outcome is Outcome.Failed or Outcome.Skipped);
        if (!hasIssue && !showOnSuccess)
        {
            if (InfoBarOpen && InfoBarSeverity == InfoBarSeverity.Error)
            {
                InfoBarOpen = false;
            }
            return;
        }

        var (severity, title, message) = DetailMutationFormatter.FormatMutation(result, Store, actionLabel);
        ShowInfo(severity, title, message);
    }

    private void ShowException(LightsmithException ex, string actionLabel)
    {
        var (severity, title, message) = DetailMutationFormatter.FormatException(ex, actionLabel);
        ShowInfo(severity, title, message);
    }

    private void ShowInfo(InfoBarSeverity severity, string title, string message)
    {
        InfoBarSeverity = severity;
        InfoBarTitle = title;
        InfoBarMessage = message;
        InfoBarOpen = true;
    }

    private static string BuildZoneSelector(string deviceId, string zoneName)
    {
        var raw = $"{deviceId}/{zoneName}";
        if (raw.Length > 0 && (raw.IndexOfAny([',', '"', '\\']) >= 0 || char.IsWhiteSpace(raw[0]) || char.IsWhiteSpace(raw[^1])))
        {
            var escaped = raw.Replace("\\", "\\\\").Replace("\"", "\\\"");
            return $"zone:\"{escaped}\"";
        }
        return $"zone:{raw}";
    }

    private static string FormatShape(string shape) => shape switch
    {
        "single" => "Single",
        "linear" => "Linear",
        "matrix" => "Matrix",
        "" => "Unknown",
        _ => char.ToUpperInvariant(shape[0]) + shape[1..],
    };
}
