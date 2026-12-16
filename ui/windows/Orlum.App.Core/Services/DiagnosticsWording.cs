// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>Words for Settings › Service &amp; diagnostics: the closed card's summary and its rows.</summary>
public static class DiagnosticsWording
{
    /// <summary>The card's description: "Running, version 0.1.0", with the number of warnings when there are any.</summary>
    public static string Summary(bool connected, string? version, int warnings)
    {
        if (!connected)
        {
            return "Not connected";
        }
        var text = string.IsNullOrWhiteSpace(version) ? "Running" : $"Running, version {version}";
        return warnings switch
        {
            0 => text,
            1 => $"{text} · 1 warning",
            _ => $"{text} · {warnings} warnings",
        };
    }

    /// <summary>How the service runs: the Windows service, or started by hand.</summary>
    public static string Mode(string? mode) => mode switch
    {
        "service" => "Windows service",
        "run" => "Started by hand",
        null or "" => "Unknown",
        var other => other,
    };

    /// <summary>"6, all working" or "6: 5 working, 1 offline".</summary>
    public static string DeviceCounts(DeviceCounts counts)
    {
        if (counts.Total == 0)
        {
            return "None";
        }
        var total = counts.Total.ToString(CultureInfo.CurrentCulture);
        if (counts.ByStatus.Count == 0)
        {
            return total;
        }
        if (counts.ByStatus.Count == 1 && counts.ByStatus.ContainsKey("ok"))
        {
            return counts.Total == 1 ? "1, working" : $"{total}, all working";
        }
        var parts = counts.ByStatus
            .OrderByDescending(kv => kv.Key == "ok")
            .ThenBy(kv => kv.Key, StringComparer.Ordinal)
            .Select(kv => $"{kv.Value.ToString(CultureInfo.CurrentCulture)} {StatusWord(kv.Key)}");
        return $"{total}: {string.Join(", ", parts)}";
    }

    private static string StatusWord(string status) => status switch
    {
        "ok" => "working",
        "offline" => "offline",
        "error" => "with a problem",
        "busy" => "used by another app",
        "access_denied" => "blocked by Windows",
        "unsupported" => "not supported",
        var other => other.Replace('_', ' '),
    };

    /// <summary>What kind of app a connected client is.</summary>
    public static string ClientKind(string? kind) => kind switch
    {
        ClientKinds.Ui => "App",
        ClientKinds.Cli => "Command line",
        ClientKinds.Mcp => "AI tool",
        _ => "Other",
    };
}
