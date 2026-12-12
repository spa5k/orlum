// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.App.Views.Sections;
using Lightsmith.Client;

namespace Lightsmith.App.Services;

/// <summary>One thing search can find: a page, a section, a setting, a device or a scene.</summary>
/// <param name="Title">What the result list shows ("Pointer speed").</param>
/// <param name="Context">Where it is ("Mouse"), shown after the title; null for pages.</param>
/// <param name="Synonyms">Plain-language words people may type instead ("dpi", "sensitivity").</param>
/// <param name="Target">Where choosing it goes: page, device and section (scrolled to and focused).</param>
public sealed record SearchItem(string Title, string? Context, IReadOnlyList<string> Synonyms, NavRequest Target)
{
    /// <summary>The text of the result in the list (also its accessible name).</summary>
    public override string ToString() => Context is null ? Title : $"{Title} · {Context}";
}

/// <summary>The "Nothing found" row: shown when no item matches; choosing it does nothing.</summary>
public sealed record SearchNothingFound
{
    public static readonly SearchNothingFound Instance = new();

    public override string ToString() => "Nothing found";
}

/// <summary>
/// Sidebar search (task 4.11, design D9): an index built from what exists right now (the sidebar's pages, the sections
/// each connected device's page will show, the sections registered on the open page, a static table of the fixed
/// pages' sections, devices and scenes) with plain-language synonyms. <see cref="Query"/> is a case-insensitive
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
        [NavKeys.Home] = ["start", "overview", "my devices", "status"],
        [NavKeys.Lighting] = ["rgb", "lights", "led", "colour", "color", "effects", "brightness", "sync"],
        [NavKeys.Scenes] = ["profiles", "presets", "moods", "saved lighting"],
        [NavKeys.Cooling] = ["motherboard", "board", "light strips", "argb", "rgb header", "fans", "cooling"],
        [NavKeys.Health] = ["temperature", "processor", "cpu", "load", "usage", "sensors", "readings"],
        [NavKeys.AddDevice] = ["help", "missing device", "not listed", "support", "rescan", "look again", "problems"],
        [NavKeys.Settings] = ["options", "preferences", "theme", "dark mode", "start with windows", "tray", "notifications", "about", "version"],
    };

    /// <summary>Sections of the fixed pages: (page key, section key, title, synonyms). A missing key falls back to a title match.</summary>
    private static readonly (string Page, string Section, string Title, string[] Synonyms)[] FixedSections =
    [
        (NavKeys.Lighting, "effects", "Style", ["effects", "rainbow", "breathing", "colour", "color", "rgb", "brightness"]),
        (NavKeys.Lighting, "devices", "Devices with lights", ["sync", "per device", "lights on", "lights off"]),
        (NavKeys.Scenes, "scenes", "Your scenes", ["profiles", "reorder", "rename", "starter scenes", "new scene"]),
        (NavKeys.Settings, "theme", "Theme", ["dark mode", "light mode", "appearance", "colours of the app"]),
        (NavKeys.Settings, "startup", "Start with Windows", ["autostart", "startup", "launch at sign in", "start minimised"]),
        (NavKeys.Settings, "tray", "Keep running in the tray", ["tray", "close", "background", "notification area"]),
        (NavKeys.Settings, "notifications", "Notifications", ["alerts", "low battery", "disconnected", "toasts"]),
        (NavKeys.Settings, "service", "Service & diagnostics", ["service", "daemon", "diagnostics", "logs", "who changed my lights"]),
        (NavKeys.Settings, "about", "About", ["version", "licence", "license", "credits", "artwork"]),
        (NavKeys.AddDevice, "look-again", "Look again", ["rescan", "scan", "refresh", "detect", "find devices"]),
        (NavKeys.AddDevice, "not-listed", "My device isn't listed", ["missing", "not found", "unsupported", "add support"]),
        (NavKeys.AddDevice, "conflicts", "Other lighting apps", ["conflicts", "openrgb", "vendor app", "other software"]),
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
        _ => [],
    };

    /// <summary>Synonyms for one property id.</summary>
    private static string[] PropertySynonyms(string id) => id switch
    {
        PropertyIds.PointerDpi => ["dpi", "cpi", "sensitivity", "mouse speed"],
        PropertyIds.PointerPollingRateHz => ["polling rate", "report rate", "hz", "response time"],
        PropertyIds.BatteryLevel => ["battery", "charge", "power left"],
        PropertyIds.AudioSidetone or PropertyIds.AudioSidetoneLevel => ["sidetone", "hear my voice", "hear myself"],
        PropertyIds.AudioEqPreset => ["equalizer", "eq", "sound style", "preset"],
        PropertyIds.MicGain => ["mic volume", "gain", "microphone level"],
        PropertyIds.MicMute => ["mute", "mic off"],
        PropertyIds.MicMonitor => ["hear myself", "monitoring"],
        PropertyIds.PowerAutoOffMinutes => ["sleep", "auto off", "timeout", "standby"],
        _ when PropertyIds.IsButtonAction(id) => ["remap", "button mapping", "keybinding"],
        _ when id.StartsWith("audio.eq.band", StringComparison.Ordinal) => ["equalizer", "eq", "bass", "treble"],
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

        // Pages that exist in the sidebar.
        foreach (var e in entries)
        {
            items.Add(new SearchItem(e.Title, null, PageSynonyms.GetValueOrDefault(e.Key, []), new NavRequest(e.Key)));
        }

        // Fixed sections of pages that exist.
        foreach (var (page, section, title, synonyms) in FixedSections)
        {
            if (pageTitles.TryGetValue(page, out var pageTitle))
            {
                items.Add(new SearchItem(title, pageTitle, synonyms, new NavRequest(page, Section: section)));
            }
        }

        // What each connected device's page shows.
        var devices = App.Store.Devices.ToList();
        foreach (var d in devices)
        {
            AddDevice(items, d, devices, pageTitles);
        }

        // Scenes.
        foreach (var scene in SceneService.Ordered(App.Store.Profiles))
        {
            items.Add(new SearchItem(SceneService.DisplayName(scene), "Scene", [scene.Name],
                new NavRequest(NavKeys.Scenes, Section: "scene:" + scene.Name)));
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

    private static void AddDevice(List<SearchItem> items, DeviceItem d, List<DeviceItem> all, Dictionary<string, string> pageTitles)
    {
        var pageKey = d.Kind switch
        {
            _ when NavigationModel.CoolingKinds.Contains(d.Kind) => NavKeys.Cooling,
            DeviceKinds.System => NavKeys.Health,
            _ => NavKeys.ForKind(d.Kind),
        };
        if (!pageTitles.TryGetValue(pageKey, out var pageTitle))
        {
            return;
        }
        var several = all.Count(x => x.Kind == d.Kind) > 1;
        var context = several ? $"{pageTitle}, {d.Name}" : pageTitle;
        var deviceId = several || pageKey == NavKeys.Cooling ? d.Id : null;

        // The device itself, by name.
        items.Add(new SearchItem(d.Name, pageTitle, [d.Vendor, NavigationModel.KindTitle(d.Kind)], new NavRequest(pageKey, deviceId)));

        if (d.Status != DeviceStatus.Ok)
        {
            return; // The page shows the status and hint only.
        }
        var hasProperties = App.Capabilities.HasProperties;
        var plan = DeviceSectionPlanner.Plan(d.Summary, hasProperties,
            App.Properties.GetValues(d.Id), App.Properties.GetUnavailable(d.Id));

        if (pageKey == NavKeys.Cooling)
        {
            if (d.Zones.Count > 0)
            {
                items.Add(new SearchItem("Light strips", context, ["argb", "rgb header", "strip", "connector", "number of lights", "led count"],
                    new NavRequest(pageKey, deviceId, "strips")));
            }
            if (plan.HasCoolingReadings)
            {
                items.Add(new SearchItem("Cooling", context, ["fans", "temperature", "rpm"], new NavRequest(pageKey, deviceId, "cooling")));
            }
            return;
        }
        if (pageKey == NavKeys.Health)
        {
            // System health draws its own cards; offer each reading by name on that page.
            foreach (var spec in App.Properties.GetSpecs(d.Id).Where(s => App.Properties.GetEntry(d.Id, s.Id) is { HasValue: true }))
            {
                items.Add(new SearchItem(spec.Label, pageTitle, PropertySynonyms(spec.Id), new NavRequest(pageKey)));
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
                items.Add(new SearchItem("Lighting", context, SectionSynonyms("lighting"), new NavRequest(pageKey, deviceId, "lighting")));
                continue;
            }
            foreach (var (key, title, specs) in SplitSection(section, d.Kind))
            {
                items.Add(new SearchItem(title, context, SectionSynonyms(key), new NavRequest(pageKey, deviceId, key)));
                foreach (var spec in specs)
                {
                    if (!string.Equals(spec.Label, title, StringComparison.OrdinalIgnoreCase))
                    {
                        items.Add(new SearchItem(spec.Label, context, PropertySynonyms(spec.Id), new NavRequest(pageKey, deviceId, key)));
                    }
                }
            }
        }
    }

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
        if (eq.Count > 0)
        {
            // Bands are found through the section's synonyms; listing ten "Band" rows would crowd the results.
            yield return ("equalizer", "Equalizer", eq.Where(p => p.Id == PropertyIds.AudioEqPreset).ToList());
        }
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
        return scored
            .OrderBy(s => s.Score)
            .ThenBy(s => s.Index)
            .Select(s => s.Item)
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
        if ((item.Context ?? "").Contains(q, StringComparison.OrdinalIgnoreCase) && q.Length >= 3)
        {
            return 9;
        }
        return null;
    }
}
