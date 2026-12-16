// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text;
using Orlum.Client;
using Microsoft.UI.Xaml.Controls;
using Windows.UI;

namespace Orlum.App.Services;

/// <summary>
/// Scene operations shared by the sidebar scene switcher (design D3), the Scenes page and the tray: ordering,
/// display names, icons, loading with outcome reporting, saving the current lighting and the starter scenes. A scene
/// is a profile (<c>profiles.*</c>); metadata is only sent when the daemon announced <c>scene_meta</c> (design D12).
/// </summary>
public static class SceneService
{
    /// <summary>Scenes in display order: <c>order</c> ascending (unset last), then display name.</summary>
    public static IReadOnlyList<ProfileSummary> Ordered(IEnumerable<ProfileSummary> profiles) =>
        profiles.Where(p => p.Valid != false && p.Name != RestoreProfile)
            .OrderBy(p => p.Order ?? int.MaxValue)
            .ThenBy(DisplayName, StringComparer.CurrentCultureIgnoreCase)
            .ToList();

    /// <summary>The name people see: <c>display_name</c>, else the profile name.</summary>
    public static string DisplayName(ProfileSummary p) => string.IsNullOrWhiteSpace(p.DisplayName) ? p.Name : p.DisplayName!;

    /// <summary>The scene's preview colours (up to <paramref name="max"/>), or empty.</summary>
    public static IReadOnlyList<Color> PreviewColors(ProfileSummary p, int max = 8) =>
        (p.Preview?.Colors ?? []).Take(max).Select(ParseColor).ToList();

    /// <summary>Glyph for a scene icon id (<see cref="SceneIcons"/>); unknown ids use the scene glyph.</summary>
    public static string Glyph(string? icon) => icon switch
    {
        SceneIcons.Power => "",
        SceneIcons.Work => "",
        SceneIcons.Moon => "",
        SceneIcons.Sun => "",
        SceneIcons.Game => "",
        SceneIcons.Film => "",
        SceneIcons.Music => "",
        SceneIcons.Focus => "",
        SceneIcons.Party => "",
        SceneIcons.Sleep => "",
        SceneIcons.Heart => "",
        _ => Glyphs.Scenes,
    };

    /// <summary>
    /// Load a scene (<c>profiles.load</c>). Devices that failed are reported on the current page; absent devices
    /// (unplugged) are not an error. Returns true when the call went through.
    /// </summary>
    public static async Task<bool> LoadAsync(ProfileSummary scene)
    {
        if (await LoadQuietlyAsync(scene) is not { } failed)
        {
            return false;
        }
        if (failed.Count > 0)
        {
            App.Shell.ShowMessage(InfoBarSeverity.Warning, $"{DisplayName(scene)} is on, but not on every device",
                string.Join("\n", failed.Select(f => $"{f.Device}: {f.Why}")));
        }
        return true;
    }

    /// <summary>
    /// Load a scene and return the devices that did not take it (name and plain reason) for the caller to show; null
    /// when the call failed (that error is shown).
    /// </summary>
    public static async Task<IReadOnlyList<(string Device, string Why)>?> LoadQuietlyAsync(ProfileSummary scene)
    {
        try
        {
            var result = await App.Connection.RequireClient().LoadProfileAsync(scene.Name, wait: true);
            return result.Failures.Select(f => (App.Store.FindDevice(f.Id)?.Name ?? f.Id, f.Message ?? "it did not respond")).ToList();
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError($"Couldn't switch to {DisplayName(scene)}", ex);
            return null;
        }
    }

    /// <summary>A valid profile name for a typed scene name ("Movie night" → <c>movie-night</c>).</summary>
    public static string NameFor(string displayName, IEnumerable<string> taken)
    {
        var sb = new StringBuilder();
        foreach (var ch in displayName.Trim().ToLowerInvariant())
        {
            if (ch is >= 'a' and <= 'z' or >= '0' and <= '9')
            {
                sb.Append(ch);
            }
            else if ((ch is ' ' or '-' or '_') && sb.Length > 0 && sb[^1] != '-')
            {
                sb.Append('-');
            }
        }
        var slug = sb.ToString().Trim('-');
        if (slug.Length > 48)
        {
            slug = slug[..48].Trim('-');
        }
        if (slug.Length == 0 || IsReserved(slug))
        {
            slug = slug.Length == 0 ? "scene" : slug + "-scene";
        }
        var set = taken.ToHashSet(StringComparer.OrdinalIgnoreCase);
        var name = slug;
        for (var i = 2; set.Contains(name); i++)
        {
            name = $"{slug}-{i}";
        }
        return name;
    }

    /// <summary>
    /// Save the current lighting as a new scene. The display name and icon are only sent with <c>scene_meta</c>.
    /// Returns the saved profile name, or null when it failed (the error is shown).
    /// </summary>
    public static async Task<string?> SaveCurrentAsync(string displayName, string? icon = null)
    {
        var name = NameFor(displayName, App.Store.Profiles.Select(p => p.Name));
        var meta = App.Capabilities.HasSceneMeta;
        try
        {
            await App.Connection.RequireClient().SaveProfileAsync(name, overwrite: false,
                displayName: meta ? displayName.Trim() : null, icon: meta ? icon : null);
            return name;
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError("Couldn't save the scene", ex);
            return null;
        }
    }

    private sealed record Starter(string Name, string DisplayName, string Icon, int Order);

    private static readonly Starter[] Starters =
    [
        new("lights-off", "Lights off", SceneIcons.Power, 10),
        new("work", "Work", SceneIcons.Work, 20),
        new("evening", "Evening", SceneIcons.Moon, 30),
        new("gaming", "Gaming", SceneIcons.Game, 40),
    ];

    private const string RestoreProfile = "starter-restore-tmp";

    /// <summary>
    /// Create the four starter scenes the same way as <c>orlum scene starter</c>: remember the lighting in a
    /// temporary scene, set and save each starter, then put the lighting back and remove the temporary scene.
    /// Existing starter scenes are kept. Returns how many were created (the error is shown on failure).
    /// </summary>
    public static async Task<int> CreateStarterScenesAsync()
    {
        var created = 0;
        try
        {
            var client = App.Connection.RequireClient();
            var existing = (await client.ListProfilesAsync()).Select(p => p.Name).ToHashSet(StringComparer.Ordinal);
            var todo = Starters.Where(s => !existing.Contains(s.Name)).ToList();
            if (todo.Count == 0)
            {
                return 0;
            }
            var before = await client.GetStateAsync();
            await client.SaveProfileAsync(RestoreProfile, overwrite: true);
            try
            {
                foreach (var s in todo)
                {
                    var result = s.Name switch
                    {
                        "lights-off" => await client.OffAsync("all", wait: true),
                        "work" => await client.SetColorAsync("all", "#fff1dc", 0.7f, wait: true),
                        "evening" => await client.SetEffectAsync("all", "breathing",
                            new Dictionary<string, object?> { ["color"] = "#ffb05c" }, 0.35f, wait: true),
                        _ => await client.SetEffectAsync("all", "rainbow-wave", null, 1.0f, wait: true),
                    };
                    if (!result.AnySucceeded && result.Devices.Count > 0)
                    {
                        break;
                    }
                    var meta = App.Capabilities.HasSceneMeta;
                    await client.SaveProfileAsync(s.Name, overwrite: true,
                        displayName: meta ? s.DisplayName : null, icon: meta ? s.Icon : null, order: meta ? s.Order : null);
                    created++;
                }
            }
            finally
            {
                try
                {
                    await client.LoadProfileAsync(RestoreProfile, wait: true);
                }
                finally
                {
                    await client.DeleteProfileAsync(RestoreProfile);
                }
                if (before.ActiveProfile is { } active && todo.All(s => s.Name != active))
                {
                    try
                    {
                        await client.LoadProfileAsync(active, wait: true);
                    }
                    catch (OrlumException)
                    {
                        // The earlier scene is gone; the lighting is back anyway.
                    }
                }
            }
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError("Couldn't create the starter scenes", ex);
        }
        return created;
    }

    private static bool IsReserved(string slug) =>
        slug is "con" or "prn" or "aux" or "nul"
        || (slug.Length == 4 && (slug.StartsWith("com", StringComparison.Ordinal) || slug.StartsWith("lpt", StringComparison.Ordinal)) && char.IsDigit(slug[3]));

    private static Color ParseColor(string hex) =>
        ColorUtil.TryParseHex(hex, out var r, out var g, out var b) ? Color.FromArgb(255, r, g, b) : Color.FromArgb(255, 0x80, 0x80, 0x80);
}
