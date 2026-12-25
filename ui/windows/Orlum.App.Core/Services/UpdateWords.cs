// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text.Json;

namespace Orlum.App.Services;

/// <summary>A version of Orlum newer than this one, and the page that says what is new in it.</summary>
public sealed record NewVersion(string Version, Uri Url);

/// <summary>What the update check is doing, or how the last one ended.</summary>
public enum UpdateState
{
    /// <summary>Not checked since the app started.</summary>
    Unknown,
    Checking,
    UpToDate,
    Available,

    /// <summary>Downloading the installer, or waiting for it to replace this app.</summary>
    Installing,
    CheckFailed,
    InstallFailed,
}

/// <summary>Reads what <c>orlum --json update</c> prints, and the words for it.</summary>
public static class UpdateWords
{
    /// <summary>
    /// The newer version in the command's output, or null when this is the latest one.
    /// </summary>
    /// <exception cref="FormatException">The output is not what the command prints.</exception>
    public static NewVersion? Parse(string output)
    {
        try
        {
            using var json = JsonDocument.Parse(output);
            var data = json.RootElement.GetProperty("data");
            var latest = data.GetProperty("latest").GetString();
            if (latest is null)
            {
                return null;
            }
            // The link opens in the browser: only the project's own pages.
            return Uri.TryCreate(data.GetProperty("url").GetString(), UriKind.Absolute, out var url)
                && url.Scheme == Uri.UriSchemeHttps && url.Host == "github.com"
                ? new NewVersion(latest, url)
                : throw new FormatException("the release page is not on github.com");
        }
        catch (Exception ex) when (ex is JsonException or KeyNotFoundException or InvalidOperationException)
        {
            throw new FormatException("unexpected answer from orlum update", ex);
        }
    }

    /// <summary>The line under "Orlum" in Settings and the text of its button.</summary>
    public static (string Detail, string Action) For(UpdateState state, NewVersion? latest, string current) => state switch
    {
        UpdateState.Checking => ($"Version {current}. Looking for a newer one...", "Check for updates"),
        UpdateState.UpToDate => ($"Version {current}. This is the latest version", "Check for updates"),
        UpdateState.CheckFailed => ($"Version {current}. Couldn't reach GitHub to look for a newer one", "Try again"),
        UpdateState.Installing => ($"Installing version {latest?.Version}. Windows asks for permission, then Orlum restarts", "Update now"),
        UpdateState.InstallFailed => ($"Version {latest?.Version} couldn't be downloaded. You have {current}", "Try again"),
        _ when latest is not null => ($"Version {latest.Version} is available. You have {current}", "Update now"),
        _ => ($"Version {current}", "Check for updates"),
    };

    /// <summary>The line on Home while a newer version is waiting.</summary>
    public static AttentionWords? Attention(NewVersion? latest) => latest is null
        ? null
        : new AttentionWords($"Orlum {latest.Version} is available", "Update when it suits you. Your profiles and settings stay.", "Show me");
}
