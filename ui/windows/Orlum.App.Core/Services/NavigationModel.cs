// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>Sidebar group an item belongs to (design D2). Groups appear in this order.</summary>
public enum NavGroup
{
    /// <summary>Home (top, no header).</summary>
    Top,
    /// <summary>Lighting and Scenes, under Home (no header).</summary>
    Lighting,
    /// <summary>"Devices": one item per connected device kind.</summary>
    Devices,
    /// <summary>"This PC": Cooling &amp; lights, System health.</summary>
    ThisPc,
    /// <summary>Footer: Add a device, Settings (the scene switcher sits above them).</summary>
    Footer,
}

/// <summary>Stable keys of the sidebar items and pages. Device kind pages use <see cref="ForKind"/>.</summary>
public static class NavKeys
{
    public const string Home = "home";
    public const string Cooling = "cooling";
    public const string Health = "health";
    public const string Lighting = "lighting";
    public const string Scenes = "scenes";
    public const string AddDevice = "add";
    public const string Settings = "settings";
    public const string Search = "search";

    /// <summary>Prefix of the device kind pages: <c>device:mouse</c>, <c>device:led_strip</c>, …</summary>
    public const string DevicePrefix = "device:";

    public static string ForKind(string kind) => DevicePrefix + kind;

    /// <summary>The device kind of a <c>device:&lt;kind&gt;</c> key, or null.</summary>
    public static string? KindOf(string key) => key.StartsWith(DevicePrefix, StringComparison.Ordinal) ? key[DevicePrefix.Length..] : null;
}

/// <summary>
/// Where to go: a page (<see cref="Key"/>, see <see cref="NavKeys"/>), optionally one device on it and a section to
/// scroll to and focus. This is the parameter every shell page receives in <c>OnNavigatedTo</c>.
/// </summary>
/// <param name="Key">Page key (<see cref="NavKeys"/>).</param>
/// <param name="DeviceId">Device to show on a page that can show several (device kind pages, Cooling &amp; lights).</param>
/// <param name="Section">Section key to scroll to and focus (see <c>PageScaffold.RegisterSection</c>).</param>
public sealed record NavRequest(string Key, string? DeviceId = null, string? Section = null);

/// <summary>One sidebar item computed from the connected devices.</summary>
public sealed record NavEntry(string Key, string Title, string Glyph, NavGroup Group);

/// <summary>
/// Pure navigation builder (design D2, task 3.2): which sidebar items exist for the devices the daemon knows, in a
/// fixed order so items only appear and disappear, never move.
/// </summary>
public static class NavigationModel
{
    /// <summary>Kinds with a tailored page, in sidebar order.</summary>
    public static readonly IReadOnlyList<string> TailoredKinds =
        [DeviceKinds.Mouse, DeviceKinds.Keyboard, DeviceKinds.Headset, DeviceKinds.Microphone, DeviceKinds.Gpu];

    /// <summary>Kinds shown on Cooling &amp; lights instead of a device item.</summary>
    public static readonly IReadOnlySet<string> CoolingKinds =
        new HashSet<string>(StringComparer.Ordinal) { DeviceKinds.Motherboard, DeviceKinds.Cooler, DeviceKinds.FanHub };

    /// <summary>
    /// Build the sidebar for devices given as (kind, has zones). Order: Home; Lighting; Scenes; Devices (tailored kinds, then every other
    /// kind in <see cref="DeviceKinds.All"/> order, then unknown kinds alphabetically); This PC;
    /// footer. <paramref name="devices"/> may contain offline devices: an item stays until the daemon removes the device.
    /// </summary>
    public static IReadOnlyList<NavEntry> Build(IEnumerable<(string Kind, bool HasZones)> devices)
    {
        var list = devices.ToList();
        var kinds = list.Select(d => d.Kind).ToHashSet(StringComparer.Ordinal);
        var entries = new List<NavEntry> { new(NavKeys.Home, "Home", Glyphs.Home, NavGroup.Top) };
        // Lighting and Scenes act on every device, so they sit with Home above the per-device groups.
        if (list.Any(d => d.HasZones))
        {
            entries.Add(new(NavKeys.Lighting, "Lighting", Glyphs.Lighting, NavGroup.Lighting));
        }
        entries.Add(new(NavKeys.Scenes, "Scenes", Glyphs.Scenes, NavGroup.Lighting));

        foreach (var kind in DeviceKindOrder(kinds))
        {
            entries.Add(new(NavKeys.ForKind(kind), KindTitle(kind), KindGlyph(kind), NavGroup.Devices));
        }
        if (kinds.Overlaps(CoolingKinds))
        {
            entries.Add(new(NavKeys.Cooling, "Cooling & lights", Glyphs.Board, NavGroup.ThisPc));
        }
        if (kinds.Contains(DeviceKinds.System))
        {
            entries.Add(new(NavKeys.Health, "System health", Glyphs.Health, NavGroup.ThisPc));
        }
        entries.Add(new(NavKeys.AddDevice, "Add a device", Glyphs.Add, NavGroup.Footer));
        entries.Add(new(NavKeys.Settings, "Settings", Glyphs.Settings, NavGroup.Footer));
        return entries;
    }

    /// <summary>The kinds that get a Devices item, in their fixed order.</summary>
    public static IEnumerable<string> DeviceKindOrder(IReadOnlySet<string> kinds)
    {
        var excluded = new HashSet<string>(CoolingKinds, StringComparer.Ordinal) { DeviceKinds.System };
        foreach (var k in TailoredKinds)
        {
            if (kinds.Contains(k))
            {
                yield return k;
            }
        }
        foreach (var k in DeviceKinds.All)
        {
            if (kinds.Contains(k) && !TailoredKinds.Contains(k) && !excluded.Contains(k))
            {
                yield return k;
            }
        }
        foreach (var k in kinds.Where(k => !DeviceKinds.All.Contains(k) && !excluded.Contains(k)).Order(StringComparer.Ordinal))
        {
            yield return k;
        }
    }

    /// <summary>Plain-language name of a device kind, as the sidebar and page titles show it.</summary>
    public static string KindTitle(string kind) => kind switch
    {
        DeviceKinds.Mouse => "Mouse",
        DeviceKinds.Keyboard => "Keyboard",
        DeviceKinds.Headset => "Headset",
        DeviceKinds.Microphone => "Microphone",
        DeviceKinds.Gpu => "Graphics card",
        DeviceKinds.Motherboard => "Motherboard",
        DeviceKinds.Dram => "Memory",
        DeviceKinds.Mousepad => "Mouse pad",
        DeviceKinds.Cooler => "Cooler",
        DeviceKinds.FanHub => "Fan controller",
        DeviceKinds.LedStrip => "Light strip",
        DeviceKinds.Light => "Lights",
        DeviceKinds.Speaker => "Speakers",
        DeviceKinds.System => "This PC",
        DeviceKinds.Other => "Other devices",
        _ => Humanize(kind),
    };

    /// <summary>Lower-case noun for sentences ("Saved on the mouse").</summary>
    public static string KindNoun(string kind) => kind switch
    {
        DeviceKinds.Gpu => "graphics card",
        DeviceKinds.Dram => "memory",
        DeviceKinds.Light => "light",
        DeviceKinds.Speaker => "speaker",
        DeviceKinds.Other or DeviceKinds.System => "device",
        _ => KindTitle(kind).ToLowerInvariant(),
    };

    /// <summary>Segoe Fluent Icons glyph for a device kind.</summary>
    public static string KindGlyph(string kind) => kind switch
    {
        DeviceKinds.Mouse => "",
        DeviceKinds.Keyboard => "",
        DeviceKinds.Headset => "",
        DeviceKinds.Microphone => "",
        DeviceKinds.Gpu => "",
        DeviceKinds.Motherboard or DeviceKinds.Cooler or DeviceKinds.FanHub => Glyphs.Board,
        DeviceKinds.Dram => "",
        DeviceKinds.LedStrip or DeviceKinds.Light => Glyphs.Lighting,
        DeviceKinds.Speaker => "",
        DeviceKinds.Mousepad => "",
        DeviceKinds.System => "",
        _ => "",
    };

    private static string Humanize(string kind)
    {
        var s = kind.Replace('_', ' ').Trim();
        return s.Length == 0 ? "Device" : char.ToUpperInvariant(s[0]) + s[1..];
    }
}

/// <summary>Segoe Fluent Icons glyphs shared by the shell and pages.</summary>
public static class Glyphs
{
    public const string Home = "";
    public const string Board = "";
    public const string Health = "";
    public const string Lighting = "";
    public const string Scenes = "";
    public const string Add = "";
    public const string Settings = "";
    public const string Info = "";
    public const string Warning = "";
    public const string Help = "";
    public const string Copy = "";
    public const string Check = "";
    public const string Save = "";
    public const string ChevronDown = "";
    public const string Battery = "";
    public const string Plug = "";
    public const string Power = "";
}
