// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
namespace Orlum.App.Services;

/// <summary>The quick colours offered as swatches across the app, so every page offers the same ones.</summary>
public static class QuickColours
{
    /// <summary>Warm white, the primaries and purple: the device panels, the lighting section and Cooling &amp; lights.</summary>
    public static IReadOnlyList<(string Name, string Hex)> Standard { get; } =
    [
        ("Warm white", "#fff1dc"),
        ("Red", "#ff0000"),
        ("Orange", "#ff7a00"),
        ("Green", "#00d04a"),
        ("Blue", "#1f5bff"),
        ("Purple", "#8a2be2"),
    ];

    /// <summary>The Lighting page's wider set, warm to cool.</summary>
    public static IReadOnlyList<(string Name, string Hex)> Wide { get; } =
    [
        ("Warm white", "#fff1dc"),
        ("Orange", "#ff7a00"),
        ("Red", "#ff0000"),
        ("Pink", "#ff3fa4"),
        ("Purple", "#8a2be2"),
        ("Blue", "#1f5bff"),
        ("Teal", "#00c2c7"),
        ("Green", "#00d04a"),
    ];
}
