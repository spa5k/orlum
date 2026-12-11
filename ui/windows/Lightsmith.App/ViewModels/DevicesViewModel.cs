// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Collections.Specialized;
using System.ComponentModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Lightsmith.App.Services;
using Lightsmith.Client;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.ViewModels;

/// <summary>Devices page view model (task 4.1): binds to <see cref="LightingStore.Devices"/>.</summary>
public sealed partial class DevicesViewModel : ViewModelBase
{
    public DevicesViewModel()
    {
        Store.Devices.CollectionChanged += OnDevicesCollectionChanged;
        Store.PropertyChanged += OnStorePropertyChanged;
        Store.DeviceError += OnDeviceError;
        SyncState();
    }

    [ObservableProperty]
    public partial string DeviceCountText { get; private set; } = "";

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanAllOff))]
    public partial bool HasDevices { get; private set; }

    [ObservableProperty]
    public partial bool ShowLoading { get; private set; }

    [ObservableProperty]
    public partial bool ShowEmpty { get; private set; }

    [ObservableProperty]
    public partial bool ShowRefreshingBar { get; private set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanRescan))]
    public partial bool IsRescanning { get; private set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanAllOff))]
    public partial bool IsTurningAllOff { get; private set; }

    public bool CanRescan => !IsRescanning;

    public bool CanAllOff => HasDevices && !IsTurningAllOff;

    [ObservableProperty]
    public partial bool IsInfoOpen { get; set; }

    [ObservableProperty]
    public partial InfoBarSeverity InfoSeverity { get; private set; } = InfoBarSeverity.Informational;

    [ObservableProperty]
    public partial string InfoTitle { get; private set; } = "";

    [ObservableProperty]
    public partial string InfoMessage { get; private set; } = "";

    [RelayCommand]
    private async Task RescanAsync()
    {
        if (IsRescanning)
        {
            return;
        }
        IsRescanning = true;
        try
        {
            var rescan = await Connection.RequireClient().RescanAsync();
            await Store.RefreshAsync();
            if (Store.LastError is { } storeErr)
            {
                ShowException("Rescan completed with errors", storeErr);
            }
            else if (rescan.Added.Count > 0 || rescan.Removed.Count > 0 || rescan.Opening.Count > 0)
            {
                var parts = new List<string>();
                if (rescan.Added.Count > 0)
                {
                    parts.Add($"{rescan.Added.Count} added");
                }
                if (rescan.Removed.Count > 0)
                {
                    parts.Add($"{rescan.Removed.Count} removed");
                }
                if (rescan.Opening.Count > 0)
                {
                    parts.Add($"{rescan.Opening.Count} opening");
                }
                ShowNotice(InfoBarSeverity.Success, "Rescan complete", string.Join(", ", parts) + ".");
            }
            else
            {
                IsInfoOpen = false;
            }
        }
        catch (LightsmithException e)
        {
            ShowException("Rescan failed", e);
        }
        catch (Exception e)
        {
            ShowNotice(InfoBarSeverity.Error, "Rescan failed", e.Message);
        }
        finally
        {
            IsRescanning = false;
            SyncState();
        }
    }

    [RelayCommand]
    private async Task AllOffAsync()
    {
        if (IsTurningAllOff || !HasDevices)
        {
            return;
        }
        IsTurningAllOff = true;
        try
        {
            var result = await Connection.RequireClient().OffAsync("all");
            ReportMutationProblems("Turn off all devices", result);
        }
        catch (LightsmithException e)
        {
            ShowException("Could not turn off all devices", e);
        }
        catch (Exception e)
        {
            ShowNotice(InfoBarSeverity.Error, "Could not turn off all devices", e.Message);
        }
        finally
        {
            IsTurningAllOff = false;
        }
    }

    public async Task TurnDeviceOffAsync(DeviceItem item)
    {
        try
        {
            var result = await Connection.RequireClient().OffAsync(item.Id);
            ReportMutationProblems($"Turn off {item.Name}", result);
        }
        catch (LightsmithException e)
        {
            ShowException($"Could not turn off {item.Name}", e);
        }
        catch (Exception e)
        {
            ShowNotice(InfoBarSeverity.Error, $"Could not turn off {item.Name}", e.Message);
        }
    }

    private void ReportMutationProblems(string actionTitle, MutationResult result)
    {
        var problems = result.Devices
            .Where(d => d.Outcome is Outcome.Failed or Outcome.Skipped)
            .ToList();
        if (problems.Count == 0)
        {
            IsInfoOpen = false;
            return;
        }
        var severity = result.Failures.Any() ? InfoBarSeverity.Error : InfoBarSeverity.Warning;
        var details = problems.Select(d =>
        {
            var label = Store.FindDevice(d.Id)?.Name ?? d.Id;
            var reason = !string.IsNullOrWhiteSpace(d.Message)
                ? d.Message
                : !string.IsNullOrWhiteSpace(d.Code)
                    ? d.Code
                    : d.Outcome.ToString().ToLowerInvariant();
            return $"{label}: {reason}";
        });
        ShowNotice(severity, actionTitle, string.Join("; ", details));
    }

    private void OnDevicesCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e) => SyncState();

    private void OnStorePropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(LightingStore.LastError) && Store.LastError is { } err)
        {
            ShowException("Failed to load devices", err);
        }
        SyncState();
    }

    private void OnDeviceError(object? sender, DeviceErrorNotification e)
    {
        var name = Store.FindDevice(e.Id)?.Name ?? e.Id;
        var detail = string.IsNullOrWhiteSpace(e.Code) ? e.Message : $"{e.Message} ({e.Code})";
        ShowNotice(InfoBarSeverity.Error, $"Device error: {name}", detail);
    }

    private void SyncState()
    {
        var count = Store.Devices.Count;
        HasDevices = count > 0;
        ShowLoading = Store.IsLoading && !HasDevices;
        ShowEmpty = !Store.IsLoading && !HasDevices;
        ShowRefreshingBar = (Store.IsLoading || IsRescanning) && HasDevices;
        DeviceCountText = ShowLoading
            ? "Loading…"
            : count switch
            {
                0 => "No devices",
                1 => "1 device",
                _ => $"{count} devices",
            };
    }

    private void ShowException(string title, LightsmithException e)
    {
        var msg = string.IsNullOrWhiteSpace(e.Hint) ? e.Message : $"{e.Message}\n{e.Hint}";
        ShowNotice(InfoBarSeverity.Error, title, msg);
    }

    private void ShowNotice(InfoBarSeverity severity, string title, string message)
    {
        InfoSeverity = severity;
        InfoTitle = title;
        InfoMessage = message;
        IsInfoOpen = true;
    }
}
