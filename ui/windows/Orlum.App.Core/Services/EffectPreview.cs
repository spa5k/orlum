// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;
using System.Text.Json;
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>8-bit sRGB colour produced by <see cref="EffectPreview"/> (no UI framework dependency).</summary>
public readonly record struct SrgbColor(byte R, byte G, byte B)
{
    public static readonly SrgbColor Black = new(0, 0, 0);
    public static readonly SrgbColor White = new(255, 255, 255);
    public static readonly SrgbColor Neutral = new(0x80, 0x80, 0x80);

    /// <summary>Format as lowercase <c>#rrggbb</c>.</summary>
    public string ToHex() => ColorUtil.ToHex(R, G, B);
}

/// <summary>Linear-light floating-point RGB colour in <c>[0, 1]</c>, matching <c>orlum_core::LinearRgb</c>.</summary>
public readonly record struct LinearRgb(float R, float G, float B)
{
    public static readonly LinearRgb Black = new(0f, 0f, 0f);
    public static readonly LinearRgb White = new(1f, 1f, 1f);
}

/// <summary>Normalized 2D LED coordinate in <c>[0, 1]^2</c> (origin top-left, <c>+y</c> down).</summary>
public readonly record struct NormalizedPoint(float X, float Y);

/// <summary>
/// Pure C# port of the built-in Orlum effect maths (<c>static</c>, <c>breathing</c>,
/// <c>spectrum-cycle</c>, <c>rainbow-wave</c>, <c>gradient</c>; the patterns are in
/// <c>EffectPreview.Patterns.cs</c>), colour-space conversions
/// (sRGB EOTF, Oklab, HSV), and spatial layout builder from <c>crates/orlum-effects</c>.
/// Contains no timers or WinUI dependencies (design D7, task 2.4).
/// </summary>
public static partial class EffectPreview
{
    /// <summary>Recommended preview refresh rate in frames per second (design D7).</summary>
    public const int TargetFps = 30;

    /// <summary>Recommended interval between preview frames at <see cref="TargetFps"/>.</summary>
    public static readonly TimeSpan FrameInterval = TimeSpan.FromSeconds(1.0 / TargetFps);

    // Built-in effect ids (kebab-case, openspec/config.yaml).
    public const string StaticId = "static";
    public const string BreathingId = "breathing";
    public const string SpectrumCycleId = "spectrum-cycle";
    public const string RainbowWaveId = "rainbow-wave";
    public const string GradientId = "gradient";

    private const double DeviceGap = 0.1;

    /// <summary>Exact sRGB-to-linear EOTF lookup table for all 256 8-bit values (<c>crates/orlum-core/src/color.rs</c>).</summary>
    private static readonly float[] SrgbToLinearLut = BuildSrgbToLinearLut();

    /// <summary>
    /// Decide whether a live preview animation timer should run (design D7, D11).
    /// Returns true only when the main window is visible, the preview's page is active, Windows reduced
    /// motion is off, and the source/effect is animated.
    /// </summary>
    public static bool ShouldAnimate(
        bool isWindowVisible,
        bool isPageVisible,
        bool isReducedMotion,
        bool isEffectAnimated = true)
        => isWindowVisible && isPageVisible && !isReducedMotion && isEffectAnimated;

    /// <summary>Whether the named built-in effect animates over time with <paramref name="parameters"/>.</summary>
    public static bool IsEffectAnimated(string effectId, IReadOnlyDictionary<string, JsonElement>? parameters = null) =>
        effectId switch
        {
            BreathingId => true,
            SpectrumCycleId => true,
            RainbowWaveId => true,
            GradientId => GetNumber(parameters, "speed", 0.0, 0.0, 2.0) > 0.0,
            _ => IsPattern(effectId),
        };

    /// <summary>Whether a desired-state <see cref="Source"/> needs frame-by-frame preview updates.</summary>
    public static bool IsSourceAnimated(Source? source) =>
        source is EffectSource e && IsEffectAnimated(e.EffectId, e.Params);

    // ------------------------------------------------------------------ rendering

    /// <summary>
    /// Render one frame of a built-in effect at <paramref name="timeSeconds"/> across <paramref name="positions"/>,
    /// applying <paramref name="brightness"/> in linear light and quantizing to 8-bit sRGB.
    /// </summary>
    public static SrgbColor[] RenderEffect(
        string effectId,
        IReadOnlyDictionary<string, JsonElement>? parameters,
        ReadOnlySpan<NormalizedPoint> positions,
        double timeSeconds,
        float brightness = 1f)
    {
        var output = new SrgbColor[positions.Length];
        RenderEffect(effectId, parameters, positions, timeSeconds, output, brightness);
        return output;
    }

    /// <summary>Overload accepting <see cref="LedPos"/> from <c>devices.get</c>.</summary>
    public static SrgbColor[] RenderEffect(
        string effectId,
        IReadOnlyDictionary<string, JsonElement>? parameters,
        IReadOnlyList<LedPos> positions,
        double timeSeconds,
        float brightness = 1f)
    {
        var pts = new NormalizedPoint[positions.Count];
        for (var i = 0; i < positions.Count; i++)
        {
            pts[i] = new NormalizedPoint(positions[i].X, positions[i].Y);
        }
        return RenderEffect(effectId, parameters, pts, timeSeconds, brightness);
    }

    /// <summary>
    /// Zero-allocation overload writing rendered sRGB colours into <paramref name="destination"/>
    /// (length must be at least <c>positions.Length</c>).
    /// </summary>
    public static void RenderEffect(
        string effectId,
        IReadOnlyDictionary<string, JsonElement>? parameters,
        ReadOnlySpan<NormalizedPoint> positions,
        double timeSeconds,
        Span<SrgbColor> destination,
        float brightness = 1f)
    {
        if (destination.Length < positions.Length)
        {
            throw new ArgumentException("Destination span must be at least as long as positions.", nameof(destination));
        }
        if (positions.Length == 0)
        {
            return;
        }

        var scale = SanitizeChannel(brightness);
        var t = double.IsFinite(timeSeconds) ? timeSeconds : 0.0;

        switch (effectId)
        {
            case StaticId:
                RenderStatic(parameters, positions.Length, destination, scale);
                break;
            case BreathingId:
                RenderBreathing(parameters, t, positions.Length, destination, scale);
                break;
            case SpectrumCycleId:
                RenderSpectrumCycle(parameters, t, positions.Length, destination, scale);
                break;
            case RainbowWaveId:
                RenderRainbowWave(parameters, t, positions, destination, scale);
                break;
            case GradientId:
                RenderGradient(parameters, t, positions, destination, scale);
                break;
            default:
                if (RenderPattern(effectId, parameters, t, positions, destination, scale))
                {
                    break;
                }
                destination[..positions.Length].Fill(Quantize(ScaleLinear(SrgbToLinear(SrgbColor.Neutral), scale)));
                break;
        }
    }

    /// <summary>
    /// Render a preview approximation for any desired-state <see cref="Source"/> (design D7):
    /// static colours directly, built-in effects via their maths, hardware modes from their colour params,
    /// off as black, and unmanaged (<c>null</c>) as black.
    /// </summary>
    public static SrgbColor[] RenderSource(
        Source? source,
        float brightness,
        ReadOnlySpan<NormalizedPoint> positions,
        double timeSeconds)
    {
        var output = new SrgbColor[positions.Length];
        RenderSource(source, brightness, positions, timeSeconds, output);
        return output;
    }

    /// <summary>
    /// Zero-allocation overload of <see cref="RenderSource(Source?, float, ReadOnlySpan{NormalizedPoint}, double)"/>
    /// writing into the first <c>positions.Length</c> entries of <paramref name="destination"/>.
    /// </summary>
    public static void RenderSource(
        Source? source,
        float brightness,
        ReadOnlySpan<NormalizedPoint> positions,
        double timeSeconds,
        Span<SrgbColor> destination)
    {
        if (destination.Length < positions.Length)
        {
            throw new ArgumentException("Destination span must be at least as long as positions.", nameof(destination));
        }
        var output = destination[..positions.Length];
        if (positions.Length == 0)
        {
            return;
        }

        switch (source)
        {
            case null or OffSource:
                output.Fill(SrgbColor.Black);
                return;

            case StaticSource s:
            {
                var scale = SanitizeChannel(brightness);
                if (s.Colors.Count == 0)
                {
                    output.Fill(SrgbColor.Black);
                    return;
                }
                if (s.Colors.Count == 1)
                {
                    var c = ParseHexOrDefault(s.Colors[0], SrgbColor.Black);
                    output.Fill(Quantize(ScaleLinear(SrgbToLinear(c), scale)));
                    return;
                }
                for (var i = 0; i < positions.Length; i++)
                {
                    var hex = i < s.Colors.Count ? s.Colors[i] : s.Colors[^1];
                    var c = ParseHexOrDefault(hex, SrgbColor.Black);
                    output[i] = Quantize(ScaleLinear(SrgbToLinear(c), scale));
                }
                return;
            }

            case EffectSource e:
                RenderEffect(e.EffectId, e.Params, positions, timeSeconds, output, brightness);
                return;

            case HardwareModeSource h:
            {
                // Desired-state brightness does not scale hardware modes (openspec/config.yaml).
                var colors = h.Params.Colors;
                if (colors is null || colors.Count == 0)
                {
                    output.Fill(SrgbColor.Neutral);
                    return;
                }
                if (colors.Count == 1)
                {
                    output.Fill(ParseHexOrDefault(colors[0], SrgbColor.Neutral));
                    return;
                }
                for (var i = 0; i < positions.Length; i++)
                {
                    var idx = (int)((long)i * colors.Count / positions.Length);
                    output[i] = ParseHexOrDefault(colors[idx], SrgbColor.Neutral);
                }
                return;
            }

            default:
                output.Fill(SrgbColor.Neutral);
                return;
        }
    }

    // ------------------------------------------------------------------ built-in effects

    private static void RenderStatic(
        IReadOnlyDictionary<string, JsonElement>? parameters,
        int count,
        Span<SrgbColor> destination,
        float brightness)
    {
        var baseLinear = SrgbToLinear(GetColor(parameters, "color", SrgbColor.White));
        destination[..count].Fill(Quantize(ScaleLinear(baseLinear, brightness)));
    }

    private static void RenderBreathing(
        IReadOnlyDictionary<string, JsonElement>? parameters,
        double t,
        int count,
        Span<SrgbColor> destination,
        float brightness)
    {
        var baseLinear = SrgbToLinear(GetColor(parameters, "color", SrgbColor.White));
        var period = GetNumber(parameters, "period_s", 4.0, 0.5, 30.0);
        var minLevel = GetNumber(parameters, "min_level", 0.0, 0.0, 1.0);

        var phase = RemEuclid(t / period, 1.0);
        var wave = 0.5 * (1.0 + Math.Cos(Math.Tau * phase));
        var scale = (float)(minLevel + (1.0 - minLevel) * wave) * brightness;
        var color = Quantize(ScaleLinear(baseLinear, scale));
        destination[..count].Fill(color);
    }

    private static void RenderSpectrumCycle(
        IReadOnlyDictionary<string, JsonElement>? parameters,
        double t,
        int count,
        Span<SrgbColor> destination,
        float brightness)
    {
        var period = GetNumber(parameters, "period_s", 10.0, 1.0, 120.0);
        var hue = (float)RemEuclid(t / period, 1.0);
        var color = Quantize(ScaleLinear(HsvHueToLinear(hue), brightness));
        destination[..count].Fill(color);
    }

    private static void RenderRainbowWave(
        IReadOnlyDictionary<string, JsonElement>? parameters,
        double t,
        ReadOnlySpan<NormalizedPoint> positions,
        Span<SrgbColor> destination,
        float brightness)
    {
        var period = GetNumber(parameters, "period_s", 5.0, 0.5, 60.0);
        var wavelength = GetNumber(parameters, "wavelength", 1.0, 0.1, 4.0);
        var direction = GetString(parameters, "direction", "right");

        var timePhase = (float)RemEuclid(t / period, 1.0);
        var invWavelength = (float)(1.0 / wavelength);

        for (var i = 0; i < positions.Length; i++)
        {
            var pos = positions[i];
            var coord = direction switch
            {
                "left" => 1f - pos.X,
                "down" => pos.Y,
                "up" => 1f - pos.Y,
                _ => pos.X, // "right"
            };
            if (!float.IsFinite(coord))
            {
                coord = 0f;
            }
            var hue = coord * invWavelength - timePhase;
            destination[i] = Quantize(ScaleLinear(HsvHueToLinear(hue), brightness));
        }
    }

    private static void RenderGradient(
        IReadOnlyDictionary<string, JsonElement>? parameters,
        double t,
        ReadOnlySpan<NormalizedPoint> positions,
        Span<SrgbColor> destination,
        float brightness)
    {
        var stopColors = GetColorList(parameters, "colors", [new SrgbColor(255, 0, 0), new SrgbColor(0, 0, 255)]);
        var direction = GetString(parameters, "direction", "horizontal");
        var speed = GetNumber(parameters, "speed", 0.0, 0.0, 2.0);
        var vertical = string.Equals(direction, "vertical", StringComparison.OrdinalIgnoreCase);

        var n = stopColors.Length;
        if (n == 0)
        {
            destination[..positions.Length].Fill(SrgbColor.Black);
            return;
        }
        var stops = new Oklab[n];
        for (var i = 0; i < n; i++)
        {
            stops[i] = Oklab.FromLinear(SrgbToLinear(stopColors[i]));
        }
        if (n == 1)
        {
            destination[..positions.Length].Fill(Quantize(ScaleLinear(stops[0].ToLinear(), brightness)));
            return;
        }

        if (speed > 0.0)
        {
            var phase = (float)RemEuclid(t * speed, 1.0);
            var nF = (float)n;
            for (var i = 0; i < positions.Length; i++)
            {
                var coord = vertical ? positions[i].Y : positions[i].X;
                if (!float.IsFinite(coord))
                {
                    coord = 0f;
                }
                var u = RemEuclid(coord - phase, 1f);
                var scaled = u * nF;
                var floor = MathF.Floor(scaled);
                var idx = ((int)floor) % n;
                var next = (idx + 1) % n;
                var frac = scaled - floor;
                var linear = Oklab.Lerp(stops[idx], stops[next], frac).ToLinear();
                destination[i] = Quantize(ScaleLinear(linear, brightness));
            }
        }
        else
        {
            var segments = (float)(n - 1);
            var lastSeg = n - 2;
            for (var i = 0; i < positions.Length; i++)
            {
                var coord = vertical ? positions[i].Y : positions[i].X;
                var u = float.IsFinite(coord) ? Math.Clamp(coord, 0f, 1f) : 0f;
                var scaled = u * segments;
                var idx = Math.Min((int)MathF.Floor(scaled), lastSeg);
                var frac = scaled - idx;
                var linear = Oklab.Lerp(stops[idx], stops[idx + 1], frac).ToLinear();
                destination[i] = Quantize(ScaleLinear(linear, brightness));
            }
        }
    }

    // ------------------------------------------------------------------ layout helpers (layout.rs)

    /// <summary>Generate evenly spaced horizontal points across <c>[0, 1]</c> at <c>y = 0.5</c> for a single strip.</summary>
    public static NormalizedPoint[] BuildLinearLayout(int ledCount)
    {
        if (ledCount <= 0)
        {
            return [];
        }
        var pts = new NormalizedPoint[ledCount];
        var denom = (double)ledCount;
        for (var i = 0; i < ledCount; i++)
        {
            pts[i] = new NormalizedPoint(NormalizeCoord((i + 0.5) / denom), 0.5f);
        }
        return pts;
    }

    /// <summary>
    /// Build a deterministic normalized layout for one device's zones, matching <c>crates/orlum-effects/src/layout.rs</c>.
    /// </summary>
    public static NormalizedPoint[] BuildDeviceLayout(IReadOnlyList<ZoneSummary> zones)
    {
        if (zones.Count == 0)
        {
            return [];
        }
        var totalRows = zones.Count;
        var totalLeds = 0;
        for (var i = 0; i < zones.Count; i++)
        {
            totalLeds += Math.Max(0, zones[i].LedCount);
        }
        var positions = new List<NormalizedPoint>(totalLeds);

        for (var z = 0; z < zones.Count; z++)
        {
            var zone = zones[z];
            var bandCenter = (z + 0.5) / totalRows;
            var y = NormalizeCoord(bandCenter);
            var len = zone.LedCount;
            if (len <= 0)
            {
                continue;
            }
            if (string.Equals(zone.Shape, "single", StringComparison.OrdinalIgnoreCase))
            {
                for (var i = 0; i < len; i++)
                {
                    positions.Add(new NormalizedPoint(0.5f, y));
                }
            }
            else
            {
                var denom = (double)len;
                for (var i = 0; i < len; i++)
                {
                    positions.Add(new NormalizedPoint(NormalizeCoord((i + 0.5) / denom), y));
                }
            }
        }
        return [.. positions];
    }

    /// <summary>
    /// Build a deterministic normalized layout across a group of devices, matching <c>layout::build</c> in Rust:
    /// ordered by <paramref name="layoutOrder"/> then ascending device id, with a 0.1 gap between equal-width device cells.
    /// </summary>
    public static (NormalizedPoint[] Positions, IReadOnlyDictionary<string, Range> Ranges) BuildGroupLayout(
        IReadOnlyList<DeviceSummary> devices,
        IReadOnlyList<string>? layoutOrder = null)
    {
        if (devices.Count == 0)
        {
            return ([], new Dictionary<string, Range>());
        }

        var orderIndex = new Dictionary<string, int>(StringComparer.Ordinal);
        if (layoutOrder is not null)
        {
            for (var i = 0; i < layoutOrder.Count; i++)
            {
                orderIndex.TryAdd(layoutOrder[i], i);
            }
        }

        var ordered = devices
            .OrderBy(d => orderIndex.TryGetValue(d.Id, out var rank) ? rank : int.MaxValue)
            .ThenBy(d => d.Id, StringComparer.Ordinal)
            .ToList();

        var deviceCount = ordered.Count;
        var totalWidth = deviceCount + (deviceCount - 1) * DeviceGap;
        var positions = new List<NormalizedPoint>();
        var ranges = new Dictionary<string, Range>(deviceCount, StringComparer.Ordinal);

        for (var deviceIdx = 0; deviceIdx < ordered.Count; deviceIdx++)
        {
            var dev = ordered[deviceIdx];
            var start = positions.Count;
            var cellStart = deviceIdx * (1.0 + DeviceGap);
            var totalRows = Math.Max(1, dev.Zones.Count);

            for (var z = 0; z < dev.Zones.Count; z++)
            {
                var zone = dev.Zones[z];
                var len = zone.LedCount;
                if (len <= 0)
                {
                    continue;
                }
                var y = NormalizeCoord((z + 0.5) / totalRows);
                if (string.Equals(zone.Shape, "single", StringComparison.OrdinalIgnoreCase))
                {
                    var x = NormalizeCoord((cellStart + 0.5) / totalWidth);
                    for (var i = 0; i < len; i++)
                    {
                        positions.Add(new NormalizedPoint(x, y));
                    }
                }
                else
                {
                    var denom = (double)len;
                    for (var i = 0; i < len; i++)
                    {
                        var localX = (i + 0.5) / denom;
                        var x = NormalizeCoord((cellStart + localX) / totalWidth);
                        positions.Add(new NormalizedPoint(x, y));
                    }
                }
            }

            ranges[dev.Id] = start..positions.Count;
        }

        return ([.. positions], ranges);
    }

    // ------------------------------------------------------------------ colour math (color.rs & color_math.rs)

    /// <summary>Convert 8-bit sRGB to linear light using the exact IEC 61966-2-1 EOTF.</summary>
    public static LinearRgb SrgbToLinear(SrgbColor c) =>
        new(SrgbToLinearLut[c.R], SrgbToLinearLut[c.G], SrgbToLinearLut[c.B]);

    /// <summary>Exact IEC 61966-2-1 sRGB EOTF for a single channel in <c>[0, 1]</c>.</summary>
    public static float SrgbChannelToLinear(float c)
    {
        c = Math.Clamp(c, 0f, 1f);
        return c <= 0.04045f ? c / 12.92f : MathF.Pow((c + 0.055f) / 1.055f, 2.4f);
    }

    /// <summary>Quantize linear RGB to 8-bit sRGB, clamping to <c>[0, 1]</c> and mapping NaN to 0.</summary>
    public static SrgbColor Quantize(LinearRgb c) =>
        new(LinearToSrgbByte(c.R), LinearToSrgbByte(c.G), LinearToSrgbByte(c.B));

    /// <summary>
    /// Convert an HSV hue (in turns: 0 = red, 1/3 = green, 2/3 = blue) at full saturation and value
    /// in sRGB primaries to linear RGB.
    /// </summary>
    public static LinearRgb HsvHueToLinear(float hueTurns)
    {
        var h = float.IsFinite(hueTurns) ? RemEuclid(hueTurns, 1f) : 0f;
        var sector = h * 6f;
        if (sector < 1f)
        {
            return new LinearRgb(1f, SrgbChannelToLinear(sector), 0f);
        }
        if (sector < 2f)
        {
            return new LinearRgb(SrgbChannelToLinear(2f - sector), 1f, 0f);
        }
        if (sector < 3f)
        {
            return new LinearRgb(0f, 1f, SrgbChannelToLinear(sector - 2f));
        }
        if (sector < 4f)
        {
            return new LinearRgb(0f, SrgbChannelToLinear(4f - sector), 1f);
        }
        if (sector < 5f)
        {
            return new LinearRgb(SrgbChannelToLinear(sector - 4f), 0f, 1f);
        }
        return new LinearRgb(1f, 0f, SrgbChannelToLinear(6f - sector));
    }

    private static LinearRgb ScaleLinear(LinearRgb c, float scale) =>
        new(c.R * scale, c.G * scale, c.B * scale);

    private static float SanitizeChannel(float c) =>
        float.IsNaN(c) || c <= 0f ? 0f : c >= 1f ? 1f : c;

    private static byte LinearToSrgbByte(float c)
    {
        c = SanitizeChannel(c);
        var s = c <= 0.0031308f
            ? 12.92f * c
            : 1.055f * MathF.Pow(c, 1f / 2.4f) - 0.055f;
        var rounded = MathF.Round(s * 255f, MidpointRounding.AwayFromZero);
        return (byte)Math.Clamp(rounded, 0f, 255f);
    }

    private static float[] BuildSrgbToLinearLut()
    {
        var lut = new float[256];
        for (var i = 0; i < 256; i++)
        {
            lut[i] = SrgbChannelToLinear(i / 255f);
        }
        return lut;
    }

    private static float NormalizeCoord(double v) =>
        double.IsFinite(v) ? Math.Clamp((float)v, 0f, 1f) : 0f;

    private static double RemEuclid(double a, double b)
    {
        var r = a % b;
        if (r < 0.0)
        {
            r += b;
        }
        return r >= b ? 0.0 : r;
    }

    private static float RemEuclid(float a, float b)
    {
        var r = a % b;
        if (r < 0f)
        {
            r += b;
        }
        return r >= b ? 0f : r;
    }

    // ------------------------------------------------------------------ Oklab (color_math.rs)

    private readonly record struct Oklab(float L, float A, float B)
    {
        public static Oklab FromLinear(LinearRgb c)
        {
            var l = 0.41222147f * c.R + 0.53633255f * c.G + 0.051445995f * c.B;
            var m = 0.2119035f * c.R + 0.6806995f * c.G + 0.10739696f * c.B;
            var s = 0.08830246f * c.R + 0.28171884f * c.G + 0.6299787f * c.B;

            var l_ = MathF.Cbrt(l);
            var m_ = MathF.Cbrt(m);
            var s_ = MathF.Cbrt(s);

            return new Oklab(
                0.21045426f * l_ + 0.7936178f * m_ - 0.004072047f * s_,
                1.9779985f * l_ - 2.4285922f * m_ + 0.4505937f * s_,
                0.025904037f * l_ + 0.78277177f * m_ - 0.80867577f * s_);
        }

        public LinearRgb ToLinear()
        {
            var l_ = L + 0.39633778f * A + 0.21580376f * B;
            var m_ = L - 0.105561346f * A - 0.06385417f * B;
            var s_ = L - 0.08948418f * A - 1.2914855f * B;

            var l = l_ * l_ * l_;
            var m = m_ * m_ * m_;
            var s = s_ * s_ * s_;

            return new LinearRgb(
                Math.Clamp(4.0767417f * l - 3.3077116f * m + 0.23096994f * s, 0f, 1f),
                Math.Clamp(-1.268438f * l + 2.6097574f * m - 0.34131938f * s, 0f, 1f),
                Math.Clamp(-0.0041960863f * l - 0.7034186f * m + 1.7076147f * s, 0f, 1f));
        }

        public static Oklab Lerp(Oklab a, Oklab b, float t) =>
            new(
                a.L + (b.L - a.L) * t,
                a.A + (b.A - a.A) * t,
                a.B + (b.B - a.B) * t);
    }

    // ------------------------------------------------------------------ param parsing helpers

    private static SrgbColor ParseHexOrDefault(string? hex, SrgbColor fallback) =>
        ColorUtil.TryParseHex(hex, out var r, out var g, out var b) ? new SrgbColor(r, g, b) : fallback;

    private static SrgbColor GetColor(IReadOnlyDictionary<string, JsonElement>? parameters, string key, SrgbColor fallback)
    {
        if (parameters is not null && parameters.TryGetValue(key, out var el) && el.ValueKind == JsonValueKind.String)
        {
            return ParseHexOrDefault(el.GetString(), fallback);
        }
        return fallback;
    }

    private static SrgbColor[] GetColorList(IReadOnlyDictionary<string, JsonElement>? parameters, string key, SrgbColor[] fallback)
    {
        if (parameters is null || !parameters.TryGetValue(key, out var el) || el.ValueKind != JsonValueKind.Array)
        {
            return fallback;
        }
        var len = el.GetArrayLength();
        if (len < 2 || len > 8)
        {
            return fallback;
        }
        var result = new SrgbColor[len];
        var i = 0;
        foreach (var item in el.EnumerateArray())
        {
            if (item.ValueKind != JsonValueKind.String || !ColorUtil.TryParseHex(item.GetString(), out var r, out var g, out var b))
            {
                return fallback;
            }
            result[i++] = new SrgbColor(r, g, b);
        }
        return result;
    }

    private static double GetNumber(IReadOnlyDictionary<string, JsonElement>? parameters, string key, double fallback, double min, double max)
    {
        if (parameters is null || !parameters.TryGetValue(key, out var el))
        {
            return fallback;
        }
        double value;
        if (el.ValueKind == JsonValueKind.Number && el.TryGetDouble(out value) && double.IsFinite(value))
        {
            return Math.Clamp(value, min, max);
        }
        if (el.ValueKind == JsonValueKind.String
            && double.TryParse(el.GetString(), NumberStyles.Float, CultureInfo.InvariantCulture, out value)
            && double.IsFinite(value))
        {
            return Math.Clamp(value, min, max);
        }
        return fallback;
    }

    private static string GetString(IReadOnlyDictionary<string, JsonElement>? parameters, string key, string fallback)
    {
        if (parameters is not null && parameters.TryGetValue(key, out var el) && el.ValueKind == JsonValueKind.String)
        {
            var s = el.GetString();
            if (!string.IsNullOrEmpty(s))
            {
                return s.ToLowerInvariant();
            }
        }
        return fallback;
    }
}
