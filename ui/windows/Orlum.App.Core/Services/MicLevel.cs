// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

namespace Orlum.App.Services;

/// <summary>
/// The arithmetic and words of "Test my microphone": a peak sample becomes a level from 0 to 1, the level becomes lit
/// bars and advice. Nothing is lit while no test runs.
/// </summary>
public static class MicLevel
{
    /// <summary>The quietest sound the meter shows, in dB below full scale.</summary>
    public const double FloorDb = 54;

    /// <summary>From this level on, the meter warns that it is too loud.</summary>
    public const double TooLoud = 0.9;

    /// <summary>How much the shown level falls per tick, so speech reads as a steady level.</summary>
    public const double FallPerTick = 0.04;

    /// <summary>A peak sample (0..1, full scale) as a level: -54 dB .. 0 dB onto 0..1.</summary>
    public static double FromPeak(double peak) =>
        peak <= 0 || double.IsNaN(peak) ? 0 : Math.Clamp((20 * Math.Log10(peak) + FloorDb) / FloorDb, 0, 1);

    /// <summary>The level to show next: the new level, or the shown one falling slowly.</summary>
    public static double Smooth(double shown, double level) => Math.Max(level, shown - FallPerTick);

    /// <summary>How many of <paramref name="bars"/> bars are lit: none while no test runs.</summary>
    public static int LitBars(double level, int bars, bool running) =>
        running ? (int)Math.Round(Math.Clamp(level, 0, 1) * bars) : 0;

    /// <summary>
    /// A Windows microphone's name without the endpoint word Windows puts around it: "Microphone (2- Razer Seiren V3
    /// Mini)" becomes "Razer Seiren V3 Mini".
    /// </summary>
    public static string FriendlyName(string windowsName)
    {
        var name = windowsName.Trim();
        var open = name.IndexOf(" (", StringComparison.Ordinal);
        if (open > 0 && name.EndsWith(')', StringComparison.Ordinal))
        {
            name = name[(open + 2)..^1];
        }
        var dash = name.IndexOf("- ", StringComparison.Ordinal);
        if (dash > 0 && name[..dash].All(char.IsAsciiDigit))
        {
            name = name[(dash + 2)..];
        }
        return name.Length > 0 ? name : windowsName;
    }

    /// <summary>Advice for the level shown while the test runs.</summary>
    public static string Words(double level) => level switch
    {
        < 0.15 => "Can't hear you yet. Talk, or check the microphone isn't muted.",
        < 0.45 => "Quiet. Talk a little louder or raise the microphone volume.",
        < TooLoud => "Good level.",
        _ => "Too loud. Lower the microphone volume.",
    };
}
