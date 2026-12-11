// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Collections.ObjectModel;
using System.Globalization;
using System.Reflection;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Lightsmith.App.Services;
using Lightsmith.Client;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.App.ViewModels;

public sealed record WarningDisplayItem(string Code, string FullMessage);

public sealed record SoftwareConflictDisplayItem(
    string Name,
    string ProcessesText,
    bool HasProcesses,
    string ServicesText,
    bool HasServices,
    string AffectedText,
    string? Hint,
    bool HasHint);

public sealed record BaseConflictDisplayItem(string Kind, string Name, string Detail);

public sealed record ClientDisplayItem(string Name, string Kind, string ConnectedSince);

public sealed record RecentChangeDisplayItem(
    string DeviceLabel,
    string? DeviceIdSubtext,
    bool HasDeviceIdSubtext,
    string Client,
    string Method,
    string TimeText);

/// <summary>Status and Settings page view model (task 4.6).</summary>
public sealed partial class StatusViewModel : ViewModelBase
{
    public StatusViewModel()
    {
        AboutText = BuildAboutText();
        StartWithWindows = AutostartService.IsEnabled();
    }

    // ---- Refresh state & top-level error ----

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CanRefresh))]
    public partial bool IsRefreshing { get; private set; }

    public bool CanRefresh => !IsRefreshing;

    [ObservableProperty]
    public partial string LastUpdatedText { get; private set; } = "";

    [ObservableProperty]
    public partial bool HasStatus { get; private set; }

    [ObservableProperty]
    public partial bool IsErrorOpen { get; set; }

    [ObservableProperty]
    public partial string ErrorTitle { get; private set; } = "";

    [ObservableProperty]
    public partial string ErrorMessage { get; private set; } = "";

    // ---- Service section ----

    [ObservableProperty]
    public partial string DaemonVersion { get; private set; } = "—";

    [ObservableProperty]
    public partial string ModeText { get; private set; } = "—";

    [ObservableProperty]
    public partial string ProtocolText { get; private set; } = "—";

    [ObservableProperty]
    public partial string PidText { get; private set; } = "—";

    [ObservableProperty]
    public partial string UptimeText { get; private set; } = "—";

    [ObservableProperty]
    public partial string StartedAtText { get; private set; } = "—";

    [ObservableProperty]
    public partial string? InstanceText { get; private set; }

    [ObservableProperty]
    public partial bool HasInstance { get; private set; }

    [ObservableProperty]
    public partial string ScanStateText { get; private set; } = "—";

    [ObservableProperty]
    public partial string DeviceCountsText { get; private set; } = "—";

    [ObservableProperty]
    public partial string DataDir { get; private set; } = "—";

    [ObservableProperty]
    public partial string LogDir { get; private set; } = "—";

    // ---- Warnings ----

    public ObservableCollection<WarningDisplayItem> Warnings { get; } = [];

    [ObservableProperty]
    public partial bool HasWarnings { get; private set; }

    // ---- Conflicts ----

    public ObservableCollection<SoftwareConflictDisplayItem> SoftwareConflicts { get; } = [];

    public ObservableCollection<BaseConflictDisplayItem> BaseConflicts { get; } = [];

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowConflictsCard))]
    public partial bool ConflictsUnsupported { get; private set; }

    [ObservableProperty]
    public partial string? ConflictsErrorMessage { get; private set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShowConflictsCard))]
    public partial bool HasConflictsError { get; private set; }

    public bool ShowConflictsCard => !ConflictsUnsupported && !HasConflictsError;

    [ObservableProperty]
    public partial bool ShowNoConflicts { get; private set; }

    [ObservableProperty]
    public partial bool HasSoftwareConflicts { get; private set; }

    [ObservableProperty]
    public partial bool HasBaseConflicts { get; private set; }

    [ObservableProperty]
    public partial bool HasDynamicLighting { get; private set; }

    [ObservableProperty]
    public partial string DynamicLightingStateText { get; private set; } = "";

    [ObservableProperty]
    public partial bool DynamicLightingIsConflict { get; private set; }

    [ObservableProperty]
    public partial string? DynamicLightingAffectedText { get; private set; }

    [ObservableProperty]
    public partial string? DynamicLightingHint { get; private set; }

    // ---- Connected clients ----

    public ObservableCollection<ClientDisplayItem> Clients { get; } = [];

    [ObservableProperty]
    public partial bool HasClients { get; private set; }

    [ObservableProperty]
    public partial string ClientsCountText { get; private set; } = "";

    // ---- Recent changes ----

    public ObservableCollection<RecentChangeDisplayItem> RecentChanges { get; } = [];

    [ObservableProperty]
    public partial bool HasRecentChanges { get; private set; }

    // ---- Settings & About ----

    [ObservableProperty]
    public partial bool StartWithWindows { get; private set; }

    [ObservableProperty]
    public partial bool IsAutostartErrorOpen { get; set; }

    [ObservableProperty]
    public partial string AutostartErrorMessage { get; private set; } = "";

    public string AboutText { get; }

    /// <summary>Re-reads the HKCU Run value without modifying the registry.</summary>
    public void ReloadAutostartState() => StartWithWindows = AutostartService.IsEnabled();

    /// <summary>Updates the HKCU Run value when the user flips the "Start with Windows" switch.</summary>
    public void SetStartWithWindows(bool enabled)
    {
        if (enabled == StartWithWindows)
        {
            return;
        }
        try
        {
            AutostartService.SetEnabled(enabled);
            StartWithWindows = enabled;
            IsAutostartErrorOpen = false;
        }
        catch (Exception e)
        {
            AutostartErrorMessage = e.Message;
            IsAutostartErrorOpen = true;
            // Re-sync from actual registry state so the ToggleSwitch reflects reality.
            var actual = AutostartService.IsEnabled();
            StartWithWindows = actual;
            OnPropertyChanged(nameof(StartWithWindows));
        }
    }

    [RelayCommand]
    public async Task RefreshAsync()
    {
        if (IsRefreshing)
        {
            return;
        }
        if (Connection.Client is not { IsConnected: true } client)
        {
            return;
        }

        IsRefreshing = true;
        try
        {
            var status = await client.GetStatusAsync();
            ApplyStatus(status);
            IsErrorOpen = false;

            await RefreshConflictsAsync(client);
            LastUpdatedText = $"Updated {DateTime.Now.ToString("T", CultureInfo.CurrentCulture)}";
        }
        catch (LightsmithException e)
        {
            ErrorTitle = "Failed to load daemon status";
            ErrorMessage = string.IsNullOrWhiteSpace(e.Hint) ? e.Message : $"{e.Message}\n{e.Hint}";
            IsErrorOpen = true;
        }
        catch (Exception e)
        {
            ErrorTitle = "Failed to load daemon status";
            ErrorMessage = e.Message;
            IsErrorOpen = true;
        }
        finally
        {
            IsRefreshing = false;
        }
    }

    private async Task RefreshConflictsAsync(LightsmithClient client)
    {
        try
        {
            var conflicts = await client.GetConflictsAsync();
            ApplyConflicts(conflicts);
        }
        catch (LightsmithException e) when (e.Code == ErrorCodes.Unsupported)
        {
            ClearConflictCollections();
            ConflictsUnsupported = true;
            HasConflictsError = false;
            ConflictsErrorMessage = null;
            ShowNoConflicts = false;
            HasDynamicLighting = false;
        }
        catch (LightsmithException e)
        {
            ClearConflictCollections();
            ConflictsUnsupported = false;
            HasConflictsError = true;
            ConflictsErrorMessage = string.IsNullOrWhiteSpace(e.Hint) ? e.Message : $"{e.Message}\n{e.Hint}";
            ShowNoConflicts = false;
            HasDynamicLighting = false;
        }
        catch (Exception e)
        {
            ClearConflictCollections();
            ConflictsUnsupported = false;
            HasConflictsError = true;
            ConflictsErrorMessage = e.Message;
            ShowNoConflicts = false;
            HasDynamicLighting = false;
        }
    }

    private void ApplyStatus(StatusResult status)
    {
        HasStatus = true;
        DaemonVersion = string.IsNullOrWhiteSpace(status.DaemonVersion) ? "—" : $"v{status.DaemonVersion}";
        ModeText = status.Mode switch
        {
            "service" => "Windows service (service)",
            "run" => "Foreground daemon (run)",
            "" => "—",
            var other => other,
        };
        ProtocolText = $"v{status.Protocol}";
        PidText = status.Pid.ToString(CultureInfo.InvariantCulture);
        UptimeText = FormatUptime(status.UptimeS);
        StartedAtText = FormatTimestamp(status.StartedAt);
        InstanceText = string.IsNullOrWhiteSpace(status.Instance) ? null : status.Instance;
        HasInstance = InstanceText is not null;
        ScanStateText = string.IsNullOrWhiteSpace(status.Scan) ? "—" : status.Scan;
        DeviceCountsText = FormatDeviceCounts(status.Devices);
        DataDir = string.IsNullOrWhiteSpace(status.DataDir) ? "—" : status.DataDir;
        LogDir = string.IsNullOrWhiteSpace(status.LogDir) ? "—" : status.LogDir;

        // Warnings
        Warnings.Clear();
        foreach (var w in status.Warnings)
        {
            var msg = string.IsNullOrWhiteSpace(w.Hint) ? w.Message : $"{w.Message}\n{w.Hint}";
            Warnings.Add(new WarningDisplayItem(string.IsNullOrWhiteSpace(w.Code) ? "Warning" : w.Code, msg));
        }
        HasWarnings = Warnings.Count > 0;

        // Connected clients
        Clients.Clear();
        foreach (var c in status.Clients)
        {
            Clients.Add(new ClientDisplayItem(
                string.IsNullOrWhiteSpace(c.Name) ? "Unnamed client" : c.Name,
                string.IsNullOrWhiteSpace(c.Kind) ? "other" : c.Kind,
                FormatTimestamp(c.ConnectedAt)));
        }
        HasClients = Clients.Count > 0;
        ClientsCountText = Clients.Count switch
        {
            0 => "None",
            1 => "1 connected",
            _ => $"{Clients.Count} connected",
        };

        // Recent changes (newest first)
        RecentChanges.Clear();
        var ordered = status.LastChanges
            .Select((c, idx) => (Change: c, Index: idx, Parsed: TryParseTimestamp(c.At)))
            .OrderByDescending(x => x.Parsed ?? DateTimeOffset.MinValue)
            .ThenByDescending(x => x.Change.At, StringComparer.Ordinal)
            .ThenByDescending(x => x.Index);

        foreach (var entry in ordered)
        {
            var c = entry.Change;
            var deviceName = Store.FindDevice(c.DeviceId)?.Name;
            var hasName = !string.IsNullOrWhiteSpace(deviceName);
            RecentChanges.Add(new RecentChangeDisplayItem(
                DeviceLabel: hasName ? deviceName! : c.DeviceId,
                DeviceIdSubtext: hasName ? c.DeviceId : null,
                HasDeviceIdSubtext: hasName,
                Client: string.IsNullOrWhiteSpace(c.Client) ? "unknown" : c.Client,
                Method: string.IsNullOrWhiteSpace(c.Method) ? "—" : c.Method,
                TimeText: FormatTimestamp(c.At)));
        }
        HasRecentChanges = RecentChanges.Count > 0;
    }

    private void ApplyConflicts(ConflictsResult result)
    {
        ClearConflictCollections();
        ConflictsUnsupported = false;
        HasConflictsError = false;
        ConflictsErrorMessage = null;

        var hasDetailed = result.Software is not null || result.DynamicLighting is not null;
        if (hasDetailed)
        {
            if (result.Software is { } softwareList)
            {
                foreach (var sw in softwareList)
                {
                    var procs = sw.Processes.Count > 0 ? $"Processes: {string.Join(", ", sw.Processes)}" : "";
                    var svcs = sw.Services.Count > 0 ? $"Services: {string.Join(", ", sw.Services)}" : "";
                    var affected = sw.AffectedDevices.Count switch
                    {
                        0 => "No matched devices",
                        1 => "1 affected device",
                        var n => $"{n} affected devices",
                    };
                    SoftwareConflicts.Add(new SoftwareConflictDisplayItem(
                        Name: string.IsNullOrWhiteSpace(sw.Name) ? sw.Id : sw.Name,
                        ProcessesText: procs,
                        HasProcesses: procs.Length > 0,
                        ServicesText: svcs,
                        HasServices: svcs.Length > 0,
                        AffectedText: affected,
                        Hint: sw.Hint,
                        HasHint: !string.IsNullOrWhiteSpace(sw.Hint)));
                }
            }

            if (result.DynamicLighting is { } dl)
            {
                HasDynamicLighting = true;
                DynamicLightingIsConflict = string.Equals(dl.State, "enabled", StringComparison.OrdinalIgnoreCase);
                DynamicLightingStateText = FormatDynamicLightingState(dl.State);
                DynamicLightingAffectedText = dl.AffectedDevices.Count switch
                {
                    0 => null,
                    1 => "1 affected device",
                    var n => $"{n} affected devices",
                };
                DynamicLightingHint = string.IsNullOrWhiteSpace(dl.Hint) ? null : dl.Hint;
            }
            else
            {
                HasDynamicLighting = false;
                DynamicLightingIsConflict = false;
                DynamicLightingStateText = "";
                DynamicLightingAffectedText = null;
                DynamicLightingHint = null;
            }

            HasSoftwareConflicts = SoftwareConflicts.Count > 0;
            HasBaseConflicts = false;
            ShowNoConflicts = !HasSoftwareConflicts && !DynamicLightingIsConflict;
        }
        else
        {
            // Fallback to the base Conflicts list when detailed fields are null.
            HasDynamicLighting = false;
            DynamicLightingIsConflict = false;
            DynamicLightingStateText = "";
            DynamicLightingAffectedText = null;
            DynamicLightingHint = null;

            foreach (var c in result.Conflicts)
            {
                BaseConflicts.Add(new BaseConflictDisplayItem(c.Kind, c.Name, c.Detail));
            }
            HasSoftwareConflicts = false;
            HasBaseConflicts = BaseConflicts.Count > 0;
            ShowNoConflicts = !HasBaseConflicts;
        }
    }

    private void ClearConflictCollections()
    {
        SoftwareConflicts.Clear();
        BaseConflicts.Clear();
        HasSoftwareConflicts = false;
        HasBaseConflicts = false;
    }

    public static string FormatUptime(ulong seconds)
    {
        var ts = TimeSpan.FromSeconds(seconds);
        if (ts.Days > 0)
        {
            return $"{ts.Days}d {ts.Hours}h {ts.Minutes}m";
        }
        if (ts.Hours > 0)
        {
            return $"{ts.Hours}h {ts.Minutes}m {ts.Seconds}s";
        }
        if (ts.Minutes > 0)
        {
            return $"{ts.Minutes}m {ts.Seconds}s";
        }
        return $"{ts.Seconds}s";
    }

    private static string FormatDeviceCounts(DeviceCounts counts)
    {
        if (counts.Total == 0)
        {
            return "0 devices";
        }
        if (counts.ByStatus.Count == 0)
        {
            return counts.Total == 1 ? "1 device" : $"{counts.Total} devices";
        }
        var breakdown = string.Join(", ", counts.ByStatus
            .OrderBy(kv => kv.Key, StringComparer.Ordinal)
            .Select(kv => $"{kv.Value} {kv.Key.Replace('_', ' ')}"));
        return $"{counts.Total} total ({breakdown})";
    }

    private static string FormatDynamicLightingState(string? state) => state?.ToLowerInvariant() switch
    {
        "enabled" => "Enabled (conflict)",
        "disabled" => "Disabled",
        "unknown" => "Unknown",
        "unavailable" => "Unavailable",
        null or "" => "Unknown",
        var other => other,
    };

    private static DateTimeOffset? TryParseTimestamp(string? raw) =>
        !string.IsNullOrWhiteSpace(raw)
            && DateTimeOffset.TryParse(raw, CultureInfo.InvariantCulture, DateTimeStyles.RoundtripKind, out var dto)
            ? dto
            : null;

    private static string FormatTimestamp(string? raw)
    {
        if (string.IsNullOrWhiteSpace(raw))
        {
            return "—";
        }
        return TryParseTimestamp(raw) is { } dto
            ? dto.ToLocalTime().ToString("g", CultureInfo.CurrentCulture)
            : raw;
    }

    private static string BuildAboutText()
    {
        var asm = typeof(App).Assembly;
        var infoVer = asm.GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion;
        if (infoVer is not null && infoVer.IndexOf('+') is >= 0 and var plus)
        {
            infoVer = infoVer[..plus];
        }
        var version = !string.IsNullOrWhiteSpace(infoVer)
            ? infoVer
            : asm.GetName().Version?.ToString(3) ?? "0.0.0";
        return $"Lightsmith UI v{version} · License: GPL-3.0-or-later";
    }
}
