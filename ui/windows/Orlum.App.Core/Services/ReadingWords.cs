// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;

namespace Orlum.App.Services;

/// <summary>How a part of the PC is doing, for the colour of its words.</summary>
public enum ReadingMood
{
    /// <summary>Nothing to look at.</summary>
    Calm,

    /// <summary>Working hard, but that is fine.</summary>
    Busy,

    /// <summary>Hot enough to mention.</summary>
    Hot,
}

/// <summary>One line that says how the PC is doing ("Cool and quiet") and a sentence under it.</summary>
public sealed record ReadingVerdict(string Title, string Detail, ReadingMood Mood);

/// <summary>One reading of a part, for <see cref="ReadingWords.Verdict"/>: "processor", 48.</summary>
public readonly record struct PartReading(string Part, double Value);

/// <summary>
/// Plain words for temperatures, loads and fan speeds (System and the graphics card page): what a number means, the
/// one-line verdict at the top of System, the fans in one line, and how much history a chart has to show.
/// </summary>
public static class ReadingWords
{
    /// <summary>From this temperature (°C) a part is called hot.</summary>
    public const double HotCelsius = 80;

    /// <summary>From this temperature (°C) a part is warm (still normal).</summary>
    public const double WarmCelsius = 60;

    /// <summary>From this load (%) a part is working hard.</summary>
    public const double BusyPercent = 85;

    /// <summary>From this load (%) a part is doing some work.</summary>
    public const double WorkingPercent = 50;

    /// <summary>A temperature in a word.</summary>
    public static string Temperature(double celsius) => celsius switch
    {
        < 50 => "Cool",
        < 75 => "Warm",
        < 88 => "Hot",
        _ => "Very hot",
    };

    /// <summary>A load in a word.</summary>
    public static string Load(double percent) => percent switch
    {
        < 10 => "Nearly idle",
        < 50 => "Light work",
        < BusyPercent => "Busy",
        _ => "Working hard",
    };

    /// <summary>How full the memory is, in a few words.</summary>
    public static string MemoryUse(double percent) => percent switch
    {
        < 70 => "Plenty free",
        < 90 => "Mostly in use",
        _ => "Nearly full",
    };

    /// <summary>"48 °C", with a space that does not break the line.</summary>
    public static string Celsius(double value) => string.Create(CultureInfo.CurrentCulture, $"{Math.Round(value):0}\u00A0°C");

    /// <summary>"7%".</summary>
    public static string Percent(double value) => string.Create(CultureInfo.CurrentCulture, $"{Math.Round(value):0}%");

    /// <summary>"1,200 rpm".</summary>
    public static string Rpm(double value, IFormatProvider? culture = null) =>
        Math.Round(value).ToString("N0", culture ?? CultureInfo.CurrentCulture) + " rpm";

    /// <summary>
    /// The verdict at the top of System: hot first, then working hard, then doing some work, else calm. Parts are named
    /// in lower case ("processor", "graphics card").
    /// </summary>
    public static ReadingVerdict Verdict(IReadOnlyList<PartReading> temperatures, IReadOnlyList<PartReading> loads, int fans, int spinning)
    {
        ArgumentNullException.ThrowIfNull(temperatures);
        ArgumentNullException.ThrowIfNull(loads);
        var hot = temperatures.Where(t => t.Value >= HotCelsius).OrderByDescending(t => t.Value).ToList();
        if (hot.Count > 0)
        {
            return new ReadingVerdict("Running hot",
                $"The {string.Join(" and the ", hot.Select(h => $"{h.Part} is at {Celsius(h.Value)}"))}. Fans and airflow help.",
                ReadingMood.Hot);
        }
        var busy = loads.Where(l => l.Value >= BusyPercent).ToList();
        if (busy.Count > 0)
        {
            return new ReadingVerdict("Working hard",
                $"The {Join(busy.Select(b => b.Part))} {(busy.Count == 1 ? "is" : "are")} busy. Temperatures are fine.",
                ReadingMood.Busy);
        }
        var warm = temperatures.Any(t => t.Value >= WarmCelsius);
        var working = loads.Any(l => l.Value >= WorkingPercent);
        if (warm || working)
        {
            return new ReadingVerdict("Doing some work", "Everything is within normal limits.", ReadingMood.Busy);
        }
        var detail = fans > 0 && spinning == 0
            ? "Nothing is working hard, so the fans are resting."
            : "Nothing is working hard right now.";
        return new ReadingVerdict("Cool and quiet", detail, ReadingMood.Calm);
    }

    /// <summary>
    /// The fans in one line: the value ("Resting", "1,200 rpm": the average of the spinning ones) and the words under
    /// it ("All 3 resting", "2 of 3 spinning"). A fan with no speed counts as spinning when its power is above 0.
    /// </summary>
    public static (string Value, string Detail) Fans(IReadOnlyList<(double? Rpm, double? Duty)> fans, IFormatProvider? culture = null)
    {
        ArgumentNullException.ThrowIfNull(fans);
        var count = fans.Count;
        var spinning = fans.Where(f => f.Rpm is > 0 || f.Rpm is null && f.Duty is > 0).ToList();
        if (count == 0)
        {
            return ("", "");
        }
        if (spinning.Count == 0)
        {
            return ("Resting", count == 1 ? "Not spinning" : $"All {count} resting");
        }
        var rpms = spinning.Where(f => f.Rpm is not null).Select(f => f.Rpm!.Value).ToList();
        var duties = spinning.Where(f => f.Duty is not null).Select(f => f.Duty!.Value).ToList();
        var value = rpms.Count > 0 ? Rpm(Math.Round(rpms.Average() / 10) * 10, culture)
            : duties.Count > 0 ? string.Create(culture ?? CultureInfo.CurrentCulture, $"{Math.Round(duties.Average()):0}%")
            : "Spinning";
        var detail = count == 1 ? "Spinning"
            : spinning.Count == count ? $"All {count} spinning"
            : $"{spinning.Count} of {count} spinning";
        return (value, detail);
    }

    /// <summary>
    /// How many seconds a chart shows: the history there is (at least <see cref="MinChartSeconds"/>), up to
    /// <paramref name="windowSeconds"/>. History starts when the app opens, so a chart soon after start shows its few
    /// minutes across the full width instead of a sliver at the right edge.
    /// </summary>
    /// <param name="firstOffsetSeconds">Offset of the oldest point inside the window (0 = as old as the window).</param>
    public static double ChartSpan(double firstOffsetSeconds, double windowSeconds) =>
        Math.Clamp(windowSeconds - firstOffsetSeconds, Math.Min(MinChartSeconds, windowSeconds), windowSeconds);

    /// <summary>The shortest time a chart covers.</summary>
    public const double MinChartSeconds = 20;

    /// <summary>"Last minute", "Last 4 minutes".</summary>
    public static string SpanTitle(double seconds)
    {
        var minutes = Math.Max(1, (int)Math.Round(seconds / 60.0));
        return minutes == 1 ? "Last minute" : $"Last {minutes} minutes";
    }

    private static string Join(IEnumerable<string> parts)
    {
        var list = parts.ToList();
        return list.Count <= 1 ? string.Concat(list) : $"{string.Join(", ", list.Take(list.Count - 1))} and {list[^1]}";
    }
}
