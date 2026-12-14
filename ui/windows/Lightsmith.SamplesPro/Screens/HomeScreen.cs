// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.SamplesPro.Screens;

/// <summary>Home: scenes, every device with its connection and battery, and the PC at a glance.</summary>
public sealed class HomeScreen : Screen
{
    private readonly MainWindow _window;
    private readonly StackPanel _content = new();
    private TextBlock? _cpu, _gpu, _fan, _gpuRow;

    public HomeScreen(MainWindow window) : base("Home", "6 devices connected. Everything is working.")
    {
        _window = window;
        Add(_content);
        Build();
        State.Changed += Build;
        Every(1000, Tick);
    }

    public override void Dispose()
    {
        State.Changed -= Build;
        base.Dispose();
    }

    private void Build()
    {
        _content.Children.Clear();

        // ---- Scenes ----
        _content.Children.Add(Ui.Section("Scenes", "One click sets your lights and fans."));
        var scenes = new Grid { ColumnSpacing = 12, RowSpacing = 12 };
        for (int i = 0; i < State.Scenes.Length; i++)
        {
            var tile = SceneTile(State.Scenes[i]);
            scenes.Children.Add(tile);
        }
        bool? narrow = null;
        scenes.SizeChanged += (_, e) =>
        {
            bool n = e.NewSize.Width < 600;
            if (n == narrow) return;
            narrow = n;
            scenes.ColumnDefinitions.Clear();
            scenes.RowDefinitions.Clear();
            int cols = n ? 2 : 4;
            for (int c = 0; c < cols; c++) scenes.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            for (int r = 0; r < 4 / cols; r++) scenes.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            for (int i = 0; i < scenes.Children.Count; i++) ((FrameworkElement)scenes.Children[i]).At(i % cols, i / cols);
        };
        _content.Children.Add(scenes);

        // ---- Devices ----
        _content.Children.Add(Ui.Section("Your devices"));
        var lights = LightDetail();
        _gpuRow = Ui.T($"{State.GpuTemp:0} °C", 13, Pal.Text2);
        _content.Children.Add(Ui.Rows(
            DeviceRow("", "Mouse", "SC900 Pro", "Wireless", Ui.Battery(State.MouseBattery), "mouse"),
            DeviceRow("", "Keyboard", "Sample keyboard", "USB", LightDetail(), "keyboard"),
            DeviceRow("", "Headset", "HyperX Cloud Alpha Wireless", "Wireless", Ui.Battery(State.HeadsetBattery), "headset"),
            DeviceRow("", "Microphone", "Razer Seiren V3 Mini", "USB", Ui.T(State.MicMuted ? "Muted" : "Ready", 13, Pal.Text2), "headset"),
            DeviceRow("", "Motherboard lights", "MSI MAG X870E Tomahawk", "Inside this PC", lights, "pc"),
            DeviceRow("", "Graphics card", "Gigabyte GeForce RTX 5070 Ti", "Inside this PC", _gpuRow, "pc")));

        // ---- This PC ----
        _content.Children.Add(Ui.Section("This PC"));
        _cpu = Big();
        _gpu = Big();
        _fan = Big();
        var stats = Ui.G("*,A,*,A,*", 0,
            Stat("Processor", _cpu, "°C"),
            VLine(),
            Stat("Graphics card", _gpu, "°C"),
            VLine(),
            Stat($"Fans · {State.FanSummary}", _fan, "rpm"));
        var card = Ui.Card(stats, 0);
        Ui.Clickable(card, () => { App.StartTab = 1; _window.Navigate("pc"); }, () => Pal.Card, () => Pal.Mix(Pal.Card, Pal.Text, 0.03));
        _content.Children.Add(card);
        Tick();
    }

    private void Tick()
    {
        if (_cpu == null) return;
        _cpu.Text = $"{State.CpuTemp:0}";
        _gpu!.Text = $"{State.GpuTemp:0}";
        _fan!.Text = $"{State.Rpm(State.CpuTemp, 1800)}";
        _gpuRow!.Text = $"{State.GpuTemp:0} °C";
    }

    private static TextBlock Big()
    {
        var t = Ui.T("", 28, semi: true);
        t.FontFamily = Ui.Display;
        return t;
    }

    private static Border VLine() => new() { Width = 1, Background = Ui.B(Pal.Divider), Margin = new Thickness(0, 16, 0, 16) };

    private static FrameworkElement Stat(string label, TextBlock value, string unit)
    {
        var u = Ui.T(unit, 13, Pal.Text2).Mar(0, 0, 0, 5);
        u.VerticalAlignment = VerticalAlignment.Bottom;
        var p = Ui.V(2, Ui.T(label, 13, Pal.Text2), Ui.H(6, value, u));
        p.Margin = new Thickness(20, 14, 20, 16);
        return p;
    }

    private static FrameworkElement LightDetail()
    {
        var dot = Ui.Dot(State.LightsOn ? Pal.Lit(State.LightColor, 0.35 + 0.65 * State.Brightness / 100) : Colors.Transparent, 12);
        dot.Stroke = Ui.B(State.LightsOn ? Pal.LedStroke : Pal.Text3);
        dot.StrokeThickness = 1;
        return Ui.H(8, dot, Ui.T(State.LightSummary, 13, Pal.Text2));
    }

    private Border SceneTile(State.Scene scene)
    {
        bool on = State.CurrentScene == scene.Name;
        var check = Ui.Icon("", 12, Pal.OnAccent);
        var badge = new Border { Width = 20, Height = 20, CornerRadius = new CornerRadius(10), Background = Ui.B(Pal.Accent), Child = check, Opacity = on ? 1 : 0 };
        var top = Ui.G("*,A", 0, Ui.Icon(scene.Glyph, 20, on ? Pal.Accent : Pal.Text2), badge);
        ((FrameworkElement)top.Children[0]).HorizontalAlignment = HorizontalAlignment.Left;
        var inner = Ui.V(2, top, Ui.T(scene.Name, 14, semi: true).Mar(0, 14, 0, 0), Ui.T(scene.Description, 12, Pal.Text2, wrap: true));

        var tile = new Border
        {
            Child = inner,
            Padding = new Thickness(on ? 15 : 16, on ? 13 : 14, on ? 15 : 16, on ? 15 : 16),
            CornerRadius = new CornerRadius(8),
            BorderThickness = new Thickness(on ? 2 : 1),
            BorderBrush = Ui.B(on ? Pal.Accent : Pal.CardStroke),
        };
        Ui.Clickable(tile, () => State.ApplyScene(scene.Name), () => Pal.Card, () => Pal.Mix(Pal.Card, Pal.Text, 0.04));
        return tile;
    }

    private Border DeviceRow(string glyph, string name, string model, string link, FrameworkElement detail, string target)
    {
        var icon = new Border { Width = 36, Height = 36, CornerRadius = new CornerRadius(8), Background = Ui.B(Pal.Inset), Child = Ui.Icon(glyph, 18) };
        var text = Ui.V(1, Ui.T(name), Ui.T(model, 12, Pal.Text2));
        text.VerticalAlignment = VerticalAlignment.Center;
        detail.VerticalAlignment = VerticalAlignment.Center;
        var g = Ui.G("A,*,170,160,A", 14, icon, text, detail, Connected(link), Ui.Icon("", 12, Pal.Text3));
        var row = new Border { Child = g, Padding = new Thickness(16, 10, 20, 10) };
        Ui.Clickable(row, () => _window.Navigate(target));
        return row;
    }
}
