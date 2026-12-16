// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;

namespace Orlum.App.Services;

/// <summary>
/// Words for pages that show several sets of lights at once: a light strip's light count, and memory sticks, which share
/// one page and whose facts are said once when they are the same on every stick.
/// </summary>
public static class LightGroupWords
{
    /// <summary>"1 light", "300 lights".</summary>
    public static string Lights(int count) =>
        count == 1 ? "1 light" : string.Create(CultureInfo.CurrentCulture, $"{count} lights");

    /// <summary>The name of the stick at <paramref name="index"/> (from 0) on the Memory page: "Stick 1".</summary>
    public static string Stick(int index) => string.Create(CultureInfo.CurrentCulture, $"Stick {index + 1}");

    /// <summary>"4 sticks, 8 lights each", "2 sticks, 8 and 10 lights", "1 stick with 8 lights".</summary>
    public static string Sticks(IReadOnlyList<int> lightCounts)
    {
        ArgumentNullException.ThrowIfNull(lightCounts);
        var n = lightCounts.Count;
        if (n == 0)
        {
            return "No sticks";
        }
        if (n == 1)
        {
            return $"1 stick with {Lights(lightCounts[0])}";
        }
        var sticks = string.Create(CultureInfo.CurrentCulture, $"{n} sticks");
        var distinct = lightCounts.Distinct().ToList();
        if (distinct.Count == 1)
        {
            return distinct[0] == 1 ? $"{sticks}, 1 light each" : string.Create(CultureInfo.CurrentCulture, $"{sticks}, {distinct[0]} lights each");
        }
        var counts = lightCounts.Select(c => c.ToString(CultureInfo.CurrentCulture)).ToList();
        return $"{sticks}, {string.Join(", ", counts.Take(n - 1))} and {counts[^1]} lights";
    }

    /// <summary>
    /// Facts about several sticks, each said once: a fact that is the same on every stick (or known on one only) keeps
    /// its value; one that differs becomes one line per stick ("Stick 1: A"). Blank values are left out, and so are facts no
    /// stick has. The order is the order the facts first appear in.
    /// </summary>
    /// <param name="perStick">For each stick, its facts as (title, value).</param>
    public static IReadOnlyList<(string Title, string Value)> Merge(IReadOnlyList<IReadOnlyList<(string Title, string? Value)>> perStick)
    {
        ArgumentNullException.ThrowIfNull(perStick);
        var titles = new List<string>();
        foreach (var facts in perStick)
        {
            foreach (var (title, _) in facts)
            {
                if (!titles.Contains(title, StringComparer.Ordinal))
                {
                    titles.Add(title);
                }
            }
        }
        var result = new List<(string, string)>();
        foreach (var title in titles)
        {
            var values = perStick
                .Select((facts, i) => (Stick: i, Value: facts.FirstOrDefault(f => f.Title == title).Value))
                .Where(v => !string.IsNullOrWhiteSpace(v.Value))
                .ToList();
            if (values.Count == 0)
            {
                continue;
            }
            var same = values.Select(v => v.Value).Distinct(StringComparer.Ordinal).Count() == 1;
            result.Add((title, same && (values.Count == perStick.Count || values.Count == 1)
                ? values[0].Value!
                : string.Join("\n", values.Select(v => $"{Stick(v.Stick)}: {v.Value}"))));
        }
        return result;
    }
}
