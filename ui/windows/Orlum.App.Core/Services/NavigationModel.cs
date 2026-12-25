// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>Where a sidebar item sits.</summary>
public enum NavGroup
{
    /// <summary>The list at the top.</summary>
    Main,
    /// <summary>The bottom of the sidebar (Settings).</summary>
    Footer,
}

/// <summary>
/// Stable keys of the pages. The sidebar has only the main ones; a device's page (<see cref="ForKind"/>) and Add a
/// device open from Devices (<see cref="ParentOf"/>).
/// </summary>
public static class NavKeys
{
    public const string Home = "home";
    public const string Devices = "devices";

    /// <summary>The System page: processor, memory, graphics card, fans.</summary>
    public const string Health = "health";
    public const string Lighting = "lighting";
    public const string Profiles = "profiles";
    public const string AddDevice = "add";
    public const string Settings = "settings";
    public const string Search = "search";

    /// <summary>Prefix of the device pages: <c>device:mouse</c>, <c>device:led_strip</c>, …</summary>
    public const string DevicePrefix = "device:";

    public static string ForKind(string kind) => DevicePrefix + kind;

    /// <summary>The device kind of a <c>device:&lt;kind&gt;</c> key, or null.</summary>
    public static string? KindOf(string key) => key.StartsWith(DevicePrefix, StringComparison.Ordinal) ? key[DevicePrefix.Length..] : null;

    /// <summary>The page that shows a device of this kind (This PC has the System page).</summary>
    public static string PageFor(string kind) => kind == DeviceKinds.System ? Health : ForKind(kind);

    /// <summary>The sidebar page a page belongs to: Devices for a device and for Add a device, else itself.</summary>
    public static string ParentOf(string key) => key == AddDevice || KindOf(key) is not null ? Devices : key;
}

/// <summary>
/// Where to go: a page (<see cref="Key"/>, see <see cref="NavKeys"/>), optionally one device on it and a section to
/// scroll to and focus. This is the parameter every shell page receives in <c>OnNavigatedTo</c>.
/// </summary>
/// <param name="Key">Page key (<see cref="NavKeys"/>).</param>
/// <param name="DeviceId">Device to show on a page that can show several.</param>
/// <param name="Section">Section key to scroll to and focus (see <c>PageScaffold.RegisterSection</c>).</param>
public sealed record NavRequest(string Key, string? DeviceId = null, string? Section = null);

/// <summary>One sidebar item computed from the connected devices.</summary>
public sealed record NavEntry(string Key, string Title, string Glyph, NavGroup Group);

/// <summary>
/// Pure navigation builder: the sidebar (short and fixed, like Windows Settings: devices are listed on the Devices page,
/// not here) and the plain names, icons and order of the device kinds.
/// </summary>
public static class NavigationModel
{
    /// <summary>Kinds with the most to set up, listed first.</summary>
    public static readonly IReadOnlyList<string> LeadingKinds =
        [DeviceKinds.Mouse, DeviceKinds.Keyboard, DeviceKinds.Headset, DeviceKinds.Microphone, DeviceKinds.Gpu, DeviceKinds.Motherboard];

    /// <summary>Kinds whose devices share one page and one entry in the device list: a PC has several memory sticks.</summary>
    public static readonly IReadOnlySet<string> GroupedKinds = new HashSet<string>(StringComparer.Ordinal) { DeviceKinds.Dram };

    /// <summary>
    /// Build the sidebar for devices given as (kind, has zones): Home, Devices, Lighting (when some device has lights),
    /// Profiles, System (when the PC reports itself), and Settings at the bottom.
    /// </summary>
    public static IReadOnlyList<NavEntry> Build(IEnumerable<(string Kind, bool HasZones)> devices)
    {
        var list = devices.ToList();
        var entries = new List<NavEntry>
        {
            new(NavKeys.Home, "Home", Glyphs.Home, NavGroup.Main),
            new(NavKeys.Devices, "Devices", Glyphs.Devices, NavGroup.Main),
        };
        if (list.Any(d => d.HasZones))
        {
            entries.Add(new(NavKeys.Lighting, "Lighting", Glyphs.Lighting, NavGroup.Main));
        }
        entries.Add(new(NavKeys.Profiles, "Profiles", Glyphs.Profiles, NavGroup.Main));
        if (list.Any(d => d.Kind == DeviceKinds.System))
        {
            entries.Add(new(NavKeys.Health, "System", Glyphs.System, NavGroup.Main));
        }
        entries.Add(new(NavKeys.Settings, "Settings", Glyphs.Settings, NavGroup.Footer));
        return entries;
    }

    /// <summary>
    /// Position of a kind in lists of devices: <see cref="LeadingKinds"/>, then <see cref="DeviceKinds.All"/> order,
    /// then unknown kinds. Sort stably by this so devices of one kind keep the daemon's order.
    /// </summary>
    public static int KindOrder(string kind)
    {
        for (var i = 0; i < LeadingKinds.Count; i++)
        {
            if (LeadingKinds[i] == kind)
            {
                return i;
            }
        }
        var at = DeviceKinds.All.ToList().IndexOf(kind);
        return LeadingKinds.Count + (at >= 0 ? at : DeviceKinds.All.Count);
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
    public const string Devices = "";
    public const string System = "";
    public const string Board = "";
    public const string Health = "";
    public const string Lighting = "";
    public const string Profiles = "";
    public const string Add = "";
    public const string Settings = "";
    public const string Info = "";
    public const string Warning = "";
    public const string Update = "";
    public const string Help = "";
    public const string Copy = "";
    public const string Check = "";
    public const string Save = "";
    public const string ChevronDown = "";
    public const string Battery = "";
    public const string Plug = "";
    public const string Power = "";
}
