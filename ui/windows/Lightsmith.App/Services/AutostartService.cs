// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Security;
using Microsoft.Win32;

namespace Lightsmith.App.Services;

/// <summary>
/// Manages the single per-user startup registry value that Lightsmith is permitted to touch:
/// <c>HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Lightsmith</c> → <c>"&lt;exe&gt;" --tray</c>.
/// </summary>
public static class AutostartService
{
    public const string RunKeyPath = @"Software\Microsoft\Windows\CurrentVersion\Run";
    public const string ValueName = "Lightsmith";

    /// <summary>Build the Run command value for the current executable.</summary>
    public static string BuildCommandValue(string? processPath = null)
    {
        var path = processPath ?? Environment.ProcessPath;
        if (string.IsNullOrWhiteSpace(path))
        {
            throw new InvalidOperationException("Unable to determine the Lightsmith executable path.");
        }
        return $"\"{path}\" --tray";
    }

    /// <summary>True when the <c>Lightsmith</c> Run value is present and non-empty under HKCU.</summary>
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

    /// <summary>Create or remove the <c>Lightsmith</c> Run value under HKCU.</summary>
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
