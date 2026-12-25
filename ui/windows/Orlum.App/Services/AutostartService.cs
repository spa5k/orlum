// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Security;
using Microsoft.Win32;

namespace Orlum.App.Services;

/// <summary>
/// Manages the single per-user startup registry value that Orlum is permitted to touch:
/// <c>HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Orlum</c> → <c>"&lt;exe&gt;" --tray</c>.
/// </summary>
public static class AutostartService
{
    public const string RunKeyPath = @"Software\Microsoft\Windows\CurrentVersion\Run";
    public const string ValueName = "Orlum";

    /// <summary>Build the Run command value for the current executable.</summary>
    public static string BuildCommandValue(string? processPath = null)
    {
        var path = processPath ?? Environment.ProcessPath;
        if (string.IsNullOrWhiteSpace(path))
        {
            throw new InvalidOperationException("Unable to determine the Orlum executable path.");
        }
        return $"\"{path}\" --tray";
    }

    /// <summary>True when the <c>Orlum</c> Run value is present and non-empty under HKCU.</summary>
    public static bool IsEnabled()
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(RunKeyPath, writable: false);
            return key?.GetValue(ValueName) is string value && !string.IsNullOrWhiteSpace(value);
        }
        catch (Exception e) when (e is SecurityException or UnauthorizedAccessException or IOException)
        {
            return false;
        }
    }

    /// <summary>
    /// Turn "Start with Windows" on when the installed app starts, unless the person switched it off. A build that runs
    /// from its own folder, a test instance and an app whose settings could not be read leave it alone.
    /// </summary>
    public static void ApplyDefault()
    {
        if (App.Connection.Instance is not null || App.Settings.LoadedFromCorruptFile
            || SupportCliLocator.FindInstalledCliPath() is null)
        {
            return;
        }
        try
        {
            var settings = App.Settings.Current;
            var present = IsEnabled();
            var wanted = StartupChoice.Wanted(settings.StartWithWindows, settings.StartupDecided, present);
            if (wanted && !present)
            {
                SetEnabled(true);
            }
            if (settings.StartWithWindows != wanted)
            {
                App.Settings.SetStartWithWindows(wanted);
            }
        }
        catch (Exception e) when (e is SecurityException or UnauthorizedAccessException or IOException or InvalidOperationException)
        {
            AppLog.Error("Turning on Start with Windows", e); // tried again at the next start
        }
    }

    /// <summary>Create or remove the <c>Orlum</c> Run value under HKCU.</summary>
    public static void SetEnabled(bool enabled)
    {
        if (enabled)
        {
            var command = BuildCommandValue();
            using var key = Registry.CurrentUser.CreateSubKey(RunKeyPath, writable: true)
                ?? throw new InvalidOperationException($"Could not open HKCU\\{RunKeyPath}.");
            key.SetValue(ValueName, command, RegistryValueKind.String);
        }
        else
        {
            using var key = Registry.CurrentUser.OpenSubKey(RunKeyPath, writable: true);
            key?.DeleteValue(ValueName, throwOnMissingValue: false);
        }
    }
}
