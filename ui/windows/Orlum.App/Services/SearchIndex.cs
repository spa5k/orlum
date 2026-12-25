// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Views.Sections;
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>What a search result is; picks its icon.</summary>
public enum SearchKind
{
    Page,
    Section,
    Setting,
    Device,
    Profile,
    Nothing,
}

/// <summary>One thing search can find: a page, a section, a setting, a device or a profile.</summary>
/// <param name="Title">What the result list shows ("Pointer speed").</param>
/// <param name="Context">The page it is on ("Mouse"), shown under the title; null for pages.</param>
/// <param name="Synonyms">Plain-language words people may type instead ("dpi", "sensitivity").</param>
/// <param name="Target">Where choosing it goes: page, device and section (scrolled to and focused).</param>
/// <param name="Kind">What it is (its icon).</param>
/// <param name="Glyph">Icon override (pages and devices use their sidebar icon).</param>
/// <param name="DeviceName">The device it belongs to when the page shows several of that kind.</param>
public sealed record SearchItem(string Title, string? Context, IReadOnlyList<string> Synonyms, NavRequest Target,
    SearchKind Kind = SearchKind.Section, string? Glyph = null, string? DeviceName = null)
{
    /// <summary>The "Nothing found" row: shown when no item matches; choosing it does nothing.</summary>
    public static readonly SearchItem NothingFound =
        new("Nothing found", "Try another word, such as a device or a setting", [], new NavRequest(""), SearchKind.Nothing);

    /// <summary>Where the result lives: "Devices › Aula F75", "Mouse", or null for a page.</summary>
    public string? Subtitle => DeviceName is null ? Context : Context is null ? DeviceName : $"{Context} › {DeviceName}";

    public bool HasSubtitle => Subtitle is not null;

    /// <summary>Segoe Fluent Icons glyph for the result row.</summary>
    public string Icon => Glyph ?? Kind switch
    {
        SearchKind.Page => Glyphs.Home,
        SearchKind.Setting => "\uE9E9",
        SearchKind.Device => "\uE772",
        SearchKind.Profile => Glyphs.Profiles,
        SearchKind.Nothing => "\uE721",
        _ => "\uE8FD",
    };

    /// <summary>The text of the result in the list (also its accessible name).</summary>
    public override string ToString() => Subtitle is null ? Title : $"{Title}, {Subtitle}";
}

/// <summary>
/// Sidebar search: an index built from what exists right now (the sidebar's pages, the sections
/// each connected device's page will show, the sections registered on the open page, a static table of the fixed
/// pages' sections, devices and profiles) with plain-language synonyms. <see cref="Query"/> is a case-insensitive
/// substring match over titles and synonyms, best matches first, at most seven results. Nothing is indexed for a device
/// that is not connected, so its settings cannot be found.
/// </summary>
public static class SearchIndex
{
    /// <summary>Most results shown at once.</summary>
    public const int MaxResults = 7;

    /// <summary>Synonyms for each page key.</summary>
    private static readonly Dictionary<string, string[]> PageSynonyms = new(StringComparer.Ordinal)
    {
        [NavKeys.Home] = ["start", "overview", "status"],
        [NavKeys.Lighting] = ["rgb", "lights", "led", "colour", "color", "effects", "brightness", "sync"],
        [NavKeys.Profiles] = ["scenes", "looks", "presets", "moods", "saved lighting"],
        [NavKeys.Devices] = ["hardware", "peripherals", "my devices", "connected"],
        [NavKeys.Health] = ["temperature", "processor", "cpu", "memory", "load", "usage", "sensors", "readings", "health", "fans", "cooling"],
        [NavKeys.AddDevice] = ["help", "new device", "support", "problems"],
        [NavKeys.Settings] = ["options", "preferences", "theme", "dark mode", "start with windows", "tray", "notifications", "about", "version"],
    };

    /// <summary>Sections of the fixed pages: (page key, section key, title, synonyms). A missing key falls back to a title match.</summary>
    private static readonly (string Page, string Section, string Title, string[] Synonyms)[] FixedSections =
    [
        (NavKeys.Lighting, "effects", "Effects", ["style", "rainbow", "breathing", "colour", "color", "rgb", "brightness"]),
        (NavKeys.Lighting, "devices", "Devices with lights", ["sync", "per device", "lights on", "lights off"]),
        (NavKeys.Profiles, "profiles", "Your profiles", ["scenes", "reorder", "rename", "new profile"]),
        (NavKeys.Profiles, "ready-made", "Ready-made profiles", ["add a profile", "starter scenes", "fireplace", "ocean", "northern lights", "party", "themes"]),
        (NavKeys.Settings, "theme", "App theme", ["dark mode", "light mode", "appearance", "colours of the app", "theme"]),
        (NavKeys.Settings, "startup", "Start with Windows", ["autostart", "startup", "launch at sign in", "start minimised"]),
        (NavKeys.Settings, "tray", "Keep running in the tray", ["tray", "close", "background", "notification area"]),
        (NavKeys.Settings, "notifications", "Notifications", ["alerts", "toasts"]),
        (NavKeys.Settings, "notifications", "Low battery notification", ["battery warning", "alerts"]),
        (NavKeys.Settings, "notifications", "Device disconnected notification", ["unplugged", "out of range", "alerts"]),
        (NavKeys.Settings, "updates", "Updates", ["update", "new version", "upgrade", "check for updates", "latest version"]),
        (NavKeys.Settings, "about", "About Orlum", ["version", "licence", "license", "source code"]),
        (NavKeys.Settings, "about", "Picture credits", ["artwork", "credits", "images", "attribution"]),
        (NavKeys.Settings, "service", "Service & diagnostics", ["service", "daemon", "diagnostics", "logs", "pipe", "who changed my lights", "warnings"]),
        (NavKeys.AddDevice, "scan", "Look for devices", ["rescan", "scan", "refresh", "detect", "find devices", "look again"]),
        (NavKeys.AddDevice, "added", "Devices added on this PC", ["protocol pack", "trial", "agent", "keep", "custom device"]),
        (NavKeys.AddDevice, "not-listed", "My device isn't listed", ["not listed", "missing", "not found", "unsupported", "add support"]),
        (NavKeys.AddDevice, "conflicts", "Other apps getting in the way", ["conflicts", "openrgb", "vendor app", "other software", "other lighting apps"]),
        (NavKeys.AddDevice, "troubleshooting", "Troubleshooting", ["problems", "not working", "help"]),
    ];

    /// <summary>Synonyms for a device page section key.</summary>
    private static string[] SectionSynonyms(string key) => key switch
    {
        "lighting" => ["rgb", "led", "colour", "color", "effect", "brightness", "lights"],
        "pointer" => ["dpi", "cpi", "sensitivity", "mouse speed", "polling rate"],
        "buttons" => ["remap", "button mapping", "keybinding", "bind", "side buttons", "macro"],
        "battery" => ["charge", "charging", "power left"],
        "connection" => ["wireless", "bluetooth", "usb", "dongle", "signal"],
        "sidetone" => ["sidetone", "hear myself", "monitor my voice"],
        "equalizer" => ["eq", "bass", "treble", "sound style"],
        "audio" => ["sound", "volume"],
        "microphone" => ["mic", "gain", "mute"],
        "power" or "sleep" => ["sleep", "auto off", "power off", "timeout", "standby"],
        "sensors" => ["temperature", "readings", "heat", "load"],
        "fans" => ["fan", "rpm", "cooling"],
        "keys" => ["keyboard", "function keys", "polling rate"],
        "brightness" => ["backlight", "dim", "brighter"],
        _ => [],
    };

    /// <summary>Synonyms for one property id.</summary>
    private static string[] PropertySynonyms(string id) => id switch
    {
        PropertyIds.PointerDpi => ["dpi", "cpi", "sensitivity", "mouse speed"],
        PropertyIds.PointerPollingRateHz => ["polling rate", "report rate", "hz", "response time"],
        "pointer.lift_off" => ["lod", "lift off distance"],
        PropertyIds.PointerSettingsSource => ["onboard", "profile", "memory"],
        "keys.media_first" => ["fn lock", "function keys", "f1", "fn"],
        "keys.switch_mode" => ["key speed", "debounce", "optimization"],
        PropertyIds.BatteryLevel => ["battery", "charge", "power left"],
        PropertyIds.AudioSidetone or PropertyIds.AudioSidetoneLevel => ["sidetone", "hear my voice", "hear myself"],
        PropertyIds.AudioEqPreset => ["equalizer", "eq", "sound style", "preset"],
        PropertyIds.MicGain => ["mic volume", "gain", "microphone level"],
        PropertyIds.MicMute => ["mute", "mic off"],
        PropertyIds.MicMonitor => ["hear myself", "monitoring"],
        PropertyIds.PowerAutoOffMinutes => ["sleep", "auto off", "timeout", "standby"],
        _ when PropertyIds.IsButtonAction(id) => ["remap", "button mapping", "keybinding"],
        _ when id.StartsWith("audio.eq.band", StringComparison.Ordinal) => ["equalizer", "eq", "bass", "treble"],
        _ when id.StartsWith("pointer.wheel", StringComparison.Ordinal) => ["scroll", "wheel", "free spin"],
        _ when id.StartsWith("keys.disable_", StringComparison.Ordinal) => ["disable", "lock", "game mode"],
        _ when id.StartsWith("lighting.", StringComparison.Ordinal) => ["brightness", "backlight"],
        _ when id.StartsWith("temp.", StringComparison.Ordinal) => ["temperature", "heat", "degrees"],
        _ when id.StartsWith("load.", StringComparison.Ordinal) => ["usage", "load", "busy"],
        _ when id.StartsWith("fan.", StringComparison.Ordinal) => ["fan", "rpm", "cooling"],
        _ when id.StartsWith("connection.", StringComparison.Ordinal) => ["wireless", "connection", "signal"],
        _ => [],
    };

    /// <summary>Build the index from the app's current state (UI thread).</summary>
    public static IReadOnlyList<SearchItem> BuildFromApp(IReadOnlyList<NavEntry> entries, string? currentPageKey,
        IReadOnlyList<(string Key, string Title)> currentSections)
    {
        var items = new List<SearchItem>();
        var pageTitles = entries.ToDictionary(e => e.Key, e => e.Title, StringComparer.Ordinal);
        pageTitles[NavKeys.AddDevice] = "Add a device";

        // Pages that exist in the sidebar.
        foreach (var e in entries)
        {
            items.Add(new SearchItem(e.Title, null, PageSynonyms.GetValueOrDefault(e.Key, []), new NavRequest(e.Key), SearchKind.Page, e.Glyph));
        }

        items.Add(new SearchItem("Add a device", pageTitles.GetValueOrDefault(NavKeys.Devices), PageSynonyms[NavKeys.AddDevice],
            new NavRequest(NavKeys.AddDevice), SearchKind.Page, Glyphs.Add));

        // Fixed sections of pages that exist.
        foreach (var (page, section, title, synonyms) in FixedSections)
        {
            if (pageTitles.TryGetValue(page, out var pageTitle))
            {
                items.Add(new SearchItem(title, pageTitle, synonyms, new NavRequest(page, Section: section)));
            }
        }

        // What each connected device's page shows.
        foreach (var d in App.Store.Devices)
        {
            AddDevice(items, d, pageTitles);
        }

        // Profiles.
        foreach (var profile in ProfileService.Ordered(App.Store.Profiles))
        {
            items.Add(new SearchItem(ProfileService.DisplayName(profile), "Profiles", [profile.Name],
                new NavRequest(NavKeys.Profiles, Section: "profile:" + profile.Name), SearchKind.Profile));
        }

        // Sections registered on the open page that the tables above do not know (e.g. sections a page adds later).
        if (currentPageKey is not null && pageTitles.TryGetValue(currentPageKey, out var currentTitle))
        {
            foreach (var (key, title) in currentSections)
            {
                if (!items.Any(i => i.Target.Key == currentPageKey && string.Equals(i.Target.Section, key, StringComparison.OrdinalIgnoreCase)))
                {
                    items.Add(new SearchItem(title, currentTitle, SectionSynonyms(key), new NavRequest(currentPageKey, Section: key)));
                }
            }
        }
        return items;
    }

    private static void AddDevice(List<SearchItem> items, DeviceItem d, Dictionary<string, string> pageTitles)
    {
        // Every device has its own page, named after it; This PC is the System page.
        var pageKey = NavKeys.PageFor(d.Kind);
        var isSystem = pageKey == NavKeys.Health;
        var context = isSystem ? pageTitles.GetValueOrDefault(pageKey, "System") : "Devices";
        var device = isSystem ? null : d.Name;
        var deviceId = isSystem ? null : d.Id;

        // The device itself, by name.
        items.Add(new SearchItem(d.Name, context, [d.Vendor, NavigationModel.KindTitle(d.Kind)], new NavRequest(pageKey, deviceId),
            SearchKind.Device, NavigationModel.KindGlyph(d.Kind)));

        if (d.Status != DeviceStatus.Ok)
        {
            return; // The page shows the status and hint only.
        }
        var hasProperties = App.Capabilities.HasProperties;
        var plan = DeviceSectionPlanner.Plan(d.Summary, hasProperties,
            App.Properties.GetValues(d.Id), App.Properties.GetUnavailable(d.Id));

        if (isSystem)
        {
            // The System page draws its own cards; offer each reading by name on that page.
            foreach (var spec in App.Properties.GetSpecs(d.Id).Where(s => App.Properties.GetEntry(d.Id, s.Id) is { HasValue: true }))
            {
                items.Add(new SearchItem(spec.Label, context, PropertySynonyms(spec.Id), new NavRequest(pageKey, Section: HealthSection(spec.Id)), SearchKind.Setting));
            }
            return;
        }
        if (plan.Mode != DevicePageMode.Controls)
        {
            return;
        }
        foreach (var section in plan.Sections)
        {
            if (section.Kind == DeviceSectionKind.Lighting)
            {
                items.Add(new SearchItem("Lighting", context, SectionSynonyms("lighting"), new NavRequest(pageKey, deviceId, "lighting"), DeviceName: device));
                continue;
            }
            foreach (var (key, title, specs) in SplitSection(section, d.Kind))
            {
                // A section named after its main setting ("Hear my voice") is that setting: it stays when settings win.
                var isSetting = specs.Any(spec => string.Equals(PropertySections.Describe(spec, d.Kind).Title, title, StringComparison.OrdinalIgnoreCase));
                items.Add(new SearchItem(title, context, SectionSynonyms(key), new NavRequest(pageKey, deviceId, key),
                    isSetting ? SearchKind.Setting : SearchKind.Section, DeviceName: device));
                foreach (var spec in specs)
                {
                    // The words the page uses for the setting ("Go to sleep when not used"), with the service's label as a synonym.
                    var label = PropertySections.Describe(spec, d.Kind).Title;
                    if (!string.Equals(label, title, StringComparison.OrdinalIgnoreCase))
                    {
                        items.Add(new SearchItem(label, context, [.. PropertySynonyms(spec.Id), spec.Label], new NavRequest(pageKey, deviceId, key),
                            SearchKind.Setting, DeviceName: device));
                    }
                }
            }
        }
    }

    /// <summary>The System page section that shows a reading (null: the top of the page).</summary>
    private static string? HealthSection(string id) =>
        id.StartsWith("temp.", StringComparison.Ordinal) ? "temperatures"
        : id.StartsWith("load.", StringComparison.Ordinal) ? "load"
        : id.StartsWith("fan.", StringComparison.Ordinal) ? "fans"
        : null;

    /// <summary>The page sections a planner section becomes (Audio splits like <c>PropertySections</c> does).</summary>
    private static IEnumerable<(string Key, string Title, IReadOnlyList<PropertySpec> Specs)> SplitSection(DevicePageSection section, string deviceKind)
    {
        if (section.Kind != DeviceSectionKind.Audio)
        {
            yield return (PropertySections.SectionKey(section.Kind), PropertySections.SectionTitle(section.Kind, deviceKind), section.Properties);
            yield break;
        }
        var sidetone = section.Properties.Where(p => p.Id.StartsWith("audio.sidetone", StringComparison.Ordinal)).ToList();
        var eq = section.Properties.Where(p => p.Id == PropertyIds.AudioEqPreset || p.Id.StartsWith("audio.eq.band", StringComparison.Ordinal)).ToList();
        var rest = section.Properties.Except(sidetone).Except(eq).ToList();
        if (sidetone.Count > 0)
        {
            yield return ("sidetone", "Hear my voice", sidetone);
        }
        // The equalizer is not shown on the sound devices' pages, so search doesn't offer it either.
        if (rest.Count > 0)
        {
            yield return ("audio", "Sound", rest);
        }
    }

    /// <summary>Best matches for <paramref name="text"/> (case-insensitive substring over titles and synonyms), at most <see cref="MaxResults"/>.</summary>
    public static IReadOnlyList<SearchItem> Query(IReadOnlyList<SearchItem> items, string text, int max = MaxResults)
    {
        var q = text.Trim().ToLowerInvariant();
        if (q.Length == 0)
        {
            return [];
        }
        var scored = new List<(int Score, int Index, SearchItem Item)>();
        for (var i = 0; i < items.Count; i++)
        {
            if (Score(items[i], q) is { } s)
            {
                scored.Add((s, i, items[i]));
            }
        }
        var ordered = scored.OrderBy(s => s.Score).ThenBy(s => s.Index).Select(s => s.Item).ToList();
        // A section and a setting in it lead to the same place: keep the setting ("Pointer speed", not "Pointer").
        var settingTargets = ordered.Where(i => i.Kind == SearchKind.Setting).Select(i => i.Target).ToHashSet();
        return ordered
            .Where(i => i.Kind != SearchKind.Section || i.Target.Section is null || !settingTargets.Contains(i.Target))
            .DistinctBy(i => i.ToString(), StringComparer.OrdinalIgnoreCase)
            .Take(max)
            .ToList();
    }

    private static int? Score(SearchItem item, string q)
    {
        var title = item.Title.ToLowerInvariant();
        if (title == q)
        {
            return 0;
        }
        if (title.StartsWith(q, StringComparison.Ordinal))
        {
            return 1;
        }
        if (title.Split(' ', '-', '&').Any(w => w.StartsWith(q, StringComparison.Ordinal)))
        {
            return 2;
        }
        if (title.Contains(q, StringComparison.Ordinal))
        {
            return 3;
        }
        int? best = null;
        foreach (var syn in item.Synonyms)
        {
            var s = syn.ToLowerInvariant();
            int? score = s == q ? 4
                : s.StartsWith(q, StringComparison.Ordinal) ? 5
                : s.Contains(q, StringComparison.Ordinal) ? 6
                : s.Length >= 3 && q.Contains(s, StringComparison.Ordinal) ? 7
                : null;
            if (score is not null && (best is null || score < best))
            {
                best = score;
            }
        }
        if (best is not null)
        {
            return best;
        }
        if ((item.Subtitle ?? "").Contains(q, StringComparison.OrdinalIgnoreCase) && q.Length >= 3)
        {
            return 9;
        }
        return null;
    }
}
