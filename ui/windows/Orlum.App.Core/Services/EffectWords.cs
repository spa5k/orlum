// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text.Json;
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>
/// Plain words for effects and their settings, so every page calls them the same: "Rainbow wave", "Speed", "How dark
/// it gets". The service's own labels ("Period", "Minimum Level") are only used for settings the app does not know.
/// </summary>
public static class EffectWords
{
    /// <summary>The built-in effects in the order lists show them, in groups.</summary>
    public static readonly IReadOnlyList<(string Title, IReadOnlyList<string> Ids)> Groups =
    [
        ("Simple", [EffectPreview.StaticId, EffectPreview.GradientId, EffectPreview.BreathingId, EffectPreview.HeartbeatId, EffectPreview.ColorFadeId, EffectPreview.SpectrumCycleId]),
        ("Nature", [EffectPreview.CandleId, EffectPreview.FireId, EffectPreview.AuroraId, EffectPreview.RainId, EffectPreview.TwinkleId, EffectPreview.RippleId]),
        ("Moving", [EffectPreview.RainbowWaveId, EffectPreview.CometId, EffectPreview.ScannerId, EffectPreview.StripesId, EffectPreview.ColorWipeId, EffectPreview.ConfettiId]),
    ];

    /// <summary>The built-in effects in list order.</summary>
    public static readonly IReadOnlyList<string> Order = [.. Groups.SelectMany(g => g.Ids)];

    /// <summary>The heading an effect is listed under; null for one the app does not know.</summary>
    public static string? Group(string id) => Groups.FirstOrDefault(g => g.Ids.Contains(id)).Title;

    /// <summary>Name and one-line caption of a built-in effect; null for others, which use their own.</summary>
    public static (string Name, string Caption)? For(string id) => id switch
    {
        EffectPreview.StaticId => ("Solid colour", "One steady colour"),
        EffectPreview.BreathingId => ("Breathing", "Fades in and out"),
        EffectPreview.RainbowWaveId => ("Rainbow wave", "Colours run along the lights"),
        EffectPreview.SpectrumCycleId => ("Colour cycle", "All lights change colour together"),
        EffectPreview.GradientId => ("Colour blend", "Colours blend from one end to the other"),
        EffectPreview.ColorFadeId => ("Colour fade", "All lights fade through the colours you choose"),
        EffectPreview.HeartbeatId => ("Heartbeat", "Two quick beats, then a rest"),
        EffectPreview.CandleId => ("Candle", "A soft, uneven flicker"),
        EffectPreview.FireId => ("Fire", "Flames that rise from the bottom"),
        EffectPreview.AuroraId => ("Aurora", "Colours drift slowly, like northern lights"),
        EffectPreview.RainId => ("Rain", "Drops fall down the lights"),
        EffectPreview.TwinkleId => ("Twinkle", "Single lights shine up like stars"),
        EffectPreview.RippleId => ("Ripple", "Rings spread from the middle"),
        EffectPreview.CometId => ("Comet", "A bright dot with a tail flies past"),
        EffectPreview.ScannerId => ("Scanner", "A glow sweeps back and forth"),
        EffectPreview.StripesId => ("Stripes", "Bands of colour move along the lights"),
        EffectPreview.ColorWipeId => ("Colour wipe", "Each colour pushes the last one out"),
        EffectPreview.ConfettiId => ("Confetti", "Single lights pop up in different colours"),
        _ => null,
    };

    /// <summary>
    /// True for an effect that looks right only in colours of its own (fire, aurora): choosing it starts with those,
    /// not with the colour the lights have now.
    /// </summary>
    public static bool HasOwnColours(string id) => Group(id) == "Nature"
        || id is EffectPreview.ColorFadeId or EffectPreview.StripesId or EffectPreview.ColorWipeId or EffectPreview.ConfettiId
            or EffectPreview.ScannerId or EffectPreview.HeartbeatId;

    /// <summary>An effect's name: ours, else the service's.</summary>
    public static string Name(string id, IReadOnlyList<EffectInfo>? effects) =>
        For(id)?.Name ?? (effects?.FirstOrDefault(e => e.Id == id)?.Name is { Length: > 0 } n ? n : Readable(id));

    /// <summary>The effects in list order (<see cref="Order"/>, then the rest as the service lists them).</summary>
    public static IEnumerable<EffectInfo> Sorted(IEnumerable<EffectInfo> effects)
    {
        var order = Order.ToList();
        return effects.OrderBy(e => order.IndexOf(e.Id) is var i and >= 0 ? i : order.Count);
    }

    /// <summary>Title and optional description of one effect setting.</summary>
    public static (string Title, string? Description) Setting(ParamSpec spec) => spec.Key switch
    {
        "color" => ("Colour", null),
        "colors" => ("Colours", null),
        "background" => ("Background", "The lights in between"),
        EffectSpeed.PeriodKey or EffectSpeed.FrequencyKey => ("Speed", null),
        "min_level" => ("How dark it gets", "The dimmest the lights go"),
        "wavelength" => ("Rainbow width", "Narrow shows more colours at once"),
        "direction" => ("Direction", null),
        "tail" => ("Tail", "How long the light behind it is"),
        "width" => ("Width", null),
        "height" => ("Flame height", "How far up the flames reach"),
        "density" => ("How many", "The share of lights that are lit at once"),
        _ => (spec.Label.Length > 0 ? spec.Label : Readable(spec.Key), spec.Description),
    };

    /// <summary>An option of an effect setting in plain words.</summary>
    public static string Option(string value) => value switch
    {
        "left" => "To the left",
        "right" => "To the right",
        "up" => "Upwards",
        "down" => "Downwards",
        "horizontal" => "Left to right",
        "vertical" => "Top to bottom",
        _ => Readable(value),
    };

    /// <summary>"counter_clockwise" → "Counter clockwise".</summary>
    public static string Readable(string raw)
    {
        var s = raw.Replace('_', ' ').Replace('-', ' ').Trim();
        return s.Length == 0 ? raw : char.ToUpperInvariant(s[0]) + s[1..];
    }
}

/// <summary>
/// A speed slider (0 slow to 100 fast) over the two ways effects store speed: seconds per cycle (<c>period_s</c>, where
/// smaller is faster) and cycles per second (<c>speed</c>, where 0 stands still).
/// </summary>
public static class EffectSpeed
{
    public const string PeriodKey = "period_s";
    public const string FrequencyKey = "speed";

    /// <summary>The ends of the slider are this many times slower and faster than the effect's default.</summary>
    private const double Spread = 4;

    /// <summary>Fastest scroll offered: more than one cycle in two seconds only flickers.</summary>
    private const double MaxFrequency = 0.5;

    /// <summary>True for a setting that is a speed.</summary>
    public static bool IsSpeed(ParamSpec spec) => spec.Type == ParamTypes.Number && spec.Key is PeriodKey or FrequencyKey;

    /// <summary>The setting's value at a slider position; the middle of the slider is the default for a period.</summary>
    public static double ValueAt(ParamSpec spec, double position)
    {
        var t = Math.Clamp(position, 0, 100) / 100;
        var value = spec.Key == PeriodKey
            ? DefaultPeriod(spec) * Math.Pow(Spread, 1 - 2 * t)
            : t * Math.Min(MaxFrequency, spec.Max ?? MaxFrequency);
        return Math.Clamp(Math.Round(value, 3), spec.Min ?? double.MinValue, spec.Max ?? double.MaxValue);
    }

    /// <summary>The slider position of a value (clamped to the slider).</summary>
    public static double PositionOf(ParamSpec spec, double value)
    {
        var t = spec.Key != PeriodKey ? value / Math.Min(MaxFrequency, spec.Max ?? MaxFrequency)
            : value <= 0 ? 1
            : (1 - Math.Log(value / DefaultPeriod(spec), Spread)) / 2;
        return Math.Round(Math.Clamp(t, 0, 1) * 100);
    }

    /// <summary>The position in words, for the slider's text and screen readers.</summary>
    public static string Describe(ParamSpec spec, double position) => position switch
    {
        <= 0 when spec.Key == FrequencyKey => "Still",
        < 20 => "Very slow",
        < 42 => "Slow",
        <= 58 => "Medium",
        <= 80 => "Fast",
        _ => "Very fast",
    };

    private static double DefaultPeriod(ParamSpec spec) =>
        spec.Default.ValueKind == JsonValueKind.Number && spec.Default.GetDouble() is > 0 and var d ? d : 5;
}
