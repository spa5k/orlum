// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.Client;
using Windows.UI;

namespace Orlum.App.Services;

/// <summary>The portable preview colours (<see cref="SrgbColor"/>) as XAML colours.</summary>
public static class PreviewColors
{
    /// <summary>The XAML colour.</summary>
    public static Color ToColor(this SrgbColor c) => Color.FromArgb(255, c.R, c.G, c.B);

    /// <summary>The portable colour (alpha dropped).</summary>
    public static SrgbColor ToSrgb(this Color c) => new(c.R, c.G, c.B);

    /// <summary>One frame of <see cref="DevicePreview.ZoneFrame"/> in XAML colours: daemon zone name → one colour per light.</summary>
    public static Dictionary<string, IReadOnlyList<Color>> ZoneColors(
        IReadOnlyList<ZoneSummary> zones, Source? source, float brightness, double timeSeconds)
    {
        var result = new Dictionary<string, IReadOnlyList<Color>>(StringComparer.Ordinal);
        foreach (var (zone, frame) in DevicePreview.ZoneFrame(zones, source, brightness, timeSeconds))
        {
            var colors = new Color[frame.Length];
            for (var i = 0; i < frame.Length; i++)
            {
                colors[i] = frame[i].ToColor();
            }
            result[zone] = colors;
        }
        return result;
    }
}
