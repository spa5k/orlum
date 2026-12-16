// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text;
using Orlum.Client;
using Microsoft.UI.Xaml.Controls;
using Windows.UI;

namespace Orlum.App.Services;

/// <summary>
/// Profile operations shared by Home, the Profiles page and the tray: ordering, display names, icons, loading with
/// outcome reporting, saving the current lighting and adding ready-made profiles; metadata is only sent when the daemon announced <c>scene_meta</c> (design D12).
/// </summary>
public static class ProfileService
{
    /// <summary>Profiles in display order: <c>order</c> ascending (unset last), then display name.</summary>
    public static IReadOnlyList<ProfileSummary> Ordered(IEnumerable<ProfileSummary> profiles) =>
        profiles.Where(p => p.Valid != false)
            .OrderBy(p => p.Order ?? int.MaxValue)
            .ThenBy(DisplayName, StringComparer.CurrentCultureIgnoreCase)
            .ToList();

    /// <summary>The name people see: <c>display_name</c>, else the profile name.</summary>
    public static string DisplayName(ProfileSummary p) => string.IsNullOrWhiteSpace(p.DisplayName) ? p.Name : p.DisplayName!;

    /// <summary>The profile's preview colours (up to <paramref name="max"/>), or empty.</summary>
    public static IReadOnlyList<Color> PreviewColors(ProfileSummary p, int max = 8) =>
        (p.Preview?.Colors ?? []).Take(max).Select(ParseColor).ToList();

    /// <summary>Glyph for a profile icon id (<see cref="ProfileIcons"/>); unknown ids use the profile glyph.</summary>
    public static string Glyph(string? icon) => icon switch
    {
        ProfileIcons.Power => "",
        ProfileIcons.Work => "",
        ProfileIcons.Moon => "",
        ProfileIcons.Sun => "",
        ProfileIcons.Game => "",
        ProfileIcons.Film => "",
        ProfileIcons.Music => "",
        ProfileIcons.Focus => "",
        ProfileIcons.Party => "",
        ProfileIcons.Sleep => "",
        ProfileIcons.Heart => "",
        ProfileIcons.Fire => "\uECAD",
        ProfileIcons.Water => "\uEB42",
        ProfileIcons.Star => "\uE734",
        ProfileIcons.Leaf => "\uEC0A",
        ProfileIcons.Cloud => "\uE753",
        _ => Glyphs.Profiles,
    };

    /// <summary>
    /// Load a profile (<c>profiles.load</c>). Devices that failed are reported on the current page; absent devices
    /// (unplugged) are not an error. Returns true when the call went through.
    /// </summary>
    public static async Task<bool> LoadAsync(ProfileSummary profile)
    {
        if (await LoadQuietlyAsync(profile) is not { } failed)
        {
            return false;
        }
        if (failed.Count > 0)
        {
            App.Shell.ShowMessage(InfoBarSeverity.Warning, $"{DisplayName(profile)} is on, but not on every device",
                string.Join("\n", failed.Select(f => $"{f.Device}: {f.Why}")));
        }
        return true;
    }

    /// <summary>
    /// Load a profile and return the devices that did not take it (name and plain reason) for the caller to show; null
    /// when the call failed (that error is shown).
    /// </summary>
    public static async Task<IReadOnlyList<(string Device, string Why)>?> LoadQuietlyAsync(ProfileSummary profile)
    {
        try
        {
            var result = await App.Connection.RequireClient().LoadProfileAsync(profile.Name, wait: true);
            return result.Failures.Select(f => (App.Store.FindDevice(f.Id)?.Name ?? f.Id, f.Message ?? "it did not respond")).ToList();
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError($"Couldn't switch to {DisplayName(profile)}", ex);
            return null;
        }
    }

    /// <summary>A valid profile name for a typed profile name ("Movie night" → <c>movie-night</c>).</summary>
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
            slug = slug.Length == 0 ? "profile" : slug + "-profile";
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
    /// Save the current lighting as a new profile. The display name and icon are only sent with <c>scene_meta</c>.
    /// Returns the saved profile name, or null when it failed (the error is shown).
    /// </summary>
    public static async Task<string?> SaveCurrentAsync(string displayName, string? icon = null)
    {
        var name = NameFor(displayName, App.Store.Profiles.Select(p => p.Name));
        var meta = App.Capabilities.HasProfileMeta;
        try
        {
            await App.Connection.RequireClient().SaveProfileAsync(name, overwrite: false,
                displayName: meta ? displayName.Trim() : null, icon: meta ? icon : null);
            return name;
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError("Couldn't save the profile", ex);
            return null;
        }
    }

    /// <summary>
    /// Add ready-made profiles without changing the lights. Returns how many were added; null when it failed (the error
    /// is shown).
    /// </summary>
    public static async Task<int?> AddReadyMadeAsync(IReadOnlyList<ReadyMadeProfile> profiles)
    {
        try
        {
            return (await App.Connection.RequireClient().AddProfilesAsync(profiles.Select(p => p.Name))).Created.Count;
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError(profiles.Count == 1 ? $"Couldn't add {profiles[0].DisplayName}" : "Couldn't add the profiles", ex);
            return null;
        }
    }

    private static bool IsReserved(string slug) =>
        slug is "con" or "prn" or "aux" or "nul"
        || (slug.Length == 4 && (slug.StartsWith("com", StringComparison.Ordinal) || slug.StartsWith("lpt", StringComparison.Ordinal)) && char.IsDigit(slug[3]));

    private static Color ParseColor(string hex) =>
        ColorUtil.TryParseHex(hex, out var r, out var g, out var b) ? Color.FromArgb(255, r, g, b) : Color.FromArgb(255, 0x80, 0x80, 0x80);
}
