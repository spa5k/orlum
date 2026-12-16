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
}

/// <summary>
/// A light preview's frame in XAML colours, rendered by a <see cref="ZoneFrameRenderer"/> into arrays that are reused
/// from frame to frame (new arrays only when the zones change). <see cref="ByZone"/> is the same dictionary every
/// frame, so a <see cref="Controls.DeviceArt"/> showing it is told to repaint with <c>RefreshPreview</c>.
/// </summary>
public sealed class PreviewFrame
{
    private readonly ZoneFrameRenderer _renderer = new();
    private readonly Dictionary<string, IReadOnlyList<Color>> _byZone = new(StringComparer.Ordinal);
    private readonly List<Color[]> _zones = [];
    private Color[] _all = [];
    private int _layout;

    /// <summary>Daemon zone name → one colour per light, like <see cref="DevicePreview.ZoneFrame"/>.</summary>
    public IReadOnlyDictionary<string, IReadOnlyList<Color>> ByZone => _byZone;

    /// <summary>Every light of the device in daemon zone order.</summary>
    public IReadOnlyList<Color> All => _all;

    /// <summary>Render one frame (see <see cref="DevicePreview.ZoneFrame"/>).</summary>
    public void Render(IReadOnlyList<ZoneSummary> zones, Source? source, float brightness, double timeSeconds)
    {
        _renderer.Render(zones, source, brightness, timeSeconds);
        var slices = _renderer.Zones;
        if (_renderer.LayoutBuilds != _layout)
        {
            _layout = _renderer.LayoutBuilds;
            _byZone.Clear();
            _zones.Clear();
            foreach (var slice in slices)
            {
                var colors = new Color[slice.Count];
                _zones.Add(colors);
                _byZone[slice.Name] = colors; // a repeated zone name keeps the last zone, as DevicePreview.ZoneFrame does
            }
            _all = new Color[_renderer.Frame.Length];
        }
        var frame = _renderer.Frame;
        for (var i = 0; i < frame.Length; i++)
        {
            _all[i] = frame[i].ToColor();
        }
        for (var z = 0; z < slices.Count; z++)
        {
            Array.Copy(_all, slices[z].Start, _zones[z], 0, slices[z].Count);
        }
    }
}
