// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Lightsmith.Samples.Pages;

/// <summary>Home: one status line, the scene, the devices as large tiles, and one quiet row for the PC.</summary>
public sealed partial class HomePage : Page
{
    private readonly StackPanel _sceneHost = new() { Orientation = Orientation.Horizontal, Spacing = 8 };
    private readonly SettingRow _sceneRow;
    private readonly ToggleSwitch _lights;
    private readonly TextBlock _health = Ui.Text("", 13, Pal.Text2);
    private Segmented? _scenes;
    private int _sceneCount = -1;
    private double _nextHealth;
    private bool _sync;

    public HomePage()
    {
        InitializeComponent();

        Root.Children.Add(Ui.Title(Greeting(), "All 6 devices are connected.", out _));

        _sceneRow = new SettingRow("Scene", _sceneHost, "");
        _lights = Ui.Switch(true, on =>
        {
            if (_sync) return;
            AppState.LightsOff = !on;
            AppState.Notify();
        });
        Root.Children.Add(new Group(_sceneRow, new SettingRow("Lights", _lights)));

        Root.Children.Add(Ui.Section("Devices"));
        var grid = new AutoGrid();
        grid.Children.Add(Tile(Art.Mouse(out _), 84, "Mouse", "Wireless", AppState.MouseBattery, "mouse"));
        grid.Children.Add(Tile(Art.Keyboard(), 62, "Keyboard", "USB", null, "keyboard"));
        grid.Children.Add(Tile(Art.Headset(), 84, "Headset", "Wireless", AppState.HeadsetBattery, "headset"));
        grid.Children.Add(Tile(Art.Microphone(), 84, "Microphone", "USB", null, "headset"));
        grid.Children.Add(Tile(Art.Tower(), 84, "PC lights and fans", "Inside this PC", null, "pc"));
        grid.Children.Add(Tile(Art.GraphicsCard(), 62, "Graphics card", "Inside this PC", null, "pc"));
        Root.Children.Add(grid);

        Root.Children.Add(Ui.Section("This PC"));
        var right = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
        right.Children.Add(_health);
        right.Children.Add(Ui.Chevron());
        Root.Children.Add(new Group(Ui.RowButton(new SettingRow("Temperature and fans", right), () =>
        {
            App.StartTab = 1;
            App.Window?.Navigate("pc");
        })));

        Loaded += (_, _) =>
        {
            AppState.Changed += Sync;
            Sync();
            Ui.StartScroll(Scroller);
        };
        Unloaded += (_, _) => AppState.Changed -= Sync;
        _ = new Ticker(this, Tick);
    }

    private static string Greeting() => DateTime.Now.Hour switch
    {
        < 5 => "Good evening",
        < 12 => "Good morning",
        < 18 => "Good afternoon",
        _ => "Good evening",
    };

    private static Button Tile(Canvas art, double artHeight, string name, string connection, double? battery, string page)
    {
        var sp = new StackPanel { HorizontalAlignment = HorizontalAlignment.Center };
        var stage = new Grid { Height = 88, Margin = new Thickness(0, 0, 0, 12) };
        var picture = Art.Fit(art, artHeight);
        picture.VerticalAlignment = VerticalAlignment.Center;
        stage.Children.Add(picture);
        sp.Children.Add(stage);

        var title = Ui.Text(name, 14, semibold: true);
        title.HorizontalAlignment = HorizontalAlignment.Center;
        sp.Children.Add(title);

        var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 4, 0, 0), Height = 18 };
        line.Children.Add(Ui.Text(connection, 12, Pal.Text2));
        if (battery is { } pct)
        {
            line.Children.Add(Ui.Text("·", 12, Pal.Text3));
            line.Children.Add(Ui.Battery(pct, 12));
        }
        sp.Children.Add(line);

        var b = new Button
        {
            Content = sp,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            Padding = new Thickness(16, 18, 16, 20),
            CornerRadius = new CornerRadius(10),
            Background = Pal.B(Pal.Card),
            BorderBrush = Pal.B(Pal.CardStroke),
        };
        b.Click += (_, _) => App.Window?.Navigate(page);
        return b;
    }

    private void Sync()
    {
        _sync = true;
        if (_sceneCount != AppState.Profiles.Count)
        {
            _sceneCount = AppState.Profiles.Count;
            _sceneHost.Children.Clear();
            _scenes = new Segmented(AppState.Profiles, AppState.Profiles.IndexOf(AppState.Profile), 84);
            _scenes.Changed += i => AppState.ApplyProfile(AppState.Profiles[i]);
            _sceneHost.Children.Add(_scenes);
            var add = new Button
            {
                Content = Ui.Icon("", 12),
                Width = 32,
                Height = 32,
                Padding = new Thickness(0),
                Background = new SolidColorBrush(Colors.Transparent),
                BorderThickness = new Thickness(0),
            };
            ToolTipService.SetToolTip(add, "New scene");
            add.Click += async (_, _) => { if (App.Window is { } w) await w.NewSceneAsync(); };
            _sceneHost.Children.Add(add);
        }
        _scenes?.Select(AppState.Profiles.IndexOf(AppState.Profile));
        _sceneRow.SetNote(AppState.Profile switch
        {
            "Gaming" => "Rainbow lights, fast fans",
            "Work" => "Soft white, quiet fans",
            "Movie" => "Dim glow, quiet fans",
            _ => "Your own lights and fan speeds",
        });
        _lights.IsOn = !AppState.LightsOff;
        _sync = false;
    }

    private void Tick(double t, double dt)
    {
        if (t < _nextHealth) return;
        _nextHealth = t + 1;
        _health.Text = $"Processor {Sensors.CpuTemp:0}°   Graphics {Sensors.GpuTemp:0}°   Fans {Math.Round(Sensors.CpuFanRpm / 10) * 10:#,0} rpm";
    }
}
