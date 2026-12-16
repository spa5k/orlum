// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>One zone's lights within a <see cref="ZoneFrameRenderer"/> frame.</summary>
public readonly record struct ZoneSlice(string Name, int Start, int Count);

/// <summary>
/// The per-frame form of <see cref="DevicePreview.ZoneFrame"/> for a preview that redraws at 30 fps: the light layout
/// is built once per zone signature (names, shapes and light counts, in order) and every frame is rendered into the
/// same buffer, so an animated preview does not allocate per frame. Not thread-safe; one instance per preview.
/// </summary>
public sealed class ZoneFrameRenderer
{
    private readonly List<(string Name, string Shape, int LedCount)> _signature = [];
    private readonly List<ZoneSlice> _zones = [];
    private NormalizedPoint[] _positions = [];
    private SrgbColor[] _frame = [];

    /// <summary>How many times the layout was (re)built: once per new zone signature.</summary>
    public int LayoutBuilds { get; private set; }

    /// <summary>The last rendered frame, one colour per light in daemon zone order.</summary>
    public ReadOnlySpan<SrgbColor> Frame => _frame;

    /// <summary>Where each zone's lights are in <see cref="Frame"/>, in daemon zone order.</summary>
    public IReadOnlyList<ZoneSlice> Zones => _zones;

    /// <summary>The lights of the zone at <paramref name="index"/> in <see cref="Zones"/>.</summary>
    public ReadOnlySpan<SrgbColor> ZoneColors(int index) => _frame.AsSpan(_zones[index].Start, _zones[index].Count);

    /// <summary>Render <paramref name="source"/> over <paramref name="zones"/> at <paramref name="timeSeconds"/>.</summary>
    public void Render(IReadOnlyList<ZoneSummary> zones, Source? source, float brightness, double timeSeconds)
    {
        ArgumentNullException.ThrowIfNull(zones);
        if (!SameSignature(zones))
        {
            Relayout(zones);
        }
        EffectPreview.RenderSource(source, brightness, _positions, timeSeconds, _frame);
    }

    private bool SameSignature(IReadOnlyList<ZoneSummary> zones)
    {
        if (LayoutBuilds == 0 || zones.Count != _signature.Count)
        {
            return false;
        }
        for (var i = 0; i < zones.Count; i++)
        {
            var (name, shape, count) = _signature[i];
            var z = zones[i];
            if (z.LedCount != count || !string.Equals(z.Name, name, StringComparison.Ordinal) || !string.Equals(z.Shape, shape, StringComparison.Ordinal))
            {
                return false;
            }
        }
        return true;
    }

    private void Relayout(IReadOnlyList<ZoneSummary> zones)
    {
        LayoutBuilds++;
        _signature.Clear();
        _zones.Clear();
        var at = 0;
        foreach (var z in zones)
        {
            _signature.Add((z.Name, z.Shape, z.LedCount));
            var n = Math.Max(0, z.LedCount);
            _zones.Add(new ZoneSlice(z.Name, at, n));
            at += n;
        }
        _positions = EffectPreview.BuildDeviceLayout(zones);
        if (_frame.Length != _positions.Length)
        {
            _frame = new SrgbColor[_positions.Length];
        }
    }
}

/// <summary>
/// <see cref="DevicePreview.PreviewText"/> remembered between frames: the text only changes with the light count, the
/// source or the effect's display name, so an animated preview does not rebuild the same string 30 times a second.
/// </summary>
public sealed class PreviewTextCache
{
    private int _count = -1;
    private Source? _source;
    private string? _effectName;
    private string _text = "";

    public string Get(int lightCount, Source? source, IReadOnlyList<EffectInfo>? effects)
    {
        // The effects list may change in place, so the key is the name it gives, not the list.
        var effectName = source is EffectSource e ? FindName(effects, e.EffectId) : null;
        if (lightCount != _count || !ReferenceEquals(source, _source) || !string.Equals(effectName, _effectName, StringComparison.Ordinal))
        {
            _count = lightCount;
            _source = source;
            _effectName = effectName;
            _text = DevicePreview.PreviewText(lightCount, source, effects);
        }
        return _text;
    }

    private static string? FindName(IReadOnlyList<EffectInfo>? effects, string id)
    {
        if (effects is null)
        {
            return null;
        }
        for (var i = 0; i < effects.Count; i++)
        {
            if (effects[i].Id == id)
            {
                return effects[i].Name;
            }
        }
        return null;
    }
}
