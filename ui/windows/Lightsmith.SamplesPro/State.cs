// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Windows.Foundation;
using Windows.UI;

namespace Lightsmith.SamplesPro;

/// <summary>
/// Mock data for the whole sample, kept in memory so choices survive moving between screens.
/// Nothing here reads from or writes to the Lightsmith service or any hardware.
/// </summary>
public static class State
{
    public sealed record Scene(string Name, string Description, string Glyph);

    public sealed class LightStrip(string name, string port, int leds, bool fixedCount = false)
    {
        public string Name { get; } = name;
        public string Port { get; } = port;
        public int Leds { get; set; } = leds;
        public bool FixedCount { get; } = fixedCount;
        public bool On { get; set; } = true;
    }

    public static event Action? Changed;
    public static void Notify() => Changed?.Invoke();

    // ---- Scenes and shared lighting -------------------------------------------------------
    public static readonly Scene[] Scenes =
    [
        new("Lights off", "All lights off, quiet fans", ""),
        new("Work", "Soft white, quiet fans", ""),
        new("Evening", "Dim warm glow", ""),
        new("Gaming", "Your colour, cooler PC", ""),
    ];

    public static string CurrentScene = "Work";
    public static bool LightsOn = true;
    public static Color LightColor = SwatchPicker.Swatches[0].Color;
    public static double Brightness = 70;
    public static int LightStyle;          // 0 solid, 1 breathing, 2 wave, 3 colour cycle
    public static double LightSpeed = 40;

    public static readonly string[] LightStyles = ["Solid", "Breathing", "Wave", "Colour cycle"];

    public static void ApplyScene(string name)
    {
        CurrentScene = name;
        KeyColors.Clear();
        switch (name)
        {
            case "Lights off":
                LightsOn = false;
                SetFanPreset(0);
                break;
            case "Work":
                LightsOn = true; LightColor = SwatchPicker.Swatches[0].Color; Brightness = 70; LightStyle = 0; KeyStyle = 0;
                SetFanPreset(0);
                break;
            case "Evening":
                LightsOn = true; LightColor = SwatchPicker.Swatches[1].Color; Brightness = 35; LightStyle = 0; KeyStyle = 0;
                SetFanPreset(0);
                break;
            case "Gaming":
                LightsOn = true; LightColor = SwatchPicker.Swatches[5].Color; Brightness = 100; LightStyle = 0; KeyStyle = 0;
                SetFanPreset(2);
                break;
        }
        Notify();
    }

    public static string LightSummary => LightsOn ? $"{SwatchPicker.NameOf(LightColor)} · {Brightness:0}%" : "Lights off";

    // ---- Mouse (SC900 Pro) ----------------------------------------------------------------
    public static readonly string[] MouseButtons = ["Left button", "Right button", "Wheel click", "Top button", "Side button, front", "Side button, back"];
    public static readonly string[] MouseActions =
        ["Click", "Right-click", "Middle-click", "Back", "Forward", "Change pointer speed", "Copy", "Paste", "Play or pause", "Mute sound", "Do nothing"];
    public static readonly int[] MouseDefaults = [0, 1, 2, 5, 4, 3];
    public static int[] MouseAssign = [.. MouseDefaults];
    public static int MouseSelected;
    public static readonly int[] DpiSteps = [400, 800, 1200, 1600, 2400, 3200, 4800, 6400];
    public static int DpiIndex = 3;
    public static int PollIndex = 1;
    public static int MouseSleepIndex = 1;
    public static bool MouseLowBatteryWarning = true;
    public const int MouseBattery = 78;

    // ---- Keyboard -------------------------------------------------------------------------
    public static readonly Dictionary<string, Color> KeyColors = [];
    public static readonly Dictionary<string, int> KeyRemaps = [];
    public static readonly HashSet<string> KeySelection = [];
    public static int KeyStyle;            // 0 solid, 1 breathing, 2 wave, 3 on press
    public static double KeySpeed = 40;

    // ---- Headset (HyperX Cloud Alpha Wireless) and microphone (Razer Seiren V3 Mini) ------
    public const int HeadsetBattery = 64;
    public static bool HearMyVoice = true;
    public static double HearMyVoiceLevel = 40;
    public static double HeadsetMicVolume = 80;
    public static bool HeadsetMicMuted;
    public static int AutoOffIndex = 1;
    public static int EqPreset;
    public static double[] Eq = new double[10];
    public static readonly string[] EqPresetNames = ["Flat", "Bass boost", "Clear voice", "Bright", "Custom"];
    public static readonly double[][] EqPresets =
    [
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [5, 4, 3, 1, 0, 0, 0, 0, 0, 0],
        [-2, -1, 0, 1, 3, 4, 3, 2, 1, 0],
        [0, 0, 0, 0, 0, 1, 2, 3, 4, 5],
    ];

    public static double MicVolume = 65;
    public static bool MicMuted;
    public static bool MicMonitor;

    // ---- This PC (MSI MAG X870E Tomahawk, Gigabyte GeForce RTX 5070 Ti) --------------------
    public static readonly LightStrip[] Strips =
    [
        new("Case fans", "JAF connector", 48),
        new("Top light strip", "JARGB 1 connector", 60),
        new("Rear fan", "JARGB 2 connector", 16),
        new("Processor cooler", "JARGB 3 connector", 60),
        new("Graphics card", "Gigabyte GeForce RTX 5070 Ti", 14, fixedCount: true),
    ];

    public static readonly string[] FanPresetNames = ["Quiet", "Balanced", "Performance"];
    private static readonly Point[][] FanPresets =
    [
        [new(30, 20), new(50, 25), new(65, 40), new(80, 65), new(92, 100)],
        [new(30, 25), new(45, 35), new(60, 50), new(75, 75), new(86, 100)],
        [new(30, 40), new(40, 50), new(55, 70), new(68, 90), new(78, 100)],
    ];

    /// <summary>0 quiet, 1 balanced, 2 performance, -1 when the curve was edited by hand.</summary>
    public static int FanPreset;
    public static List<Point> FanCurve = [.. FanPresets[0]];

    public static void SetFanPreset(int preset)
    {
        FanPreset = preset;
        FanCurve = [.. FanPresets[preset]];
    }

    public static string FanSummary => FanPreset < 0 ? "Custom" : FanPresetNames[FanPreset];

    /// <summary>Fan speed in percent for a temperature, read off the curve.</summary>
    public static double FanPercentAt(double temp)
    {
        var c = FanCurve;
        if (temp <= c[0].X) return c[0].Y;
        for (int i = 1; i < c.Count; i++)
        {
            if (temp <= c[i].X)
            {
                double t = (temp - c[i - 1].X) / Math.Max(0.001, c[i].X - c[i - 1].X);
                return c[i - 1].Y + (c[i].Y - c[i - 1].Y) * t;
            }
        }
        return c[^1].Y;
    }

    // Gentle, made-up temperatures so the screens feel alive.
    private static readonly DateTime Start = DateTime.UtcNow;
    private static double Seconds => (DateTime.UtcNow - Start).TotalSeconds;
    private static double Load => CurrentScene == "Gaming" ? 14 : 0;
    public static double CpuTemp => 51 + Load + 3.5 * Math.Sin(Seconds / 6) + 1.2 * Math.Sin(Seconds / 1.7);
    public static double GpuTemp => 46 + Load * 1.2 + 2.5 * Math.Sin(Seconds / 9 + 1) + Math.Sin(Seconds / 2.3);
    public static double BoardTemp => 37 + Load * 0.2 + Math.Sin(Seconds / 15);

    public static int Rpm(double temp, int max)
    {
        double pct = FanPercentAt(temp);
        return pct < 1 ? 0 : (int)(Math.Round(max * pct / 100 / 10) * 10);
    }
}
