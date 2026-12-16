// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
namespace Orlum.App.Services;

/// <summary>
/// A painted keyboard: each key's colour (<c>#rrggbb</c>) by key id. Sending one goes as one colour for the whole
/// keyboard (the colour most keys have) and then one call per other colour for its keys.
/// </summary>
public static class KeyPainting
{
    /// <summary>The colour most keys have, then every other colour with its keys (most keys first, then by colour).</summary>
    public static (string Base, IReadOnlyList<(string Hex, IReadOnlyList<string> Keys)> Others) Plan(IReadOnlyDictionary<string, string> look)
    {
        ArgumentNullException.ThrowIfNull(look);
        var groups = look
            .GroupBy(kv => kv.Value.ToLowerInvariant(), StringComparer.Ordinal)
            .Select(g => (Hex: g.Key, Keys: (IReadOnlyList<string>)g.Select(kv => kv.Key).Order(StringComparer.Ordinal).ToList()))
            .OrderByDescending(g => g.Keys.Count)
            .ThenBy(g => g.Hex, StringComparer.Ordinal)
            .ToList();
        if (groups.Count == 0)
        {
            throw new ArgumentException("A painted look needs at least one key.", nameof(look));
        }
        return (groups[0].Hex, groups.Skip(1).ToList());
    }

    /// <summary>
    /// A copy of <paramref name="look"/> with <paramref name="keys"/> in <paramref name="hex"/>; every key of
    /// <paramref name="all"/> when <paramref name="keys"/> is empty.
    /// </summary>
    public static Dictionary<string, string> Painted(IReadOnlyDictionary<string, string> look, IEnumerable<string> keys, string hex, IEnumerable<string> all)
    {
        ArgumentNullException.ThrowIfNull(look);
        ArgumentNullException.ThrowIfNull(keys);
        ArgumentNullException.ThrowIfNull(all);
        var result = new Dictionary<string, string>(look, StringComparer.Ordinal);
        var chosen = keys.ToList();
        foreach (var id in chosen.Count == 0 ? all : chosen)
        {
            result[id] = hex.ToLowerInvariant();
        }
        return result;
    }

    /// <summary>True when the two looks give every key the same colour.</summary>
    public static bool Same(IReadOnlyDictionary<string, string>? a, IReadOnlyDictionary<string, string>? b) =>
        a is not null && b is not null && a.Count == b.Count
        && a.All(kv => b.TryGetValue(kv.Key, out var v) && string.Equals(v, kv.Value, StringComparison.OrdinalIgnoreCase));

    /// <summary>
    /// Whether dark text reads better than white on a key of this colour (the higher WCAG contrast of the two).
    /// </summary>
    public static bool DarkInk(byte r, byte g, byte b)
    {
        var l = RelativeLuminance(r, g, b);
        return (l + 0.05) / 0.05 >= 1.05 / (l + 0.05);
    }

    /// <summary>WCAG relative luminance of an sRGB colour, 0 to 1.</summary>
    public static double RelativeLuminance(byte r, byte g, byte b)
    {
        static double Lin(byte c)
        {
            var v = c / 255.0;
            return v <= 0.04045 ? v / 12.92 : Math.Pow((v + 0.055) / 1.055, 2.4);
        }
        return 0.2126 * Lin(r) + 0.7152 * Lin(g) + 0.0722 * Lin(b);
    }
}

/// <summary>Steps to go back to, newest last, keeping at most <see cref="Limit"/>.</summary>
public sealed class UndoHistory<T>
{
    private readonly List<T> _steps = [];

    public UndoHistory(int limit = 30)
    {
        ArgumentOutOfRangeException.ThrowIfLessThan(limit, 1);
        Limit = limit;
    }

    public int Limit { get; }

    public int Count => _steps.Count;

    public bool CanUndo => _steps.Count > 0;

    /// <summary>Remember a step; the oldest is forgotten past <see cref="Limit"/>.</summary>
    public void Push(T step)
    {
        _steps.Add(step);
        if (_steps.Count > Limit)
        {
            _steps.RemoveAt(0);
        }
    }

    /// <summary>Take the newest step, if any.</summary>
    public bool TryPop(out T step)
    {
        if (_steps.Count == 0)
        {
            step = default!;
            return false;
        }
        step = _steps[^1];
        _steps.RemoveAt(_steps.Count - 1);
        return true;
    }
}
