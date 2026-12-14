// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace Lightsmith.Samples;

/// <summary>Color math shared by the samples.</summary>
public static class Rgb
{
    public static Color Hsv(double h, double s = 1, double v = 1)
    {
        h = ((h % 360) + 360) % 360;
        double c = v * s, x = c * (1 - Math.Abs(h / 60 % 2 - 1)), m = v - c;
        (double r, double g, double b) = h switch
        {
            < 60 => (c, x, 0d),
            < 120 => (x, c, 0d),
            < 180 => (0d, c, x),
            < 240 => (0d, x, c),
            < 300 => (x, 0d, c),
            _ => (c, 0d, x),
        };
        return Color.FromArgb(255, (byte)((r + m) * 255), (byte)((g + m) * 255), (byte)((b + m) * 255));
    }

    public static Color Scale(Color c, double k)
    {
        k = Math.Clamp(k, 0, 1);
        return Color.FromArgb(255, (byte)(c.R * k), (byte)(c.G * k), (byte)(c.B * k));
    }

    public static Color Lerp(Color a, Color b, double t)
    {
        t = Math.Clamp(t, 0, 1);
        return Color.FromArgb(255, (byte)(a.R + (b.R - a.R) * t), (byte)(a.G + (b.G - a.G) * t), (byte)(a.B + (b.B - a.B) * t));
    }

    public static Color Add(Color a, Color b, double k)
    {
        return Color.FromArgb(255, (byte)Math.Min(255, a.R + b.R * k), (byte)Math.Min(255, a.G + b.G * k), (byte)Math.Min(255, a.B + b.B * k));
    }

    public static Color Alpha(Color c, byte a) => Color.FromArgb(a, c.R, c.G, c.B);

    public static SolidColorBrush Brush(Color c) => new(c);

    public static Color Parse(string hex)
    {
        hex = hex.TrimStart('#');
        return Color.FromArgb(255, Convert.ToByte(hex[..2], 16), Convert.ToByte(hex[2..4], 16), Convert.ToByte(hex[4..6], 16));
    }

    /// <summary>What an unlit LED looks like on screen.</summary>
    public static Color Unlit => Pal.Dark ? Color.FromArgb(255, 58, 58, 62) : Color.FromArgb(255, 208, 208, 212);
    public static readonly Color Black = Colors.Black;

    /// <summary>LED color for drawing: pure black would vanish on the stage, so show a dark "unlit" LED instead.</summary>
    public static Color Led(Color c) => c.R + c.G + c.B < 36 ? Unlit : c;
}

/// <summary>Built-in effects, evaluated per LED (position 0..1 along a zone, time in seconds).</summary>
public enum Fx { Static, Breathing, Spectrum, RainbowWave, Gradient, Temperature, Off }

public sealed class FxState
{
    public Fx Effect = Fx.RainbowWave;
    public Color Primary = Rgb.Parse("4C8DFF");
    public Color Secondary = Rgb.Parse("7CD4FF");
    public double Speed = 0.5;       // 0..1
    public double Brightness = 0.9;  // 0..1
    public bool Reverse;

    public Color Eval(double pos, double t, double temp = 0.5)
    {
        double sp = 0.2 + Speed * 2.2;
        double p = Reverse ? 1 - pos : pos;
        Color c = Effect switch
        {
            Fx.Static => Primary,
            Fx.Breathing => Rgb.Scale(Primary, 0.12 + 0.88 * (0.5 + 0.5 * Math.Sin(t * sp * 2))),
            Fx.Spectrum => Rgb.Hsv(t * sp * 40),
            Fx.RainbowWave => Rgb.Hsv(p * 360 - t * sp * 120),
            Fx.Gradient => Rgb.Lerp(Primary, Secondary, 0.5 + 0.5 * Math.Sin(p * Math.PI * 2 - t * sp * 2)),
            Fx.Temperature => Rgb.Lerp(Rgb.Parse("00B4FF"), Rgb.Parse("FF2A2A"), temp),
            _ => Rgb.Black,
        };
        return Rgb.Scale(c, Brightness);
    }

    public void Set(Fx fx, string primary, double speed, double brightness, string secondary = "7CD4FF")
    {
        Effect = fx;
        Primary = Rgb.Parse(primary);
        Secondary = Rgb.Parse(secondary);
        Speed = speed;
        Brightness = brightness;
    }

    public bool UsesColor => Effect is Fx.Static or Fx.Breathing or Fx.Gradient;
    public bool UsesSpeed => Effect is Fx.Breathing or Fx.Spectrum or Fx.RainbowWave or Fx.Gradient;

    public static readonly (Fx fx, string name, string help)[] Catalog =
    [
        (Fx.Static, "One color", "A single steady color."),
        (Fx.Breathing, "Breathing", "Gently fades in and out."),
        (Fx.Spectrum, "Color cycle", "Slowly moves through every color."),
        (Fx.RainbowWave, "Rainbow", "A rainbow that flows along the lights."),
        (Fx.Gradient, "Two colors", "Two colors blending and moving."),
        (Fx.Temperature, "Heat", "Blue when your PC is cool, red when it is hot."),
        (Fx.Off, "Off", "Lights off."),
    ];
}

/// <summary>One group of lights on the PC (a strip or fan set plugged into the motherboard).</summary>
public sealed class Zone(string name, string plug, int leds, bool canEdit = true)
{
    public string Name = name;
    public string Plug = plug;
    public int Leds = leds;
    public bool CanEdit = canEdit;
    public FxState Fx = new();
}

/// <summary>Fake live sensor values that drift smoothly.</summary>
public static class Sensors
{
    private static readonly DateTime Start = DateTime.Now;
    private static double _boostFrom, _boostTo, _boostAt;

    public static double T => (DateTime.Now - Start).TotalSeconds;

    private static double Boost => _boostFrom + (_boostTo - _boostFrom) * (1 - Math.Exp(-(T - _boostAt) / 5));

    /// <summary>Pretend the PC is working harder (for example while gaming); temperatures follow slowly.</summary>
    public static void SetLoad(double degrees)
    {
        _boostFrom = Boost;
        _boostTo = degrees;
        _boostAt = T;
    }

    public static double CpuTemp => 47 + Boost + 5 * Math.Sin(T / 7) + 2 * Math.Sin(T / 1.7);
    public static double GpuTemp => 41 + Boost * 1.3 + 4 * Math.Sin(T / 9 + 1) + Math.Sin(T / 2.3);
    public static double BoardTemp => 36 + Boost * 0.3 + 1.5 * Math.Sin(T / 15);
    public static double Heat => Math.Clamp((CpuTemp - 35) / 45, 0, 1);

    private static double Jitter(double seed) => 12 * Math.Sin(T * 1.3 + seed) + 6 * Math.Sin(T * 3.1 + seed * 2);

    public static double FanPct => AppState.FanPercent(CpuTemp);
    public static double CpuFanRpm => 1900 * FanPct / 100 + Jitter(1);
    public static double CaseFanRpm => 1400 * FanPct / 100 + Jitter(2);
    public static double RearFanRpm => 1500 * FanPct / 100 + Jitter(3);
    public static double PumpRpm => 2780 + Jitter(4);
    public static double GpuFanRpm => GpuTemp < 46 ? 0 : 2600 * Math.Clamp((GpuTemp - 30) / 50, 0, 1) + Jitter(5);
}

/// <summary>All mock state shared between the sample screens. Nothing here talks to hardware.</summary>
public static class AppState
{
    public static readonly FxState Mouse = new() { Effect = Fx.Spectrum };
    public static readonly FxState Keyboard = new() { Effect = Fx.RainbowWave };
    public static int KeyboardMode = 1; // 0 static, 1 wave, 2 reactive, 3 breathing

    public static readonly Zone[] Zones =
    [
        new("Case fans", "JAF", 60),
        new("Top light strip", "JARGB 1", 60),
        new("Front light strip", "JARGB 2", 60),
        new("CPU cooler", "JARGB 3", 60),
        new("Graphics card", "built in", 16, false),
    ];

    public static bool LightsOff;

    public static readonly List<string> Profiles = ["Gaming", "Work", "Movie"];
    public static string Profile = "Gaming";

    public static readonly string[] FanPresetNames = ["Quiet", "Balanced", "Performance"];
    private static readonly (double t, double p)[][] FanPresets =
    [
        [(30, 20), (50, 28), (65, 45), (78, 70), (90, 100)],
        [(30, 25), (45, 36), (58, 55), (70, 78), (84, 100)],
        [(30, 40), (42, 56), (54, 76), (64, 92), (74, 100)],
    ];
    public static int FanPreset = 1; // -1 = custom
    public static readonly List<(double t, double p)> FanCurve = [.. FanPresets[1]];

    public static readonly List<int> DpiStages = [800, 1600, 3200];
    public static int DpiIndex = 1;
    public static int PollingHz = 1000;
    public const double MouseBattery = 78;
    public const double HeadsetBattery = 64;
    public static bool Sidetone = true;
    public static bool MicMuted;

    /// <summary>Raised whenever something changed that other screens may be showing.</summary>
    public static event Action? Changed;
    public static void Notify() => Changed?.Invoke();

    public static Color Light(FxState fx, double pos, double t) =>
        LightsOff ? Rgb.Black : fx.Eval(pos, t, Sensors.Heat);

    public static double FanPercent(double temp)
    {
        var c = FanCurve;
        if (temp <= c[0].t) return c[0].p;
        for (int i = 1; i < c.Count; i++)
        {
            if (temp <= c[i].t)
            {
                double k = (temp - c[i - 1].t) / Math.Max(0.001, c[i].t - c[i - 1].t);
                return c[i - 1].p + (c[i].p - c[i - 1].p) * k;
            }
        }
        return c[^1].p;
    }

    public static void SetFanPreset(int i)
    {
        FanPreset = i;
        FanCurve.Clear();
        FanCurve.AddRange(FanPresets[i]);
    }

    public static void ApplyProfile(string name)
    {
        Profile = name;
        LightsOff = false;
        switch (name)
        {
            case "Gaming":
                foreach (var z in Zones) z.Fx.Set(Fx.RainbowWave, "4C8DFF", 0.6, 1.0);
                Mouse.Set(Fx.Spectrum, "4C8DFF", 0.6, 1.0);
                Keyboard.Set(Fx.RainbowWave, "4C8DFF", 0.6, 1.0);
                KeyboardMode = 1;
                SetFanPreset(2);
                DpiIndex = Math.Min(1, DpiStages.Count - 1);
                Sensors.SetLoad(14);
                break;
            case "Work":
                foreach (var z in Zones) z.Fx.Set(Fx.Static, "FFE2B8", 0.3, 0.55);
                Mouse.Set(Fx.Static, "FFE2B8", 0.3, 0.5);
                Keyboard.Set(Fx.Static, "FFE2B8", 0.3, 0.6);
                KeyboardMode = 0;
                SetFanPreset(0);
                Sensors.SetLoad(0);
                break;
            case "Movie":
                foreach (var z in Zones) z.Fx.Set(Fx.Breathing, "4C8DFF", 0.15, 0.4);
                Mouse.Set(Fx.Off, "4C8DFF", 0.2, 0.3);
                Keyboard.Set(Fx.Breathing, "4C8DFF", 0.15, 0.35);
                KeyboardMode = 3;
                SetFanPreset(0);
                Sensors.SetLoad(3);
                break;
            default:
                foreach (var z in Zones) z.Fx.Set(Fx.Gradient, "4C8DFF", 0.4, 0.85);
                Mouse.Set(Fx.Breathing, "7CD4FF", 0.4, 0.8);
                Keyboard.Set(Fx.Static, "7CD4FF", 0.4, 0.8);
                KeyboardMode = 0;
                SetFanPreset(1);
                Sensors.SetLoad(5);
                break;
        }
        Notify();
    }
}
