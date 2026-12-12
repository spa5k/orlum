// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
namespace Lightsmith.App.Services;

/// <summary>
/// Read-only helpers for locating the installed <c>lightsmith</c> CLI (never executes it) and project links
/// derived from the repository metadata in <c>Cargo.toml</c>.
/// </summary>
public static class SupportCliLocator
{
    public const string RepositoryUrl = "https://github.com/spa5k/lightsmith";
    public const string DeviceSupportGuideUrl = RepositoryUrl + "/blob/main/docs/device-support/README.md";
    public const string AttributionUrl = RepositoryUrl + "/blob/main/assets/devices/ATTRIBUTION.md";

    private const string CliFileName = "lightsmith.exe";

    /// <summary>True when <c>lightsmith.exe</c> is installed beside the app (or its install folder) or on <c>PATH</c>.</summary>
    public static bool IsCliInstalled() => FindCliPath() is not null;

    /// <summary>
    /// Return the path to <c>lightsmith.exe</c> if found beside the app, in its parent install folder
    /// (<c>lightsmithd install</c> places the UI in <c>ui\</c> under the CLI folder), or on <c>PATH</c>; otherwise null.
    /// Pure file-existence check — never launches any process.
    /// </summary>
    public static string? FindCliPath()
    {
        var baseDir = AppContext.BaseDirectory;
        if (TryProbe(baseDir, out var beside))
        {
            return beside;
        }

        var trimmed = baseDir.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
        var parent = Directory.GetParent(trimmed)?.FullName;
        if (!string.IsNullOrEmpty(parent) && TryProbe(parent, out var inParent))
        {
            return inParent;
        }

        var pathEnv = Environment.GetEnvironmentVariable("PATH");
        if (!string.IsNullOrWhiteSpace(pathEnv))
        {
            foreach (var raw in pathEnv.Split(Path.PathSeparator, StringSplitOptions.RemoveEmptyEntries))
            {
                var dir = raw.Trim().Trim('"');
                if (dir.Length > 0 && TryProbe(dir, out var onPath))
                {
                    return onPath;
                }
            }
        }

        return null;
    }

    private static bool TryProbe(string directory, out string found)
    {
        found = "";
        try
        {
            var candidate = Path.Combine(directory, CliFileName);
            if (File.Exists(candidate))
            {
                found = candidate;
                return true;
            }
        }
        catch (Exception ex) when (ex is ArgumentException or IOException or UnauthorizedAccessException or NotSupportedException)
        {
            // Ignore malformed PATH entries or inaccessible folders.
        }
        return false;
    }
}
