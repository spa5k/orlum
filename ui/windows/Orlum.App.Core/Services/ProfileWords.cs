// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
namespace Orlum.App.Services;

/// <summary>
/// The Profiles page's logic that needs no WinUI: moving a profile in the order, the order values to write, finding a profile
/// that already has a typed name, and the words for a profile that went on only partly.
/// </summary>
public static class ProfileWords
{
    /// <summary>Gap between the <c>order</c> values written for profiles (10, 20, 30, …).</summary>
    public const int OrderStep = 10;

    /// <summary>
    /// The names with <paramref name="name"/> moved <paramref name="delta"/> places; null when it is not there or would
    /// move past either end.
    /// </summary>
    public static List<string>? Move(IReadOnlyList<string> names, string name, int delta)
    {
        var from = names.ToList().IndexOf(name);
        var to = from + delta;
        if (from < 0 || to < 0 || to >= names.Count)
        {
            return null;
        }
        var list = names.ToList();
        list.RemoveAt(from);
        list.Insert(to, name);
        return list;
    }

    /// <summary>
    /// The <c>order</c> each profile must get so the list reads as <paramref name="names"/>: 10, 20, 30, …, only for the
    /// profiles whose stored order differs.
    /// </summary>
    public static List<(string Name, int Order)> OrderChanges(IReadOnlyList<string> names, IReadOnlyDictionary<string, int?> current)
    {
        var changes = new List<(string, int)>();
        for (var i = 0; i < names.Count; i++)
        {
            var order = (i + 1) * OrderStep;
            if (!current.TryGetValue(names[i], out var now) || now != order)
            {
                changes.Add((names[i], order));
            }
        }
        return changes;
    }

    /// <summary>
    /// The name of the profile whose shown name is <paramref name="typed"/>, ignoring case and spaces at the ends;
    /// <paramref name="except"/> is left out (the profile being renamed). Null when no profile has that name.
    /// </summary>
    public static string? SameName(string typed, IEnumerable<(string Name, string DisplayName)> profiles, string? except = null)
    {
        var t = typed.Trim();
        return t.Length == 0
            ? null
            : profiles.FirstOrDefault(s => s.Name != except && string.Equals(s.DisplayName.Trim(), t, StringComparison.OrdinalIgnoreCase)).Name;
    }

    /// <summary>
    /// What to say when a profile went on but not on every device: "Not on Aula F75", "Not on Aula F75 or Desk strip",
    /// "Not on 3 devices". Empty when every device took it.
    /// </summary>
    public static string NotOn(IReadOnlyList<string> failedDevices) => failedDevices.Count switch
    {
        0 => "",
        1 => $"Not on {failedDevices[0]}",
        2 => $"Not on {failedDevices[0]} or {failedDevices[1]}",
        _ => $"Not on {failedDevices.Count} devices",
    };

    /// <summary>"1 device", "3 devices"; null when unknown.</summary>
    public static string? Devices(int? count) => count switch
    {
        null => null,
        1 => "1 device",
        _ => $"{count} devices",
    };
}
