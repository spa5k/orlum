// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>Something on Home's "Needs attention" list: what is wrong, what to do, and the button that does it.</summary>
/// <param name="Title">What is wrong, in plain words ("Aula F75 isn't responding").</param>
/// <param name="Detail">What to do about it.</param>
/// <param name="Action">The button's words, or null when there is nothing to press.</param>
public sealed record AttentionWords(string Title, string Detail, string? Action);

/// <summary>
/// The words of the Home page: greeting, the status line under it, the lights summary, the one line on each device's
/// card and the "Needs attention" items. Pure, so it can be tested without a window.
/// </summary>
public static class HomeWords
{
    /// <summary>A battery below this (in percent) needs charging soon.</summary>
    public const double LowBattery = 15;

    /// <summary>"Good morning" (5–12), "Good afternoon" (12–18), else "Good evening".</summary>
    public static string Greeting(DateTime now) => now.Hour switch
    {
        >= 5 and < 12 => "Good morning",
        >= 12 and < 18 => "Good afternoon",
        _ => "Good evening",
    };

    /// <summary>The line under the greeting: how many devices, and whether anything needs attention.</summary>
    public static string StatusLine(int devices, int needsAttention)
    {
        if (devices == 0)
        {
            return "Welcome to Orlum";
        }
        var count = devices == 1 ? "1 device" : $"{devices} devices";
        return needsAttention switch
        {
            0 => $"{count} · everything is working",
            1 => $"{count} · 1 thing needs attention",
            _ => $"{count} · {needsAttention} things need attention",
        };
    }

    /// <summary>
    /// The lights summary: a title that says what is on now and a line that says where. With a profile on, the profile is
    /// the title and the line says what it shows ("Evening", "Breathing, orange on all 3 devices"); without one, the
    /// look is the title ("Rainbow wave", "On both devices"). The switch beside it already says on or off, so a title
    /// never says "Lights on".
    /// </summary>
    /// <param name="looks">The look of every device whose lights are on (<c>DevicePreview.Describe</c>); empty when off.</param>
    /// <param name="lit">How many devices have lights at all.</param>
    /// <param name="profile">The name of the profile that is on, or null.</param>
    public static (string Title, string Line) Lights(IReadOnlyList<string> looks, int lit, string? profile)
    {
        if (looks.Count == 0)
        {
            return ("Lights off", "");
        }
        var distinct = looks.Distinct(StringComparer.Ordinal).ToList();
        var what = distinct.Count == 1 ? distinct[0] : "Different looks";
        var where = lit <= 1 ? ""
            : looks.Count >= lit ? (lit == 2 ? "on both devices" : $"on all {lit} devices")
            : $"on {looks.Count} of {lit} devices";
        if (profile is not null)
        {
            return (profile, where.Length > 0 ? $"{what} {where}" : what);
        }
        return (what, where.Length > 0 ? char.ToUpperInvariant(where[0]) + where[1..] : "");
    }

    /// <summary>
    /// The line on a device's card: its kind (or "2 sticks" for memory), then the one fact that matters most: a problem,
    /// else the battery, else the temperature, else what its lights show.
    /// </summary>
    public static string DeviceLine(string kindTitle, int count, string? problem, string? battery, string? temperature, string? look)
    {
        var first = count > 1 ? $"{count} sticks" : kindTitle;
        var fact = problem ?? (battery is not null ? $"Battery {battery}" : temperature ?? look);
        return string.IsNullOrEmpty(fact) ? first : $"{first} · {fact}";
    }

    /// <summary>True when a battery needs charging soon: below <see cref="LowBattery"/> and not charging.</summary>
    public static bool IsLowBattery(double? level, bool? charging) => level is < LowBattery && charging != true;

    /// <summary>A battery that is running out.</summary>
    public static AttentionWords LowBatteryWords(string name, double level) => new(
        string.Create(CultureInfo.CurrentCulture, $"{name} battery is low ({level:0}%)"),
        "Plug it in to charge it soon.",
        null);

    /// <summary>
    /// A device that is not working, or null when its state needs nothing from the person (working, asleep, or a
    /// model Orlum doesn't support yet). The service's own hint is technical, so it stays on the device's page.
    /// </summary>
    /// <returns>The words; its action is "Try again" (look for devices again) or "Open" (the device's page).</returns>
    public static AttentionWords? DeviceWords(string name, DeviceStatus status, bool asleep)
    {
        if (status is DeviceStatus.Ok or DeviceStatus.Unsupported || asleep)
        {
            return null;
        }
        var (title, fix, action) = status switch
        {
            DeviceStatus.Busy => ($"{name} is in use by another app", "Close the other lighting app, then try again.", "Try again"),
            DeviceStatus.AccessDenied => ($"{name} needs permission", "Open it to see how to let Orlum use it.", "Open"),
            DeviceStatus.Offline => ($"{name} can't be reached", "Check that it is plugged in and switched on, then try again.", "Try again"),
            _ => ($"{name} isn't responding", "Unplug it and plug it back in, then try again.", "Try again"),
        };
        return new AttentionWords(title, fix, action);
    }

    /// <summary>Other lighting apps that are running and can change the lights too.</summary>
    public static AttentionWords? ConflictWords(IReadOnlyList<string> apps)
    {
        if (apps.Count == 0)
        {
            return null;
        }
        var names = apps.Count switch
        {
            1 => apps[0],
            2 => $"{apps[0]} and {apps[1]}",
            _ => $"{apps[0]}, {apps[1]} and {apps.Count - 2} more",
        };
        return new AttentionWords(
            apps.Count == 1 ? $"{names} is running" : $"{names} are running",
            "Another lighting app can change your lights too. Close it to keep your look.",
            "Show me");
    }
}
