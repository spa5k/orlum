// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.Design.Screens;

/// <summary>Home: scenes, every device as a picture tile, and the PC at a glance.</summary>
public sealed class HomeScreen : Screen
{
    private readonly StackPanel _content = new();
    private readonly List<LedStrip> _previews = [];
    private readonly List<HistoryChart> _sparks = [];
    private readonly ToggleSwitch _lights;
    private TextBlock? _cpu, _gpu, _fan, _gpuTile;
    private bool _sync;

    public HomeScreen() : base(Greeting(), "6 devices connected. Everything is working.")
    {
        _lights = Ui.Toggle(State.LightsOn, on =>
        {
            if (_sync) return;
            State.LightsOn = on;
            State.Touch();
        }, "Lights");
        HeaderRight(Ui.H(12, Ui.T("Lights", 14, Pal.Text2), _lights));

        Add(_content);
        Build();
        State.Changed += Build;
        Every(1000, Tick);
        Frame((t, _) => { foreach (var p in _previews) p.Paint(t); });
    }

    public override void Dispose()
    {
        State.Changed -= Build;
        base.Dispose();
    }

    private static string Greeting() => DateTime.Now.Hour switch
    {
        < 5 => "Good evening",
        < 12 => "Good morning",
        < 18 => "Good afternoon",
        _ => "Good evening",
    };

    private void Build()
    {
        _sync = true;
        _lights.IsOn = State.LightsOn;
        _sync = false;
        _content.Children.Clear();
        _previews.Clear();
        _sparks.Clear();

        // ---- Scenes ----
        var edit = new HyperlinkButton { Content = "Edit scenes", Padding = new Thickness(8, 4, 8, 4) };
        edit.Click += (_, _) => Window.Navigate("scenes");
        _content.Children.Add(Ui.Section("Scenes", "One click sets your lights and fans.", edit));
        var scenes = new AutoGrid { MinItemWidth = 150, MaxColumns = 4 };
        foreach (var scene in State.Scenes) scenes.Children.Add(SceneTile(scene));
        _content.Children.Add(scenes);

        // ---- Devices ----
        _content.Children.Add(Ui.Section("Your devices"));
        _gpuTile = Ui.T($"{State.GpuTemp:0} °C", 12, Pal.Text2);
        var grid = new AutoGrid { MinItemWidth = 200, MaxColumns = 3 };
        grid.Children.Add(Tile(Art.Mouse(out _), 84, "Mouse", "SC900 Pro", "Wireless", Ui.Battery(State.MouseBattery, 12, Pal.Text2), "mouse"));
        grid.Children.Add(Tile(Art.Keyboard(), 64, "Keyboard", "Sample keyboard", "USB", LightDot(State.Keyboard), "keyboard"));
        grid.Children.Add(Tile(Art.Headset(), 84, "Headset", "HyperX Cloud Alpha Wireless", "Wireless", Ui.Battery(State.HeadsetBattery, 12, Pal.Text2), "headset"));
        grid.Children.Add(Tile(Art.Microphone(), 84, "Microphone", "Razer Seiren V3 Mini", "USB", Ui.T(State.MicMuted ? "Muted" : "Ready", 12, Pal.Text2), "mic"));
        grid.Children.Add(Tile(Art.GraphicsCard(), 64, "Graphics card", "Gigabyte GeForce RTX 5070 Ti", "Inside this PC", _gpuTile, "gpu"));
        grid.Children.Add(Tile(Art.Tower(), 84, "Cooling & lights", "MSI MAG X870E Tomahawk", "Inside this PC", LightDot(State.TopStrip), "pc"));
        _content.Children.Add(grid);

        // ---- This PC ----
        _content.Children.Add(Ui.Section("This PC", "Tap for more detail."));
        _cpu = Ui.Big();
        _gpu = Ui.Big();
        _fan = Ui.Big();
        var stats = Ui.G("*,A,*,A,*", 0,
            Stat("Processor", _cpu, "°C", new HistoryChart(30, 90, "", 36, labels: false).Add(State.CpuTempHistory.Values)),
            Ui.VLine(),
            Stat("Graphics card", _gpu, "°C", new HistoryChart(30, 90, "", 36, labels: false).Add(State.GpuTempHistory.Values)),
            Ui.VLine(),
            Stat($"Fans · {State.FanSummary}", _fan, "rpm", new HistoryChart(0, 1800, "", 36, labels: false).Add(State.CpuFanHistory.Values)));
        var card = Ui.Card(stats, 0);
        Ui.Clickable(card, () => Window.Navigate("health"), () => Pal.Card, () => Pal.Mix(Pal.Card, Pal.Text, 0.03));
        _content.Children.Add(card);
        Tick();
    }

    private void Tick()
    {
        if (_cpu == null) return;
        _cpu.Text = $"{State.CpuTemp:0}";
        _gpu!.Text = $"{State.GpuTemp:0}";
        _fan!.Text = $"{State.Rpm(State.CpuTemp, 1800)}";
        _gpuTile!.Text = $"{State.GpuTemp:0} °C";
        foreach (var s in _sparks) s.Redraw();
    }

    private FrameworkElement Stat(string label, TextBlock value, string unit, HistoryChart spark)
    {
        _sparks.Add(spark);
        var u = Ui.T(unit, 13, Pal.Text2).Mar(0, 0, 0, 5);
        u.VerticalAlignment = VerticalAlignment.Bottom;
        spark.Margin = new Thickness(0, 6, 0, 0);
        spark.IsHitTestVisible = false;
        var p = Ui.V(2, Ui.T(label, 13, Pal.Text2), Ui.H(6, value, u), spark);
        p.Margin = new Thickness(20, 14, 20, 16);
        return p;
    }

    /// <summary>A small dot in the device's current light colour, with a short description.</summary>
    private static FrameworkElement LightDot(Zone zone)
    {
        var glow = Light.At(zone, 0.5, 0);
        var dot = Ui.Dot(Pal.Lit(glow), 10);
        dot.Stroke = Ui.B(glow.S > 0 ? Pal.LedStroke : Pal.Text3);
        dot.StrokeThickness = 1;
        string text = glow.S <= 0 ? "Lights off" : State.LightFor(zone).Fx switch
        {
            Fx.Solid => Swatch.NameOf(State.LightFor(zone).Color),
            var fx => State.FxNames[(int)fx],
        };
        return Ui.H(6, dot, Ui.T(text, 12, Pal.Text2));
    }

    private Border SceneTile(Scene scene)
    {
        bool on = State.CurrentScene == scene;
        var check = Ui.Icon("", 12, Pal.OnAccent);
        var badge = new Border { Width = 20, Height = 20, CornerRadius = new CornerRadius(10), Background = Ui.B(Pal.Accent), Child = check, Opacity = on ? 1 : 0 };
        var top = Ui.G("*,A", 0, Ui.Icon(scene.Glyph, 20, on ? Pal.Accent : Pal.Text2), badge);
        ((FrameworkElement)top.Children[0]).HorizontalAlignment = HorizontalAlignment.Left;

        var strip = ScenesScreen.Preview(scene, 14, 6);
        _previews.Add(strip);
        var inner = Ui.V(2, top, Ui.T(scene.Name, 14, semi: true).Mar(0, 12, 0, 0), Ui.T(scene.Description, 12, Pal.Text2, wrap: true), Ui.Well(strip, 4).Mar(0, 10, 0, 0));
        ((TextBlock)inner.Children[2]).MinHeight = 32;
        ((TextBlock)inner.Children[2]).VerticalAlignment = VerticalAlignment.Top;

        var tile = new Border
        {
            Child = inner,
            Padding = new Thickness(on ? 15 : 16, on ? 13 : 14, on ? 15 : 16, on ? 13 : 14),
            CornerRadius = new CornerRadius(8),
            BorderThickness = new Thickness(on ? 2 : 1),
            BorderBrush = Ui.B(on ? Pal.Accent : Pal.CardStroke),
        };
        tile.Named($"Scene {scene.Name}");
        Ui.Clickable(tile, () => State.ApplyScene(scene), () => Pal.Card, () => Pal.Mix(Pal.Card, Pal.Text, 0.04));
        return tile;
    }

    private static Button Tile(Canvas art, double artHeight, string name, string model, string link, FrameworkElement extra, string page)
    {
        var stage = new Grid { Height = 92, Margin = new Thickness(0, 0, 0, 12) };
        stage.Children.Add(Art.Fit(art, artHeight));

        var title = Ui.T(name, 14, semi: true).Center();
        var sub = Ui.T(model, 12, Pal.Text2).Center();
        extra.VerticalAlignment = VerticalAlignment.Center;
        var line = Ui.H(8, Ui.Connected(link, 12), Ui.T("·", 12, Pal.Text3), extra).Center();
        line.Margin = new Thickness(0, 8, 0, 0);
        line.Height = 18;
        var sp = Ui.V(2, stage, title, sub, line);

        var b = new Button
        {
            Content = sp,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            Padding = new Thickness(12, 18, 12, 18),
            CornerRadius = new CornerRadius(8),
            Background = Ui.B(Pal.Card),
            BorderBrush = Ui.B(Pal.CardStroke),
        };
        b.Named($"Open {name}");
        b.Click += (_, _) => Window.Navigate(page);
        return b;
    }
}
