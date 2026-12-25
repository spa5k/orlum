// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text.Json;
using System.Text.Json.Serialization;
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>Theme choice persisted in <see cref="UiSettings"/>.</summary>
public enum AppThemePreference
{
    /// <summary>Follow the Windows light/dark theme setting (default).</summary>
    System,
    /// <summary>Always use the light theme.</summary>
    Light,
    /// <summary>Always use the dark theme.</summary>
    Dark,
}

/// <summary>Notification preferences persisted in <see cref="UiSettings"/>.</summary>
public sealed record NotificationSettings
{
    /// <summary>Notify when a connected battery drops below 15 % (default: true).</summary>
    public bool LowBattery { get; init; } = true;

    /// <summary>Notify when a connected device disconnects (default: false).</summary>
    public bool DeviceDisconnected { get; init; }
}

/// <summary>One device's lighting source and brightness remembered before the master switch turns lights off.</summary>
public sealed record RememberedDeviceLighting
{
    public Source? Source { get; init; }
    public float Brightness { get; init; } = 1f;
}

/// <summary>Lighting snapshot remembered when the master lights switch turns all lights off.</summary>
public sealed record RememberedLighting
{
    /// <summary>Active profile name at the time lights were turned off, if any.</summary>
    public string? ActiveProfile { get; init; }

    /// <summary>Per-device source and brightness keyed by device id.</summary>
    public IReadOnlyDictionary<string, RememberedDeviceLighting> Devices { get; init; }
        = new Dictionary<string, RememberedDeviceLighting>();
}

/// <summary>UI settings persisted to <c>%LOCALAPPDATA%\Orlum\ui\settings.json</c>.</summary>
public sealed record UiSettings
{
    public const int CurrentSchema = 1;

    public int Schema { get; init; } = CurrentSchema;
    public AppThemePreference Theme { get; init; } = AppThemePreference.System;
    public bool KeepInTray { get; init; } = true;

    /// <summary>"Start with Windows": the app turns it on at its first start, after that only the person changes it.</summary>
    public bool? StartWithWindows { get; init; }

    /// <summary>What 0.1.0 saved instead of <see cref="StartWithWindows"/>: that it was set once, not to what.</summary>
    public bool StartupDecided { get; init; }

    public NotificationSettings Notifications { get; init; } = new();

    /// <summary>Ask GitHub once a day whether there is a newer Orlum (default: true). It is never installed by itself.</summary>
    public bool CheckForUpdates { get; init; } = true;

    /// <summary>The newer version the person was last notified about, so that each one is announced once.</summary>
    public string? NotifiedUpdate { get; init; }

    public RememberedLighting? RememberedLighting { get; init; }

    /// <summary>User-edited friendly zone names: device id → (zone name → friendly name).</summary>
    public IReadOnlyDictionary<string, Dictionary<string, string>> UserZoneNames { get; init; }
        = new Dictionary<string, Dictionary<string, string>>();
}

/// <summary>
/// Loads and atomically saves <see cref="UiSettings"/> at <c>%LOCALAPPDATA%\Orlum\ui\settings.json</c>
/// (respecting <c>ORLUM_HOME</c> when set). Missing or corrupt files fall back to defaults and are
/// rewritten on the next change.
/// </summary>
public sealed class SettingsService
{
    private static readonly JsonSerializerOptions JsonOptions = CreateJsonOptions();

    private readonly object _gate = new();
    private UiSettings _current = new();
    private bool _loadedFromCorruptFile;

    /// <summary>Create a settings service backed by <paramref name="filePath"/> (or <see cref="DefaultPath"/>) and load immediately.</summary>
    public SettingsService(string? filePath = null)
    {
        FilePath = string.IsNullOrWhiteSpace(filePath) ? DefaultPath() : filePath;
        Load();
    }

    /// <summary>Full path of the settings JSON file.</summary>
    public string FilePath { get; }

    /// <summary>Current in-memory settings snapshot.</summary>
    public UiSettings Current
    {
        get
        {
            lock (_gate)
            {
                return _current;
            }
        }
    }

    /// <summary>True when the most recent <see cref="Load"/> found a file that could not be parsed and fell back to defaults.</summary>
    public bool LoadedFromCorruptFile
    {
        get
        {
            lock (_gate)
            {
                return _loadedFromCorruptFile;
            }
        }
    }

    /// <summary>Raised whenever settings are updated via <see cref="Update"/> (or a convenience setter).</summary>
    public event EventHandler<UiSettings>? Changed;

    /// <summary>
    /// Default settings path: <c>%ORLUM_HOME%\ui\settings.json</c> if <c>ORLUM_HOME</c> is set,
    /// otherwise <c>%LOCALAPPDATA%\Orlum\ui\settings.json</c>.
    /// </summary>
    public static string DefaultPath()
    {
        var home = Environment.GetEnvironmentVariable("ORLUM_HOME");
        if (!string.IsNullOrWhiteSpace(home))
        {
            return Path.Combine(home, "ui", "settings.json");
        }
        var localAppData = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        return Path.Combine(localAppData, "Orlum", "ui", "settings.json");
    }

    /// <summary>Load settings from <see cref="FilePath"/>. Missing or corrupt files produce default settings without throwing.</summary>
    public UiSettings Load()
    {
        lock (_gate)
        {
            if (!File.Exists(FilePath))
            {
                _current = new UiSettings();
                _loadedFromCorruptFile = false;
                return _current;
            }
            try
            {
                var bytes = File.ReadAllBytes(FilePath);
                var parsed = JsonSerializer.Deserialize<UiSettings>(bytes, JsonOptions);
                if (parsed is null)
                {
                    _current = new UiSettings();
                    _loadedFromCorruptFile = true;
                    return _current;
                }
                _current = Normalize(parsed);
                _loadedFromCorruptFile = false;
                return _current;
            }
            catch (Exception ex) when (ex is JsonException or IOException or UnauthorizedAccessException or NotSupportedException)
            {
                _current = new UiSettings();
                _loadedFromCorruptFile = true;
                return _current;
            }
        }
    }

    /// <summary>Atomically write <see cref="Current"/> to <see cref="FilePath"/>.</summary>
    public void Save()
    {
        lock (_gate)
        {
            WriteAtomic(_current);
            _loadedFromCorruptFile = false;
        }
    }

    /// <summary>
    /// Apply <paramref name="mutator"/> to <see cref="Current"/>, atomically write the updated settings to disk,
    /// and raise <see cref="Changed"/>.
    /// </summary>
    public UiSettings Update(Func<UiSettings, UiSettings> mutator)
    {
        ArgumentNullException.ThrowIfNull(mutator);
        UiSettings updated;
        lock (_gate)
        {
            updated = Normalize(mutator(_current));
            WriteAtomic(updated);
            _current = updated;
            _loadedFromCorruptFile = false;
        }
        Changed?.Invoke(this, updated);
        return updated;
    }

    public UiSettings SetTheme(AppThemePreference theme) => Update(s => s with { Theme = theme });

    public UiSettings SetKeepInTray(bool keepInTray) => Update(s => s with { KeepInTray = keepInTray });

    public UiSettings SetStartWithWindows(bool enabled) =>
        Update(s => s with { StartWithWindows = enabled, StartupDecided = true });

    public UiSettings SetCheckForUpdates(bool enabled) => Update(s => s with { CheckForUpdates = enabled });

    public UiSettings SetNotifiedUpdate(string version) => Update(s => s with { NotifiedUpdate = version });

    public UiSettings SetLowBatteryNotifications(bool enabled) =>
        Update(s => s with { Notifications = s.Notifications with { LowBattery = enabled } });

    public UiSettings SetDeviceDisconnectedNotifications(bool enabled) =>
        Update(s => s with { Notifications = s.Notifications with { DeviceDisconnected = enabled } });

    public UiSettings SetRememberedLighting(RememberedLighting? remembered) =>
        Update(s => s with { RememberedLighting = remembered });

    /// <summary>Return the user-configured friendly name for a zone, or null if none is stored.</summary>
    public string? GetUserZoneName(string deviceId, string zoneName)
    {
        if (string.IsNullOrEmpty(deviceId) || string.IsNullOrEmpty(zoneName))
        {
            return null;
        }
        var names = Current.UserZoneNames;
        return names.TryGetValue(deviceId, out var zones) && zones.TryGetValue(zoneName, out var friendly)
            ? friendly
            : null;
    }

    /// <summary>
    /// Store or clear a user-edited friendly name for <paramref name="zoneName"/> on <paramref name="deviceId"/>.
    /// Passing null or whitespace removes the override.
    /// </summary>
    public UiSettings SetUserZoneName(string deviceId, string zoneName, string? friendlyName)
    {
        ArgumentException.ThrowIfNullOrEmpty(deviceId);
        ArgumentException.ThrowIfNullOrEmpty(zoneName);
        var trimmed = string.IsNullOrWhiteSpace(friendlyName) ? null : friendlyName.Trim();

        return Update(s =>
        {
            var copy = new Dictionary<string, Dictionary<string, string>>(StringComparer.Ordinal);
            foreach (var (dev, zones) in s.UserZoneNames)
            {
                copy[dev] = new Dictionary<string, string>(zones, StringComparer.Ordinal);
            }

            if (trimmed is null)
            {
                if (copy.TryGetValue(deviceId, out var existing))
                {
                    existing.Remove(zoneName);
                    if (existing.Count == 0)
                    {
                        copy.Remove(deviceId);
                    }
                }
            }
            else
            {
                if (!copy.TryGetValue(deviceId, out var existing))
                {
                    existing = new Dictionary<string, string>(StringComparer.Ordinal);
                    copy[deviceId] = existing;
                }
                existing[zoneName] = trimmed;
            }

            return s with { UserZoneNames = copy };
        });
    }

    private void WriteAtomic(UiSettings settings)
    {
        var dir = Path.GetDirectoryName(FilePath);
        if (!string.IsNullOrEmpty(dir))
        {
            Directory.CreateDirectory(dir);
        }

        var bytes = JsonSerializer.SerializeToUtf8Bytes(settings, JsonOptions);
        var tmpPath = Path.Combine(string.IsNullOrEmpty(dir) ? "." : dir, $".settings.{Guid.NewGuid():N}.tmp");
        try
        {
            using (var stream = new FileStream(tmpPath, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                stream.Write(bytes);
                stream.Flush(flushToDisk: true);
            }
            File.Move(tmpPath, FilePath, overwrite: true);
        }
        catch
        {
            try
            {
                if (File.Exists(tmpPath))
                {
                    File.Delete(tmpPath);
                }
            }
            catch
            {
                // Best-effort cleanup of temp file.
            }
            throw;
        }
    }

    private static UiSettings Normalize(UiSettings raw)
    {
        var notifications = raw.Notifications ?? new NotificationSettings();
        var zoneNames = new Dictionary<string, Dictionary<string, string>>(StringComparer.Ordinal);
        if (raw.UserZoneNames is not null)
        {
            foreach (var (dev, zones) in raw.UserZoneNames)
            {
                if (string.IsNullOrEmpty(dev) || zones is null || zones.Count == 0)
                {
                    continue;
                }
                var cleanZones = new Dictionary<string, string>(StringComparer.Ordinal);
                foreach (var (zone, name) in zones)
                {
                    if (!string.IsNullOrEmpty(zone) && !string.IsNullOrWhiteSpace(name))
                    {
                        cleanZones[zone] = name.Trim();
                    }
                }
                if (cleanZones.Count > 0)
                {
                    zoneNames[dev] = cleanZones;
                }
            }
        }

        RememberedLighting? remembered = null;
        if (raw.RememberedLighting is not null)
        {
            var devices = raw.RememberedLighting.Devices is null
                ? new Dictionary<string, RememberedDeviceLighting>(StringComparer.Ordinal)
                : new Dictionary<string, RememberedDeviceLighting>(raw.RememberedLighting.Devices, StringComparer.Ordinal);
            remembered = raw.RememberedLighting with { Devices = devices };
        }

        return raw with
        {
            Schema = UiSettings.CurrentSchema,
            Notifications = notifications,
            RememberedLighting = remembered,
            UserZoneNames = zoneNames,
        };
    }

    private static JsonSerializerOptions CreateJsonOptions()
    {
        var o = new JsonSerializerOptions(JsonSerializerDefaults.General)
        {
            PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
            DictionaryKeyPolicy = null,
            DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
            UnmappedMemberHandling = JsonUnmappedMemberHandling.Skip,
            WriteIndented = true,
            NumberHandling = JsonNumberHandling.AllowNamedFloatingPointLiterals,
        };
        foreach (var converter in OrlumJson.Options.Converters)
        {
            o.Converters.Add(converter);
        }
        o.Converters.Add(new TolerantEnumConverter<AppThemePreference>(AppThemePreference.System));
        o.MakeReadOnly(populateMissingResolver: true);
        return o;
    }
}
