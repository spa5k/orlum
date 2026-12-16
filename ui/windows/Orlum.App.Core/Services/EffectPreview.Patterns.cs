// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text.Json;

namespace Orlum.App.Services;

/// <summary>
/// The pattern effects (fire, rain, comet and so on), a copy of <c>crates/orlum-effects/src/builtin</c>: the same
/// names, numbers and order of steps. <c>crates/orlum-effects/testdata/frames.json</c> holds both to the same frames
/// (<c>EffectFramesTests</c>); change them together.
/// </summary>
public static partial class EffectPreview
{
    public const string ColorFadeId = "color-fade";
    public const string HeartbeatId = "heartbeat";
    public const string CandleId = "candle";
    public const string FireId = "fire";
    public const string AuroraId = "aurora";
    public const string RainId = "rain";
    public const string TwinkleId = "twinkle";
    public const string RippleId = "ripple";
    public const string CometId = "comet";
    public const string ScannerId = "scanner";
    public const string StripesId = "stripes";
    public const string ColorWipeId = "color-wipe";
    public const string ConfettiId = "confetti";

    private static bool IsPattern(string effectId) => effectId is ColorFadeId or HeartbeatId or CandleId or FireId or AuroraId
        or RainId or TwinkleId or RippleId or CometId or ScannerId or StripesId or ColorWipeId or ConfettiId;

    /// <summary>The colour of light <c>led</c> at (<c>x</c>, <c>y</c>) in one frame.</summary>
    private delegate LinearRgb Pattern(int led, double x, double y);

    /// <summary>Draw a pattern effect; false when <paramref name="effectId"/> is not one.</summary>
    private static bool RenderPattern(
        string effectId,
        IReadOnlyDictionary<string, JsonElement>? parameters,
        double t,
        ReadOnlySpan<NormalizedPoint> positions,
        Span<SrgbColor> destination,
        float brightness)
    {
        Pattern? pattern = effectId switch
        {
            ColorFadeId => ColorFade(parameters, t),
            HeartbeatId => Heartbeat(parameters, t),
            CandleId => Candle(parameters, t),
            FireId => Fire(parameters, t),
            AuroraId => Aurora(parameters, t),
            RainId => Rain(parameters, t),
            TwinkleId => Twinkle(parameters, t),
            RippleId => Ripple(parameters, t),
            CometId => Comet(parameters, t),
            ScannerId => Scanner(parameters, t),
            StripesId => Stripes(parameters, t),
            ColorWipeId => ColorWipe(parameters, t),
            ConfettiId => Confetti(parameters, t),
            _ => null,
        };
        if (pattern is null)
        {
            return false;
        }
        for (var i = 0; i < positions.Length; i++)
        {
            var (x, y) = (positions[i].X, positions[i].Y);
            destination[i] = Quantize(ScaleLinear(pattern(i, float.IsFinite(x) ? x : 0, float.IsFinite(y) ? y : 0), brightness));
        }
        return true;
    }

    // ------------------------------------------------------------------ the effects

    private static Pattern ColorFade(IReadOnlyDictionary<string, JsonElement>? p, double t)
    {
        var stops = OklabColors(p, "#ff0055", "#7a00ff", "#00c8ff");
        var at = t / GetNumber(p, "period_s", 4.0, 0.5, 60.0);
        var colour = Oklab.Lerp(stops[Turn(at, stops.Length)], stops[Turn(at + 1.0, stops.Length)], (float)Smooth(Fract(at))).ToLinear();
        return (_, _, _) => colour;
    }

    private static Pattern Heartbeat(IReadOnlyDictionary<string, JsonElement>? p, double t)
    {
        var colour = Linear(p, "color", "#ff1e3c");
        var low = GetNumber(p, "min_level", 0.08, 0.0, 1.0);
        var at = Fract(t / GetNumber(p, "period_s", 1.4, 0.8, 10.0) + 0.12);
        double Pulse(double centre, double width) => Smooth(1.0 - Math.Abs(at - centre) / width);
        var beat = Math.Max(Pulse(0.12, 0.12), 0.55 * Pulse(0.38, 0.16));
        var lit = Dim(colour, low + (1.0 - low) * beat);
        return (_, _, _) => lit;
    }

    private static Pattern Candle(IReadOnlyDictionary<string, JsonElement>? p, double t)
    {
        var colour = Linear(p, "color", "#ff8a2b");
        var low = GetNumber(p, "min_level", 0.35, 0.0, 1.0);
        var at = t / GetNumber(p, "period_s", 3.0, 1.0, 20.0);
        var sway = Noise(at * 3.0, 0.5, 11);
        return (_, x, _) =>
        {
            var flicker = 0.75 * sway + 0.25 * Noise(x * 3.0, at * 6.0, 12);
            return Dim(colour, low + (1.0 - low) * flicker);
        };
    }

    private static Pattern Fire(IReadOnlyDictionary<string, JsonElement>? p, double t)
    {
        var stops = OklabColors(p, "#ff1500", "#ff6a00", "#ffc23a");
        var height = GetNumber(p, "height", 0.7, 0.1, 1.0);
        var at = t / GetNumber(p, "period_s", 1.5, 0.5, 10.0);
        return (_, x, y) =>
        {
            var flames = 0.65 * Noise(x * 7.0, y * 2.5 + at * 2.0, 21) + 0.35 * Noise(x * 15.0, y * 5.0 + at * 4.5, 22);
            var heat = Math.Clamp(flames * 1.1 - 0.15 + (height - (1.0 - y)) * 0.9, 0.0, 1.0);
            return Dim(Ramp(stops, heat), Smooth(heat / 0.4));
        };
    }

    private static Pattern Aurora(IReadOnlyDictionary<string, JsonElement>? p, double t)
    {
        var stops = OklabColors(p, "#00ff87", "#00c3ff", "#7a00ff");
        var at = t / GetNumber(p, "period_s", 12.0, 2.0, 120.0);
        return (_, x, y) =>
        {
            var drift = x * 0.5 + 1.5 * Noise(x * 2.0, at * 2.0, 31) + at * 0.5;
            var glow = Smooth(Noise(x * 3.0, y * 2.0 + at * 3.0, 32));
            return Dim(Ring(stops, drift), 0.2 + 0.8 * glow);
        };
    }

    private static Pattern Rain(IReadOnlyDictionary<string, JsonElement>? p, double t)
    {
        const double columns = 28.0;
        const double trail = 0.6;
        var (colour, background) = (Linear(p, "color", "#4aa8ff"), Linear(p, "background", "#000818"));
        var density = GetNumber(p, "density", 0.5, 0.05, 1.0);
        var at = t / GetNumber(p, "period_s", 1.6, 1.0, 10.0);
        return (_, x, y) =>
        {
            var column = Cell(x * columns);
            var falls = at * (0.7 + 0.6 * Hash(column, 0, 41)) + Hash(column, 1, 41);
            var lit = Hash(column, Cell(falls), 42) < density ? Tail(Fract(falls) * (1.0 + trail) - y, trail) : 0.0;
            return Mix(background, colour, lit);
        };
    }

    private static Pattern Twinkle(IReadOnlyDictionary<string, JsonElement>? p, double t)
    {
        var (colour, background) = (Linear(p, "color", "#ffffff"), Linear(p, "background", "#020828"));
        var density = GetNumber(p, "density", 0.35, 0.05, 1.0);
        var at = t / GetNumber(p, "period_s", 3.0, 0.5, 20.0);
        return (led, _, _) =>
        {
            var shines = at + Hash((uint)led, 0, 51);
            var lit = Hash((uint)led, Cell(shines), 52) < density ? Smooth(1.0 - Math.Abs(2.0 * Fract(shines) - 1.0)) : 0.0;
            return Mix(background, colour, lit);
        };
    }

    private static Pattern Ripple(IReadOnlyDictionary<string, JsonElement>? p, double t)
    {
        var (colour, background) = (Linear(p, "color", "#00b7ff"), Linear(p, "background", "#000a1e"));
        var width = GetNumber(p, "width", 0.35, 0.1, 1.0);
        var at = Fract(t / GetNumber(p, "period_s", 2.5, 0.5, 20.0) + 0.4);
        var radius = at * (1.2 + width);
        var strength = 1.0 - 0.6 * at;
        return (_, x, y) =>
        {
            var away = 2.0 * Math.Sqrt((x - 0.5) * (x - 0.5) + (y - 0.5) * (y - 0.5));
            return Mix(background, colour, Smooth(1.0 - Math.Abs(away - radius) / width) * strength);
        };
    }

    private static Pattern Comet(IReadOnlyDictionary<string, JsonElement>? p, double t)
    {
        var (colour, background) = (Linear(p, "color", "#00c8ff"), Linear(p, "background", "#000000"));
        var length = GetNumber(p, "tail", 0.4, 0.1, 1.0);
        var heading = GetString(p, "direction", "right");
        var head = Fract(t / GetNumber(p, "period_s", 2.5, 0.5, 30.0) + 0.55) * (1.0 + length);
        return (_, x, y) => Mix(background, colour, Tail(head - Along(heading, x, y), length));
    }

    private static Pattern Scanner(IReadOnlyDictionary<string, JsonElement>? p, double t)
    {
        var (colour, background) = (Linear(p, "color", "#ff1414"), Linear(p, "background", "#000000"));
        var width = GetNumber(p, "width", 0.25, 0.05, 1.0);
        var heading = GetString(p, "direction", "horizontal");
        var at = Fract(t / GetNumber(p, "period_s", 3.0, 1.0, 30.0) + 0.25);
        var centre = 1.0 - Math.Abs(2.0 * at - 1.0);
        return (_, x, y) =>
        {
            var lit = Math.Max(0.0, 1.0 - Math.Abs(Along(heading, x, y) - centre) / width);
            return Mix(background, colour, lit * lit);
        };
    }

    private static Pattern Stripes(IReadOnlyDictionary<string, JsonElement>? p, double t)
    {
        const double blend = 0.2;
        var colours = LinearColors(p, "#ff0000", "#ffffff");
        var width = GetNumber(p, "width", 0.25, 0.05, 1.0);
        var heading = GetString(p, "direction", "right");
        var moved = t / GetNumber(p, "period_s", 2.0, 0.5, 30.0);
        return (_, x, y) =>
        {
            var at = Along(heading, x, y) / width - moved;
            return Mix(colours[Turn(at, colours.Length)], colours[Turn(at + 1.0, colours.Length)], Smooth((Fract(at) - (1.0 - blend)) / blend));
        };
    }

    private static Pattern ColorWipe(IReadOnlyDictionary<string, JsonElement>? p, double t)
    {
        const double edge = 0.08;
        var colours = LinearColors(p, "#ff0055", "#00c8ff", "#ffb000");
        var heading = GetString(p, "direction", "right");
        var at = t / GetNumber(p, "period_s", 2.0, 0.5, 30.0) + 0.5;
        var front = Fract(at) * (1.0 + edge);
        var (now, before) = (colours[Turn(at, colours.Length)], colours[Turn(at - 1.0, colours.Length)]);
        return (_, x, y) => Mix(before, now, Smooth((front - Along(heading, x, y)) / edge));
    }

    private static Pattern Confetti(IReadOnlyDictionary<string, JsonElement>? p, double t)
    {
        const double pop = 0.15;
        var colours = LinearColors(p, "#ff2d55", "#ffcc00", "#34c759", "#0a84ff", "#af52de");
        var density = GetNumber(p, "density", 0.6, 0.05, 1.0);
        var at = t / GetNumber(p, "period_s", 1.5, 0.5, 20.0);
        return (led, _, _) =>
        {
            var pops = at + Hash((uint)led, 0, 61);
            if (Hash((uint)led, Cell(pops), 62) >= density)
            {
                return LinearRgb.Black;
            }
            var passed = Fract(pops);
            var left = (1.0 - passed) / (1.0 - pop);
            var level = passed < pop ? Smooth(passed / pop) : left * left;
            return Dim(colours[Turn(Hash((uint)led, Cell(pops), 63) * colours.Length, colours.Length)], level);
        };
    }

    // ------------------------------------------------------------------ building blocks (pattern.rs)

    private static double Fract(double v) => v - Math.Floor(v);

    private static uint Cell(double v) => unchecked((uint)(long)Math.Floor(v));

    private static double Hash(uint a, uint b, uint seed)
    {
        unchecked
        {
            var h = a * 0x9E3779B1u ^ b * 0x85EBCA77u ^ seed * 0xC2B2AE3Du;
            h ^= h >> 15;
            h *= 0x2C1B3C6Du;
            h ^= h >> 12;
            h *= 0x297A2D39u;
            h ^= h >> 15;
            return h / 4294967296.0;
        }
    }

    private static double Smooth(double v)
    {
        v = Math.Clamp(v, 0.0, 1.0);
        return v * v * (3.0 - 2.0 * v);
    }

    private static double Noise(double x, double y, uint seed)
    {
        var (cx, cy) = (Cell(x), Cell(y));
        var (fx, fy) = (Smooth(Fract(x)), Smooth(Fract(y)));
        double At(uint dx, uint dy) => Hash(unchecked(cx + dx), unchecked(cy + dy), seed);
        var top = At(0, 0) + (At(1, 0) - At(0, 0)) * fx;
        var bottom = At(0, 1) + (At(1, 1) - At(0, 1)) * fx;
        return top + (bottom - top) * fy;
    }

    private static double Along(string heading, double x, double y) => heading switch
    {
        "left" => 1.0 - x,
        "down" or "vertical" => y,
        "up" => 1.0 - y,
        _ => x,
    };

    private static double Tail(double behind, double length)
    {
        const double edge = 0.04;
        if (behind < 0.0)
        {
            return Math.Max(0.0, 1.0 + behind / edge);
        }
        var k = Math.Max(0.0, 1.0 - behind / length);
        return k * k;
    }

    private static int Turn(double step, int length) => (int)RemEuclid(Math.Floor(step), length);

    private static LinearRgb Dim(LinearRgb colour, double level) => ScaleLinear(colour, (float)level);

    private static LinearRgb Mix(LinearRgb a, LinearRgb b, double k)
    {
        var f = (float)k;
        return new LinearRgb(a.R + (b.R - a.R) * f, a.G + (b.G - a.G) * f, a.B + (b.B - a.B) * f);
    }

    private static LinearRgb Ramp(Oklab[] stops, double u)
    {
        var scaled = Math.Clamp(u, 0.0, 1.0) * (stops.Length - 1);
        var i = Math.Min((int)scaled, stops.Length - 2);
        return Oklab.Lerp(stops[i], stops[i + 1], (float)(scaled - i)).ToLinear();
    }

    private static LinearRgb Ring(Oklab[] stops, double u)
    {
        var scaled = Fract(u) * stops.Length;
        return Oklab.Lerp(stops[Turn(scaled, stops.Length)], stops[Turn(scaled + 1.0, stops.Length)], (float)Fract(scaled)).ToLinear();
    }

    private static LinearRgb Linear(IReadOnlyDictionary<string, JsonElement>? p, string key, string fallback) =>
        SrgbToLinear(GetColor(p, key, ParseHexOrDefault(fallback, SrgbColor.White)));

    private static LinearRgb[] LinearColors(IReadOnlyDictionary<string, JsonElement>? p, params string[] fallback) =>
        Array.ConvertAll(GetColorList(p, "colors", Array.ConvertAll(fallback, c => ParseHexOrDefault(c, SrgbColor.White))), SrgbToLinear);

    private static Oklab[] OklabColors(IReadOnlyDictionary<string, JsonElement>? p, params string[] fallback) =>
        Array.ConvertAll(LinearColors(p, fallback), Oklab.FromLinear);
}
