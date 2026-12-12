// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Diagnostics;
using Windows.Foundation;
using Windows.UI;

namespace Lightsmith.Design;

/// <summary>The light effects every lit device understands.</summary>
public enum Fx { Solid, Breathing, Wave, Cycle, Gradient, Temperature, Off }

/// <summary>How one light (or all of them) should look.</summary>
public sealed class LightSettings
{
    public Fx Fx = Fx.Solid;
    public Color Color = Swatch.SoftWhite;
    public Color Color2 = Swatch.Blue;

    public LightSettings Clone() => new() { Fx = Fx, Color = Color, Color2 = Color2 };

    public void CopyFrom(LightSettings o)
    {
        Fx = o.Fx;
        Color = o.Color;
        Color2 = o.Color2;
    }
}

/// <summary>Named colours, so people can pick "Warm amber" instead of a number.</summary>
public static class Swatch
{
    public static readonly Color SoftWhite = Color.FromArgb(255, 0xFF, 0xF1, 0xDC);
    public static readonly Color Amber = Color.FromArgb(255, 0xFF, 0xB0, 0x5C);
    public static readonly Color Red = Color.FromArgb(255, 0xEE, 0x5A, 0x52);
    public static readonly Color Pink = Color.FromArgb(255, 0xEC, 0x6F, 0xB1);
    public static readonly Color Purple = Color.FromArgb(255, 0x9A, 0x7D, 0xEE);
    public static readonly Color Blue = Color.FromArgb(255, 0x4F, 0x8F, 0xF7);
    public static readonly Color Teal = Color.FromArgb(255, 0x3F, 0xC4, 0xD0);
    public static readonly Color Green = Color.FromArgb(255, 0x52, 0xC2, 0x8B);

    public static readonly (string Name, Color Color)[] All =
    [
        ("Soft white", SoftWhite), ("Warm amber", Amber), ("Red", Red), ("Pink", Pink),
        ("Purple", Purple), ("Blue", Blue), ("Teal", Teal), ("Green", Green),
    ];

    public static string NameOf(Color c)
    {
        foreach (var s in All) if (s.Color == c) return s.Name;
        return "Custom colour";
    }
}

/// <summary>A light strip or lit device. Each can follow the shared look or have its own.</summary>
public sealed class Zone(string id, string name, string detail, int leds, bool fixedCount = false)
{
    public string Id { get; } = id;
    public string Name { get; } = name;
    public string Detail { get; } = detail;
    public int Leds { get; set; } = leds;
    public bool FixedCount { get; } = fixedCount;
    public bool On { get; set; } = true;
    public LightSettings Own { get; } = new();
}

/// <summary>One click sets the lights and the fans.</summary>
public sealed class Scene
{
    public string Name = "";
    public string Glyph = "";
    public bool LightsOn = true;
    public LightSettings Light = new();
    public double Brightness = 70;
    public int FanPreset;

    public string Description
    {
        get
        {
            string fans = State.FanPresetNames[Math.Clamp(FanPreset, 0, 2)].ToLowerInvariant() + " fans";
            if (!LightsOn || Light.Fx == Fx.Off) return $"Lights off, {fans}";
            string look = Light.Fx switch
            {
                Fx.Solid => Swatch.NameOf(Light.Color),
                Fx.Cycle => "Colour cycle",
                Fx.Temperature => "Follows temperature",
                _ => $"{Swatch.NameOf(Light.Color)} {State.FxNames[(int)Light.Fx].ToLowerInvariant()}",
            };
            return $"{look}, {fans}";
        }
    }
}

public sealed class Automation(string glyph, string text, string detail, bool on)
{
    public string Glyph { get; } = glyph;
    public string Text { get; } = text;
    public string Detail { get; } = detail;
    public bool On { get; set; } = on;
}

/// <summary>The last 60 seconds of one reading.</summary>
public sealed class History
{
    public const int Size = 60;
    private readonly double[] _v = new double[Size];
    private int _head;

    public void Add(double v)
    {
        _v[_head] = v;
        _head = (_head + 1) % Size;
    }

    /// <summary>Oldest first.</summary>
    public double[] Values()
    {
        var r = new double[Size];
        for (int i = 0; i < Size; i++) r[i] = _v[(_head + i) % Size];
        return r;
    }

    public double Last => _v[(_head + Size - 1) % Size];
}

/// <summary>
/// Mock data for the whole sample, kept in memory so choices survive moving between screens.
/// Nothing here reads from or writes to the Lightsmith service or any hardware.
/// </summary>
public static class State
{
    public static event Action? Changed;
    public static void Notify() => Changed?.Invoke();

    // ---- App settings ---------------------------------------------------------------------
    /// <summary>0 follows Windows, 1 light, 2 dark.</summary>
    public static int Theme;
    public static bool StartWithWindows = true;
    public static bool StartMinimised = true;
    public static bool NotifyLowBattery = true;
    public static bool NotifyDisconnected = true;
    public static bool NotifyHot = true;
    public static bool AutoUpdate = true;
    public static bool ShareDiagnostics;
    public static bool CloseToTray = true;

    // ---- Shared lighting -------------------------------------------------------------------
    public static readonly string[] FxNames = ["Solid", "Breathing", "Wave", "Colour cycle", "Gradient", "Temperature", "Off"];
    public static readonly string[] FxHelp =
    [
        "One steady colour.",
        "Slowly fades in and out.",
        "A soft wave moves across the lights.",
        "Drifts through every colour.",
        "Blends from one colour to another.",
        "Blue when cool, red when hot.",
        "Lights stay dark.",
    ];

    public static bool LightsOn = true;
    public static bool Sync = true;
    public static readonly LightSettings Shared = new();
    public static double Brightness = 70;
    public static double Speed = 40;

    public static readonly Zone Keyboard = new("kb", "Keyboard", "Sample keyboard", 87, fixedCount: true);
    public static readonly Zone CaseFans = new("jaf", "Case fans", "JAF connector", 60);
    public static readonly Zone TopStrip = new("jargb1", "Top light strip", "JARGB 1 connector", 60);
    public static readonly Zone BottomStrip = new("jargb2", "Bottom light strip", "JARGB 2 connector", 60);
    public static readonly Zone Cooler = new("jargb3", "Processor cooler", "JARGB 3 connector", 60);
    public static readonly Zone Gpu = new("gpu", "Graphics card", "Gigabyte GeForce RTX 5070 Ti", 14, fixedCount: true);

    public static readonly Zone[] Zones = [Keyboard, CaseFans, TopStrip, BottomStrip, Cooler, Gpu];
    public static readonly Zone[] Strips = [CaseFans, TopStrip, BottomStrip, Cooler];

    /// <summary>The settings a device page edits: the shared look while synced, otherwise its own.</summary>
    public static LightSettings LightFor(Zone z) => Sync ? Shared : z.Own;

    public static string LightSummary(Zone z)
    {
        if (!LightsOn || !z.On) return "Lights off";
        var s = LightFor(z);
        return s.Fx switch
        {
            Fx.Off => "Lights off",
            Fx.Solid => $"{Swatch.NameOf(s.Color)} · {Brightness:0}%",
            Fx.Cycle or Fx.Temperature => FxNames[(int)s.Fx],
            _ => $"{Swatch.NameOf(s.Color)} · {FxNames[(int)s.Fx]}",
        };
    }

    // ---- Scenes ---------------------------------------------------------------------------
    public static readonly List<Scene> Scenes =
    [
        new() { Name = "Lights off", Glyph = "", LightsOn = false, Light = new() { Fx = Fx.Off }, Brightness = 70, FanPreset = 0 },
        new() { Name = "Work", Glyph = "", Light = new() { Fx = Fx.Solid, Color = Swatch.SoftWhite }, Brightness = 70, FanPreset = 0 },
        new() { Name = "Evening", Glyph = "", Light = new() { Fx = Fx.Breathing, Color = Swatch.Amber }, Brightness = 35, FanPreset = 0 },
        new() { Name = "Gaming", Glyph = "", Light = new() { Fx = Fx.Wave, Color = Swatch.Blue, Color2 = Swatch.Purple }, Brightness = 100, FanPreset = 2 },
    ];

    public static Scene? CurrentScene = Scenes[1];

    public static void ApplyScene(Scene scene)
    {
        CurrentScene = scene;
        KeyColors.Clear();
        LightsOn = scene.LightsOn && scene.Light.Fx != Fx.Off;
        if (LightsOn)
        {
            Shared.CopyFrom(scene.Light);
            Brightness = scene.Brightness;
        }
        Sync = true;
        SetFanPreset(scene.FanPreset);
        Notify();
    }

    /// <summary>Call after changing lights or fans by hand: the scene no longer describes the setup.</summary>
    public static void Touch()
    {
        CurrentScene = null;
        Notify();
    }

    public static readonly List<Automation> Automations =
    [
        new("", "Turn lights off at 11 pm", "Every day. They come back on at 7 am.", true),
        new("", "Switch to Work when Microsoft Teams opens", "Goes back to the earlier scene when it closes.", false),
        new("", "Dim lights when the PC is idle", "After 10 minutes without mouse or keyboard.", true),
    ];

    // ---- Mouse (SC900 Pro) ----------------------------------------------------------------
    public static readonly string[] MouseButtons = ["Left button", "Right button", "Wheel click", "Top button", "Front side button", "Back side button"];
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
    public static bool KeyReact = true;

    // ---- Headset (HyperX Cloud Alpha Wireless) ----------------------------------------------
    public const int HeadsetBattery = 64;
    public static bool HearMyVoice = true;
    public static double HearMyVoiceLevel = 40;
    public static double HeadsetMicVolume = 80;
    public static bool HeadsetMicMuted;
    public static int AutoOffIndex = 1;
    public static int EqPreset = 1;
    public static double[] Eq = [5, 4, 3, 1, 0, 0, 0, 0, 0, 0];
    public static readonly (string Name, string Help, double[] Values)[] EqPresets =
    [
        ("Flat", "Sound exactly as it was made.", [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        ("Bass boost", "More rumble and punch.", [5, 4, 3, 1, 0, 0, 0, 0, 0, 0]),
        ("Clear voice", "Clearer speech for calls and podcasts.", [-3, -2, -1, 1, 3, 4, 3, 2, 1, 0]),
        ("Bright", "More sparkle and detail.", [0, 0, 0, 0, 0, 1, 2, 3, 4, 5]),
    ];

    // ---- Microphone (Razer Seiren V3 Mini) --------------------------------------------------
    public static double MicVolume = 65;
    public static bool MicMuted;
    public static bool MicMonitor;
    public static int MicNoise = 1;

    // ---- Graphics card (Gigabyte GeForce RTX 5070 Ti) ---------------------------------------
    public static bool GpuFanStop = true;

    // ---- Fans (MSI MAG X870E Tomahawk) ------------------------------------------------------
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

    // ---- Sensors: gentle, made-up readings so the screens feel alive ------------------------
    private static readonly Stopwatch Clock = Stopwatch.StartNew();
    public static double Seconds => Clock.Elapsed.TotalSeconds + 1000;
    private static double Busy => CurrentScene?.Name == "Gaming" ? 1 : 0;

    public static double CpuTempAt(double s) => 51 + Busy * 14 + 3.5 * Math.Sin(s / 6) + 1.2 * Math.Sin(s / 1.7);
    public static double GpuTempAt(double s) => 46 + Busy * 17 + 2.5 * Math.Sin(s / 9 + 1) + Math.Sin(s / 2.3);
    public static double BoardTempAt(double s) => 37 + Busy * 3 + Math.Sin(s / 15);
    public static double CpuLoadAt(double s) => Math.Clamp(14 + Busy * 38 + 9 * Math.Sin(s / 5 + 2) + 6 * Math.Sin(s / 1.3) + 4 * Math.Sin(s / 0.7), 2, 100);
    public static double GpuLoadAt(double s) => Math.Clamp(8 + Busy * 70 + 5 * Math.Sin(s / 7) + 4 * Math.Sin(s / 1.9), 1, 100);

    public static double CpuTemp => CpuTempAt(Seconds);
    public static double GpuTemp => GpuTempAt(Seconds);
    public static double BoardTemp => BoardTempAt(Seconds);
    public static double CpuLoad => CpuLoadAt(Seconds);
    public static double GpuLoad => GpuLoadAt(Seconds);

    public static int Rpm(double temp, int max)
    {
        double pct = FanPercentAt(temp);
        return pct < 1 ? 0 : (int)(Math.Round(max * pct / 100 / 10) * 10);
    }

    /// <summary>The graphics card runs its own fans. With "rest when cool" they stop below 50 °C.</summary>
    public static double GpuFanPercentAt(double temp) =>
        GpuFanStop && temp < 50 ? 0 : Math.Clamp(30 + (temp - 45) * 1.9, 30, 100);

    public static int GpuFanRpm => (int)(Math.Round(2200 * GpuFanPercentAt(GpuTemp) / 100 / 10) * 10);

    public sealed record Fan(string Name, string Where, int Max, Func<double> Rpm, Func<double> Percent);

    public static readonly Fan[] Fans =
    [
        new("Processor fan", "On the processor cooler", 1800, () => Rpm(CpuTemp, 1800), () => FanPercentAt(CpuTemp)),
        new("Front fans", "Pull cool air in", 1400, () => Rpm(CpuTemp - 4, 1400), () => FanPercentAt(CpuTemp - 4)),
        new("Rear fan", "Pushes warm air out", 1400, () => Rpm(CpuTemp - 6, 1400), () => FanPercentAt(CpuTemp - 6)),
        new("Graphics card fans", "Built into the card", 2200, () => GpuFanRpm, () => GpuFanPercentAt(GpuTemp)),
    ];

    public static readonly History CpuTempHistory = new(), GpuTempHistory = new(), CpuLoadHistory = new(),
        GpuLoadHistory = new(), CpuFanHistory = new(), GpuFanHistory = new();

    /// <summary>Called once a second by the window so charts always have a minute of history.</summary>
    public static void Sample() => SampleAt(Seconds);

    private static void SampleAt(double s)
    {
        CpuTempHistory.Add(CpuTempAt(s));
        GpuTempHistory.Add(GpuTempAt(s));
        CpuLoadHistory.Add(CpuLoadAt(s));
        GpuLoadHistory.Add(GpuLoadAt(s));
        CpuFanHistory.Add(Rpm(CpuTempAt(s), 1800));
        GpuFanHistory.Add(Math.Round(2200 * GpuFanPercentAt(GpuTempAt(s)) / 100 / 10) * 10);
    }

    static State()
    {
        Gpu.Own.Color = Swatch.Teal;
        Keyboard.Own.Color = Swatch.Blue;
        Cooler.Own.Color = Swatch.Purple;
        double now = Seconds;
        for (int i = History.Size; i > 0; i--) SampleAt(now - i);
    }
}

/// <summary>A light's colour and how strongly it is lit (0 = dark, 1 = full).</summary>
public readonly record struct Glow(Color C, double S);

/// <summary>Works out what colour a light shows at a moment in time.</summary>
public static class Light
{
    public static Glow At(Zone z, double pos, double t)
    {
        if (!State.LightsOn || !z.On) return default;
        return Sample(State.LightFor(z), pos, t, z == State.Gpu ? State.GpuTemp : State.CpuTemp);
    }

    public static Glow Sample(LightSettings s, double pos, double t, double temp, double? brightness = null, double? speedPct = null)
    {
        double level = 0.3 + 0.7 * (brightness ?? State.Brightness) / 100;
        double speed = 0.5 + (speedPct ?? State.Speed) / 100 * 4;
        return s.Fx switch
        {
            Fx.Solid => new(s.Color, level),
            Fx.Breathing => new(s.Color, level * (0.2 + 0.8 * (0.5 + 0.5 * Math.Sin(t * speed)))),
            Fx.Wave => new(s.Color, level * (0.15 + 0.85 * (0.5 + 0.5 * Math.Sin(pos * 9 - t * speed * 1.5)))),
            Fx.Cycle => new(Pal.Hsv(pos * 360 - t * speed * 40, 0.62, 1), level),
            Fx.Gradient => new(Pal.Mix(s.Color, s.Color2, 0.5 + 0.5 * Math.Sin(pos * Math.PI - Math.PI / 2 + Math.Sin(t * speed * 0.4) * 0.5)), level),
            Fx.Temperature => new(TempColour(temp), level),
            _ => default,
        };
    }

    public static bool UsesColour(Fx fx) => fx is Fx.Solid or Fx.Breathing or Fx.Wave or Fx.Gradient;
    public static bool Moves(Fx fx) => fx is Fx.Breathing or Fx.Wave or Fx.Cycle or Fx.Gradient;

    /// <summary>Blue when cool, green when comfortable, amber when warm, red when hot.</summary>
    public static Color TempColour(double temp)
    {
        (double T, Color C)[] stops = [(38, Swatch.Blue), (52, Swatch.Green), (68, Swatch.Amber), (84, Swatch.Red)];
        if (temp <= stops[0].T) return stops[0].C;
        for (int i = 1; i < stops.Length; i++)
        {
            if (temp <= stops[i].T) return Pal.Mix(stops[i - 1].C, stops[i].C, (temp - stops[i - 1].T) / (stops[i].T - stops[i - 1].T));
        }
        return stops[^1].C;
    }
}
