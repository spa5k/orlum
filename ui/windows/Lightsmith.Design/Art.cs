// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using Windows.System;
using Windows.UI;

namespace Lightsmith.Design;

/// <summary>The keyboard layout as data, shared by the small drawing and the keyboard screen.</summary>
public static class KeyLayout
{
    public const double Cols = 18.5, Rows = 6.5;

    public sealed record Key(string Id, string Label, double X, double Y, double W, VirtualKey Vk);

    public static readonly IReadOnlyList<Key> Keys = Build();

    private static List<Key> Build()
    {
        var keys = new List<Key>();

        void Row(double y, params (string Label, double W, int Vk)[] row)
        {
            double x = 0;
            foreach (var (label, w, vk) in row)
            {
                if (label.Length > 0)
                {
                    string id = label;
                    while (keys.Any(k => k.Id == id)) id += "2";
                    VirtualKey key = vk != 0 ? (VirtualKey)vk
                        : label.Length == 1 && char.IsLetter(label[0]) ? VirtualKey.A + (label[0] - 'A')
                        : label.Length == 1 && char.IsDigit(label[0]) ? VirtualKey.Number0 + (label[0] - '0')
                        : VirtualKey.None;
                    keys.Add(new Key(id, label, x, y, w, key));
                }
                x += w;
            }
        }

        static (string, double, int) K(string label, double w = 1, int vk = 0) => (label, w, vk);
        static (string, double, int) Gap(double w) => ("", w, 0);

        Row(0, K("Esc", 1, 27), Gap(1), K("F1", 1, 112), K("F2", 1, 113), K("F3", 1, 114), K("F4", 1, 115), Gap(0.5),
            K("F5", 1, 116), K("F6", 1, 117), K("F7", 1, 118), K("F8", 1, 119), Gap(0.5),
            K("F9", 1, 120), K("F10", 1, 121), K("F11", 1, 122), K("F12", 1, 123), Gap(0.5),
            K("PrtSc", 1, 44), K("ScrLk", 1, 145), K("Pause", 1, 19));
        Row(1.5, K("`", 1, 192), K("1"), K("2"), K("3"), K("4"), K("5"), K("6"), K("7"), K("8"), K("9"), K("0"), K("-", 1, 189), K("=", 1, 187), K("Back", 2, 8), Gap(0.5),
            K("Ins", 1, 45), K("Home", 1, 36), K("PgUp", 1, 33));
        Row(2.5, K("Tab", 1.5, 9), K("Q"), K("W"), K("E"), K("R"), K("T"), K("Y"), K("U"), K("I"), K("O"), K("P"), K("[", 1, 219), K("]", 1, 221), K("\\", 1.5, 220), Gap(0.5),
            K("Del", 1, 46), K("End", 1, 35), K("PgDn", 1, 34));
        Row(3.5, K("Caps", 1.75, 20), K("A"), K("S"), K("D"), K("F"), K("G"), K("H"), K("J"), K("K"), K("L"), K(";", 1, 186), K("'", 1, 222), K("Enter", 2.25, 13));
        Row(4.5, K("Shift", 2.25, 16), K("Z"), K("X"), K("C"), K("V"), K("B"), K("N"), K("M"), K(",", 1, 188), K(".", 1, 190), K("/", 1, 191), K("Shift", 2.75, 161), Gap(1.5),
            K("↑", 1, 38));
        Row(5.5, K("Ctrl", 1.25, 17), K("Win", 1.25, 91), K("Alt", 1.25, 18), K("Space", 6.25, 32), K("Alt", 1.25, 165), K("Fn", 1.25), K("Menu", 1.25, 93), K("Ctrl", 1.25, 163), Gap(0.5),
            K("←", 1, 37), K("↓", 1, 40), K("→", 1, 39));
        return keys;
    }
}

/// <summary>One light inside a drawing.</summary>
public sealed class Lamp(Zone zone, double pos, SolidColorBrush brush, Color off, double gain = 1, string? key = null)
{
    public void Paint(double t)
    {
        var g = Light.At(zone, pos, t);
        if (key != null && g.S > 0 && State.KeyColors.TryGetValue(key, out var own)) g = new Glow(own, 0.3 + 0.7 * State.Brightness / 100);
        var c = Pal.Mix(off, g.C, g.S * gain);
        if (brush.Color != c) brush.Color = c;
    }
}

/// <summary>A device drawing. It knows its lights and its fans, so a screen can bring it to life.</summary>
public sealed class ArtBoard : Canvas
{
    public List<Lamp> Lamps { get; } = [];
    public List<(RotateTransform Spin, Func<double> Rpm)> Fans { get; } = [];

    /// <summary>Colour the lights for this moment and turn the fans a little.</summary>
    public void Paint(double t, double dt)
    {
        foreach (var l in Lamps) l.Paint(t);
        foreach (var (spin, rpm) in Fans) spin.Angle = (spin.Angle + rpm() * 0.16 * dt) % 360;
    }
}

/// <summary>
/// Device drawings: soft-shaded vector art in neutral greys. Colour appears only where a device has real lights.
/// Each returns a canvas of a fixed size; wrap it with <see cref="Fit"/> to scale it.
/// </summary>
public static class Art
{
    private static Brush Body()
    {
        var b = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
        b.GradientStops.Add(new GradientStop { Color = Pal.ArtTop, Offset = 0 });
        b.GradientStops.Add(new GradientStop { Color = Pal.ArtBottom, Offset = 1 });
        return b;
    }

    private static Brush Stroke => Ui.B(Pal.ArtStroke);
    private static Brush Detail => Ui.B(Pal.ArtDetail);
    private static Brush Soft => Ui.B(Pal.ArtSoft);
    private static Brush Line => Ui.B(Pal.ArtLine);

    private static T Put<T>(Canvas c, T e, double x = 0, double y = 0) where T : UIElement
    {
        Canvas.SetLeft(e, x);
        Canvas.SetTop(e, y);
        c.Children.Add(e);
        return e;
    }

    private static Rectangle Rect(double w, double h, double r, Brush? fill, Brush? stroke = null) =>
        new() { Width = w, Height = h, RadiusX = r, RadiusY = r, Fill = fill, Stroke = stroke, StrokeThickness = stroke is null ? 0 : 1 };

    private static Ellipse Oval(double w, double h, Brush? fill, Brush? stroke = null, double thickness = 1) =>
        new() { Width = w, Height = h, Fill = fill, Stroke = stroke, StrokeThickness = stroke is null ? 0 : thickness };

    /// <summary>Wrap a drawing so it scales to the given height.</summary>
    public static Viewbox Fit(Canvas art, double height) =>
        new() { Child = art, Height = height, Stretch = Stretch.Uniform, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };

    /// <summary>Fan blades around a centre, on their own canvas so they can spin.</summary>
    private static RotateTransform Blades(Canvas c, double cx, double cy, double r, Brush blade, int count = 7)
    {
        var g = new Canvas { Width = 2 * r, Height = 2 * r, IsHitTestVisible = false };
        var spin = new RotateTransform { CenterX = r, CenterY = r };
        g.RenderTransform = spin;
        for (int k = 0; k < count; k++)
        {
            double a = 2 * Math.PI * k / count;
            g.Children.Add(new Line
            {
                X1 = r + 0.30 * r * Math.Cos(a), Y1 = r + 0.30 * r * Math.Sin(a),
                X2 = r + 0.84 * r * Math.Cos(a + 0.62), Y2 = r + 0.84 * r * Math.Sin(a + 0.62),
                Stroke = blade, StrokeThickness = Math.Max(1.5, r * 0.2), StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round,
            });
        }
        Put(c, g, cx - r, cy - r);
        return spin;
    }

    private static SolidColorBrush LampBrush(ArtBoard b, Zone zone, double pos, Color off, double gain = 1, string? key = null)
    {
        var brush = new SolidColorBrush(off);
        b.Lamps.Add(new Lamp(zone, pos, brush, off, gain, key));
        return brush;
    }

    /// <summary>
    /// Mouse seen from above, 180 x 300. Parts: left, right, wheel, top button, front side, back side.
    /// It has no lights we know of, so none are drawn.
    /// </summary>
    public static ArtBoard Mouse(out Shape[] parts)
    {
        var c = new ArtBoard { Width = 180, Height = 300 };
        parts = new Shape[6];
        var clear = new SolidColorBrush(Colors.Transparent);

        parts[4] = Put(c, Rect(16, 40, 5, Soft, Stroke), 7, 118);
        parts[5] = Put(c, Rect(16, 40, 5, Soft, Stroke), 7, 162);

        const string outline = "M90,6 C138,6 164,40 164,96 L164,200 C164,256 134,294 90,294 C46,294 16,256 16,200 L16,96 C16,40 42,6 90,6 Z";
        Put(c, Ui.Shape(outline, Body(), Stroke));

        parts[0] = Put(c, Ui.Shape("M89,7 C44,9 17,42 17,96 L17,131 C42,140 68,142 89,141 Z", clear));
        parts[1] = Put(c, Ui.Shape("M91,7 C136,9 163,42 163,96 L163,131 C138,140 112,142 91,141 Z", clear));
        Put(c, Ui.Shape("M16.5,131 C42,140 68,142 90,141 C112,142 138,140 163.5,131", null, Stroke)).IsHitTestVisible = false;
        Put(c, Ui.Shape("M90,6.5 L90,141", null, Stroke)).IsHitTestVisible = false;

        Put(c, Rect(24, 66, 12, Detail), 78, 42).IsHitTestVisible = false;
        parts[2] = Put(c, Rect(14, 42, 7, Soft, Stroke), 83, 49);
        for (int i = 0; i < 3; i++) Put(c, Rect(8, 1, 0, Stroke), 86, 60 + i * 10).IsHitTestVisible = false;
        parts[3] = Put(c, Rect(16, 18, 5, Soft, Stroke), 82, 114);

        // A soft line where the palm rest begins, and a small maker's mark.
        Put(c, Ui.Shape("M40,226 C64,240 116,240 140,226", null, Line)).IsHitTestVisible = false;
        Put(c, Rect(18, 3, 1.5, Line), 81, 252).IsHitTestVisible = false;
        return c;
    }

    /// <summary>Small keyboard, 300 x 116. When lit, each key shows the keyboard's light.</summary>
    public static ArtBoard Keyboard(bool lit = false)
    {
        var c = new ArtBoard { Width = 300, Height = 116 };
        Put(c, Rect(300, 116, 9, Ui.B(Pal.ArtBottom), Stroke));
        const double u = 15.2, ox = 9.6, oy = 9.2;
        var cap = Pal.ArtTop;
        var edge = Ui.B(Pal.A(Pal.ArtStroke, Pal.Dark ? (byte)0 : (byte)150));
        foreach (var k in KeyLayout.Keys)
        {
            Brush fill = lit ? LampBrush(c, State.Keyboard, k.X / KeyLayout.Cols, cap, 0.6, k.Id) : Ui.B(cap);
            Put(c, Rect(k.W * u - 2, u - 2, 2.5, fill, edge), ox + k.X * u, oy + k.Y * u).StrokeThickness = 0.5;
        }
        return c;
    }

    /// <summary>Headset seen from the front, 220 x 220. No lights.</summary>
    public static ArtBoard Headset()
    {
        var c = new ArtBoard { Width = 220, Height = 220 };
        const string band = "M38,118 C38,10 182,10 182,118";
        Put(c, Ui.Shape(band, null, Stroke, 14));
        Put(c, Ui.Shape(band, null, Soft, 12));
        Put(c, Ui.Shape("M60,58 C84,30 136,30 160,58", null, Line, 1));
        Put(c, Ui.Shape("M36,186 C36,212 62,214 82,208", null, Stroke, 3));
        Put(c, Rect(14, 9, 4.5, Ui.B(Pal.ArtStroke)), 78, 203);
        Put(c, Rect(14, 70, 7, Detail), 52, 111);
        Put(c, Rect(14, 70, 7, Detail), 154, 111);
        Put(c, Rect(40, 86, 18, Body(), Stroke), 16, 103);
        Put(c, Rect(40, 86, 18, Body(), Stroke), 164, 103);
        Put(c, Rect(18, 50, 9, null, Line), 27, 121);
        Put(c, Rect(18, 50, 9, null, Line), 175, 121);
        return c;
    }

    /// <summary>Small desk microphone, 160 x 220. The dot is its real status light: pass a brush to drive it.</summary>
    public static ArtBoard Microphone(Brush? status = null)
    {
        var c = new ArtBoard { Width = 160, Height = 220 };
        Put(c, Oval(92, 18, Body(), Stroke), 34, 194);
        Put(c, Rect(10, 40, 2, Ui.B(Pal.ArtStroke)), 75, 160);
        Put(c, Oval(18, 18, Soft, Stroke), 71, 150);
        Put(c, Rect(66, 146, 33, Body(), Stroke), 47, 10);
        for (int i = 0; i < 7; i++) Put(c, Rect(i is 0 or 6 ? 30 : 40, 1, 0, Line), i is 0 or 6 ? 65 : 60, 30 + i * 8);
        Put(c, Rect(66, 1, 0, Stroke), 47, 96);
        Put(c, Oval(22, 22, Soft, Stroke), 69, 108);
        Put(c, Oval(7, 7, status ?? Detail), 76.5, 115.5);
        return c;
    }

    /// <summary>Graphics card, 240 x 120, with three fans that turn and a light bar along the top.</summary>
    public static ArtBoard GraphicsCard(bool lit = false, Func<double>? rpm = null)
    {
        var c = new ArtBoard { Width = 240, Height = 120 };
        Put(c, Rect(7, 88, 2, Ui.B(Pal.ArtStroke)), 12, 16);
        Put(c, Rect(72, 8, 1, Ui.B(Pal.ArtStroke)), 56, 95);
        Put(c, Rect(206, 74, 10, Body(), Stroke), 22, 22);
        for (int i = 0; i < 3; i++)
        {
            double cx = 62 + i * 63, cy = 61;
            Put(c, Oval(50, 50, Detail), cx - 25, cy - 25);
            var spin = Blades(c, cx, cy, 23, Soft);
            if (rpm != null) c.Fans.Add((spin, rpm));
            Put(c, Oval(14, 14, Soft, Stroke), cx - 7, cy - 7);
        }
        if (lit)
        {
            for (int i = 0; i < 10; i++)
            {
                var led = Rect(7, 3.5, 1.5, LampBrush(c, State.Gpu, i / 10.0, Pal.LedOff), Ui.B(Pal.LedStroke));
                led.StrokeThickness = 0.5;
                Put(c, led, 141 + i * 8, 26);
            }
        }
        else
        {
            Put(c, Rect(79, 3.5, 1.5, Line), 141, 26);
        }
        return c;
    }

    /// <summary>PC tower with a glass side, 200 x 262: light strips, case fans, cooler and graphics card.</summary>
    public static ArtBoard Tower(bool lit = false)
    {
        var c = new ArtBoard { Width = 200, Height = 262 };
        Put(c, Rect(24, 6, 2, Ui.B(Pal.ArtStroke)), 30, 250);
        Put(c, Rect(24, 6, 2, Ui.B(Pal.ArtStroke)), 146, 250);
        Put(c, Rect(180, 240, 12, Body(), Stroke), 10, 10);
        Put(c, Rect(154, 204, 6, Ui.B(Pal.Glass), Stroke), 18, 20);
        for (int i = 0; i < 3; i++) Put(c, Rect(4, 34, 2, Line), 179, 44 + i * 58);
        Put(c, Oval(6, 6, Line), 178, 232);

        var part = Ui.B(Pal.GlassPart);
        var line = Ui.B(Pal.GlassLine);
        var off = Pal.WellOff;
        Brush Lit(Zone z, double pos) => lit ? LampBrush(c, z, pos, off) : Ui.B(off);

        Put(c, Rect(98, 152, 3, part), 26, 36);
        Put(c, Rect(146, 1, 0, line), 22, 200);

        // Top and bottom light strips.
        for (int i = 0; i < 16; i++)
        {
            Put(c, Rect(7, 3, 1.5, Lit(State.TopStrip, i / 16.0)), 27 + i * 8.6, 26);
            Put(c, Rect(7, 3, 1.5, Lit(State.BottomStrip, i / 16.0)), 27 + i * 8.6, 214);
        }

        // Processor cooler: a lit ring around a fan.
        Put(c, Oval(50, 50, Ui.B(Pal.Glass), Lit(State.Cooler, 0.5), 4), 44, 46);
        var coolerSpin = Blades(c, 69, 71, 17, line);
        if (lit) c.Fans.Add((coolerSpin, () => State.Rpm(State.CpuTemp, 1800)));
        Put(c, Oval(10, 10, part, line), 64, 66);

        // Memory.
        Put(c, Rect(4, 46, 1.5, line), 104, 48);
        Put(c, Rect(4, 46, 1.5, line), 111, 48);

        // Graphics card with its light bar.
        Put(c, Rect(100, 26, 4, part, line), 24, 118);
        for (int i = 0; i < 8; i++) Put(c, Rect(7, 3, 1.5, Lit(State.Gpu, i / 8.0)), 34 + i * 8.6, 123);
        Put(c, Rect(60, 1, 0, line), 44, 136);

        // Three case fans at the front, each with a light ring.
        for (int i = 0; i < 3; i++)
        {
            double cy = 60 + i * 50;
            Put(c, Oval(40, 40, Ui.B(Pal.Glass), Lit(State.CaseFans, i / 3.0 + 0.1), 3.5), 126, cy - 20);
            var spin = Blades(c, 146, cy, 13, line);
            if (lit) c.Fans.Add((spin, () => State.Rpm(State.CpuTemp - 4, 1400)));
            Put(c, Oval(8, 8, part, line), 142, cy - 4);
        }
        return c;
    }

    /// <summary>
    /// Motherboard seen from above, 260 x 260. Returns where its four light connectors are
    /// (processor cooler, case fans, top strip, bottom strip), each with a small light.
    /// </summary>
    public static ArtBoard Motherboard(out Point[] connectors)
    {
        var c = new ArtBoard { Width = 260, Height = 260 };
        Put(c, Rect(240, 250, 8, Body(), Stroke), 10, 5);
        Put(c, Rect(34, 86, 3, Soft, Stroke), 16, 12);
        Put(c, Rect(18, 72, 3, Detail), 60, 32);
        Put(c, Rect(70, 14, 3, Detail), 88, 14);
        Put(c, Rect(64, 64, 4, Soft, Stroke), 90, 36);
        Put(c, Rect(40, 40, 2, Detail), 102, 48);
        for (int i = 0; i < 4; i++) Put(c, Rect(5, 92, 2, Detail), 170 + i * 9, 24);
        Put(c, Rect(8, 40, 2, Soft, Stroke), 226, 40);
        Put(c, Rect(150, 7, 2, Detail), 58, 138);
        Put(c, Rect(110, 16, 3, Soft, Stroke), 70, 156);
        Put(c, Rect(150, 7, 2, Detail), 58, 192);
        Put(c, Rect(110, 16, 3, Soft, Stroke), 70, 210);
        Put(c, Rect(46, 46, 5, Soft, Stroke), 176, 142);
        Put(c, Oval(14, 14, null, Stroke), 28, 150);
        for (int i = 0; i < 5; i++) Put(c, Rect(10, 4, 1, Detail), 28 + i * 14, 240);

        connectors = [new(232, 16), new(240, 92), new(240, 168), new(232, 244)];
        Zone[] zones = [State.Cooler, State.CaseFans, State.TopStrip, State.BottomStrip];
        for (int i = 0; i < 4; i++)
        {
            var p = connectors[i];
            Put(c, Rect(16, 10, 2.5, Detail, Stroke), p.X - 8, p.Y - 5);
            var dot = Oval(6, 6, LampBrush(c, zones[i], 0.5, Pal.LedOff), Ui.B(Pal.LedStroke), 0.5);
            Put(c, dot, p.X - 3, p.Y - 3);
        }
        return c;
    }

    /// <summary>A tiny fan for list rows. Turn it with the returned transform.</summary>
    public static Canvas Fan(double size, out RotateTransform spin)
    {
        var c = new Canvas { Width = size, Height = size, VerticalAlignment = VerticalAlignment.Center };
        Put(c, Oval(size, size, Ui.B(Pal.Inset)));
        spin = Blades(c, size / 2, size / 2, size / 2 - 2, Ui.B(Pal.Text2));
        Put(c, Oval(size * 0.24, size * 0.24, Ui.B(Pal.Text2)), size * 0.38, size * 0.38);
        return c;
    }
}