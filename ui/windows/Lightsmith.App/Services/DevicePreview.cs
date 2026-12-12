// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Text.Json;
using Lightsmith.Client;
using Windows.UI;

namespace Lightsmith.App.Services;

/// <summary>
/// Light previews for one device (design D7): renders its desired source with <see cref="EffectPreview"/> over the
/// device's zones (in daemon zone order, like the daemon's own layout) and splits the frame per zone, for
/// <c>DeviceArt.ZoneColors</c> and the strip previews. Also describes a source in plain words for screen readers and
/// summaries. These are approximations, labelled "Preview"; they are not read back from the device.
/// </summary>
public static class DevicePreview
{
    /// <summary>One frame: daemon zone name → one colour per light.</summary>
    public static Dictionary<string, IReadOnlyList<Color>> ZoneColors(
        IReadOnlyList<ZoneSummary> zones, Source? source, float brightness, double timeSeconds)
    {
        var result = new Dictionary<string, IReadOnlyList<Color>>(StringComparer.Ordinal);
        if (zones.Count == 0)
        {
            return result;
        }
        var positions = EffectPreview.BuildDeviceLayout(zones);
        var frame = EffectPreview.RenderSource(source, brightness, positions, timeSeconds);
        var at = 0;
        foreach (var zone in zones)
        {
            var n = Math.Max(0, zone.LedCount);
            var colors = new Color[n];
            for (var i = 0; i < n && at + i < frame.Length; i++)
            {
                var c = frame[at + i];
                colors[i] = Color.FromArgb(255, c.R, c.G, c.B);
            }
            at += n;
            result[zone.Name] = colors;
        }
        return result;
    }

    /// <summary>The colours of one zone in a static source (per-light lists are split by zone), or null.</summary>
    public static IReadOnlyList<string>? StaticZoneColors(IReadOnlyList<ZoneSummary> zones, Source? source, string zoneName)
    {
        if (source is not StaticSource s || s.Colors.Count == 0)
        {
            return null;
        }
        if (s.Colors.Count == 1)
        {
            return s.Colors;
        }
        var at = 0;
        foreach (var z in zones)
        {
            var n = Math.Max(0, z.LedCount);
            if (string.Equals(z.Name, zoneName, StringComparison.Ordinal))
            {
                return Enumerable.Range(at, n).Select(i => i < s.Colors.Count ? s.Colors[i] : s.Colors[^1]).ToList();
            }
            at += n;
        }
        return null;
    }

    /// <summary>Whether a zone is lit: not off, unmanaged or a static colour list that is all black for that zone.</summary>
    public static bool IsZoneLit(IReadOnlyList<ZoneSummary> zones, Source? source, string zoneName) => source switch
    {
        OffSource => false,
        // Not set by Lightsmith: the device shows whatever it last had, which is normally lit (matches the master switch).
        null => true,
        StaticSource => StaticZoneColors(zones, source, zoneName) is { } colors && colors.Any(c => !IsBlack(c)),
        _ => true,
    };

    /// <summary>Plain description of what a source looks like: "Red", "Rainbow wave", "Off", "Not set by Lightsmith".</summary>
    public static string Describe(Source? source, IReadOnlyList<EffectInfo>? effects = null) => source switch
    {
        null => "Not set by Lightsmith",
        OffSource => "Off",
        StaticSource s when s.Colors.Count == 0 => "Off",
        StaticSource s when s.Colors.Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1 =>
            IsBlack(s.Colors[0]) ? "Off" : ColorNames.Describe(s.Colors[0]),
        StaticSource => "Several colours",
        EffectSource e => EffectName(e.EffectId, effects) + EffectColorSuffix(e.Params),
        HardwareModeSource h => $"Built-in effect: {ParamEditorLabel(h.ModeName)}",
        ExternalSource => "Set by another app",
        _ => "Unknown",
    };

    /// <summary>Text alternative for a preview: "60 lights, red" / "1 light, rainbow wave".</summary>
    public static string PreviewText(int lightCount, Source? source, IReadOnlyList<EffectInfo>? effects = null)
    {
        var count = lightCount == 1 ? "1 light" : $"{lightCount} lights";
        var look = Describe(source, effects);
        return $"Preview: {count}, {char.ToLowerInvariant(look[0])}{look[1..]}";
    }

    /// <summary>The effect's display name from <c>effects.list</c>, else the id made readable.</summary>
    public static string EffectName(string effectId, IReadOnlyList<EffectInfo>? effects) =>
        effects?.FirstOrDefault(e => e.Id == effectId)?.Name is { Length: > 0 } n ? n : ParamEditorLabel(effectId);

    private static string EffectColorSuffix(IReadOnlyDictionary<string, JsonElement> p) =>
        p.TryGetValue("color", out var c) && c.ValueKind == JsonValueKind.String && c.GetString() is { } hex
            ? $", {ColorNames.Describe(hex).ToLowerInvariant()}"
            : "";

    private static string ParamEditorLabel(string raw)
    {
        var s = raw.Replace('-', ' ').Replace('_', ' ').Trim();
        return s.Length == 0 ? raw : char.ToUpperInvariant(s[0]) + s[1..];
    }

    private static bool IsBlack(string hex) =>
        ColorUtil.TryParseHex(hex, out var r, out var g, out var b) && r == 0 && g == 0 && b == 0;
}

/// <summary>Rough plain-language colour names ("Red", "Soft white", "Purple") for summaries and screen readers.</summary>
public static class ColorNames
{
    public static string Describe(string hex) =>
        ColorUtil.TryParseHex(hex, out var r, out var g, out var b) ? Describe(r, g, b) : hex;

    public static string Describe(byte r, byte g, byte b)
    {
        var max = Math.Max(r, Math.Max(g, b)) / 255.0;
        var min = Math.Min(r, Math.Min(g, b)) / 255.0;
        if (max < 0.08)
        {
            return "Off";
        }
        var sat = max <= 0 ? 0 : (max - min) / max;
        var dim = max < 0.45 ? "Dim " : "";
        if (sat < 0.12)
        {
            return max > 0.8 ? "White" : dim + "white";
        }
        double h;
        var d = max - min;
        var rf = r / 255.0; var gf = g / 255.0; var bf = b / 255.0;
        if (max == rf)
        {
            h = 60 * (((gf - bf) / d) % 6);
        }
        else if (max == gf)
        {
            h = 60 * (((bf - rf) / d) + 2);
        }
        else
        {
            h = 60 * (((rf - gf) / d) + 4);
        }
        if (h < 0)
        {
            h += 360;
        }
        if (sat < 0.35 && h is >= 20 and < 70)
        {
            return dim + (dim.Length > 0 ? "warm white" : "Warm white");
        }
        var name = h switch
        {
            < 15 => "red",
            < 40 => "orange",
            < 70 => "yellow",
            < 160 => "green",
            < 200 => "cyan",
            < 255 => "blue",
            < 290 => "purple",
            < 340 => "pink",
            _ => "red",
        };
        return dim.Length > 0 ? dim + name : char.ToUpperInvariant(name[0]) + name[1..];
    }
}
