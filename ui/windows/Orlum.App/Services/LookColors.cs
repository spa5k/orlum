// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.Client;
using Windows.UI;

namespace Orlum.App.Services;

/// <summary>
/// The colours a look shows, as solid swatches and dots (Home, Profiles): sampled over a few seconds, at full strength,
/// without near-duplicates.
/// </summary>
public static class LookColors
{
    private static readonly NormalizedPoint[] SampleLayout = EffectPreview.BuildLinearLayout(5);

    /// <summary>
    /// The colours a look shows, at full strength: sampled over a few seconds (so a breathing effect is not caught at
    /// its dimmest) keeping the brightest moment of each light.
    /// </summary>
    public static List<Color> Sample(Source? source, float brightness = 1f)
    {
        if (source is null or OffSource)
        {
            return [];
        }
        var best = new Color[SampleLayout.Length];
        for (var t = 0.0; t < 4.0; t += 0.25)
        {
            var frame = EffectPreview.RenderSource(source, brightness, SampleLayout, t);
            for (var i = 0; i < frame.Length && i < best.Length; i++)
            {
                var c = frame[i];
                if (Math.Max(c.R, Math.Max(c.G, c.B)) > Math.Max(best[i].R, Math.Max(best[i].G, best[i].B)))
                {
                    best[i] = Color.FromArgb(255, c.R, c.G, c.B);
                }
            }
        }
        return best.ToList();
    }

    /// <summary>Scale a colour up so its strongest channel is full: the hue people chose, not how bright it is now.</summary>
    public static Color Full(Color c)
    {
        var max = Math.Max(c.R, Math.Max(c.G, c.B));
        if (max is 0 or 255)
        {
            return c;
        }
        var k = 255.0 / max;
        return Color.FromArgb(255, (byte)Math.Min(255, c.R * k), (byte)Math.Min(255, c.G * k), (byte)Math.Min(255, c.B * k));
    }

    /// <summary>Drop near-duplicate and black colours, keeping the order; the rest at full strength.</summary>
    public static List<Color> Distinct(IEnumerable<Color> colours)
    {
        var kept = new List<Color>();
        foreach (var c in colours.Where(c => c.R + c.G + c.B >= 24).Select(Full))
        {
            if (kept.Any(k => Math.Abs(k.R - c.R) + Math.Abs(k.G - c.G) + Math.Abs(k.B - c.B) < 60))
            {
                continue;
            }
            kept.Add(c);
        }
        return kept;
    }
}
