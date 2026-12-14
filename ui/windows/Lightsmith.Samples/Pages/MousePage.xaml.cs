// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.UI;

namespace Lightsmith.Samples.Pages;

/// <summary>Mouse: a picture with plain labels for the buttons, then grouped settings.</summary>
public sealed partial class MousePage : Page
{
    private static readonly string[][] ActionGroups =
    [
        ["Left click", "Right click", "Middle click", "Double click"],
        ["Back", "Forward"],
        ["Next pointer speed", "Pointer speed up", "Pointer speed down"],
        ["Volume up", "Volume down", "Mute sound", "Play or pause"],
        ["Copy", "Paste", "Undo"],
        ["Do nothing"],
    ];
    private static readonly string[] Defaults = ["Left click", "Right click", "Middle click", "Next pointer speed", "Forward", "Back"];
    private static readonly string[] ButtonNames = ["Left button", "Right button", "Wheel click", "Speed button", "Front side button", "Back side button"];
    private static readonly int[] ReportRates = [500, 1000, 4000, 8000];
    private static readonly (Fx fx, string name)[] Effects = [(Fx.Static, "One color"), (Fx.Breathing, "Breathing"), (Fx.Spectrum, "Color cycle"), (Fx.Off, "Off")];

    private readonly string[] _assign = [.. Defaults];
    private readonly TextBlock[] _values = new TextBlock[6];
    private readonly Brush?[] _partFill = new Brush?[6];
    private Shape[] _parts = [];
    private readonly SolidColorBrush _light = new(Rgb.Unlit);
    private readonly Slider _speed;
    private readonly TextBlock _speedValue;
    private readonly Group _advanced = new();
    private readonly FontIcon _advancedChevron = Ui.Icon("", 12, Pal.Text3);
    private readonly ComboBox _effect;
    private readonly ColorWell _color;
    private readonly Slider _brightness;
    private readonly SettingRow _brightnessRow;
    private bool _sync = true;

    public MousePage()
    {
        InitializeComponent();
        Root.Children.Add(Ui.Title("Mouse", null, out _));
        Root.Children.Add(BuildHero());
        Root.Children.Add(Ui.HeroCaption("SC900 Pro", AppState.MouseBattery, "Wireless"));

        // Pointer
        _speed = Ui.Slider(0, 2, 1, v =>
        {
            if (_sync) return;
            AppState.DpiIndex = (int)Math.Round(v);
            AppState.Notify();
        });
        _speed.TickFrequency = 1;
        _speed.TickPlacement = TickPlacement.Outside;
        _speed.SnapsTo = SliderSnapsTo.Ticks;
        var speedControl = Ui.WithValue(_speed, DpiText, out _speedValue);
        var advancedRow = Ui.RowButton(new SettingRow("Advanced", _advancedChevron), ToggleAdvanced);
        Root.Children.Add(Ui.Section("Pointer"));
        Root.Children.Add(new Group(
            new SettingRow("Pointer speed", speedControl, "The speed button on the mouse steps through these."),
            advancedRow));
        _advanced.Margin = new Thickness(0, 8, 0, 0);
        _advanced.Visibility = Visibility.Collapsed;
        Root.Children.Add(_advanced);

        // Scrolling
        Root.Children.Add(Ui.Section("Scrolling"));
        Root.Children.Add(new Group(
            new SettingRow("Scroll speed", Ui.Slider(1, 10, 4, _ => { })),
            new SettingRow("Smooth scrolling", Ui.Switch(true, _ => { }))));

        // Buttons
        var reset = new Button { Content = "Reset" };
        reset.Click += (_, _) =>
        {
            for (int i = 0; i < 6; i++) Assign(i, Defaults[i]);
        };
        Root.Children.Add(Ui.Section("Buttons"));
        Root.Children.Add(new Group(new SettingRow("Button actions", reset, "Click a label on the picture to change what a button does.")));

        // Lighting
        _effect = Ui.Combo(Effects.Select(e => e.name), 0, i =>
        {
            if (_sync) return;
            AppState.Mouse.Effect = Effects[i].fx;
            AppState.Notify();
        }, 140);
        _color = new ColorWell(() => AppState.Mouse.Primary, c =>
        {
            AppState.Mouse.Primary = c;
            if (!AppState.Mouse.UsesColor) AppState.Mouse.Effect = Fx.Static;
            AppState.Notify();
        });
        var lightControl = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
        lightControl.Children.Add(_color);
        lightControl.Children.Add(_effect);
        _brightness = Ui.Slider(0, 100, 100, v =>
        {
            if (_sync) return;
            AppState.Mouse.Brightness = v / 100;
        });
        _brightnessRow = new SettingRow("Brightness", _brightness);
        Root.Children.Add(Ui.Section("Lighting"));
        Root.Children.Add(new Group(new SettingRow("Light", lightControl), _brightnessRow));

        // Battery and power
        Root.Children.Add(Ui.Section("Battery"));
        Root.Children.Add(new Group(
            new SettingRow("Battery", Ui.Text($"{AppState.MouseBattery:0}%, about 62 hours left", 14, Pal.Text2)),
            new SettingRow("Sleep when idle", Ui.Combo(["After 1 minute", "After 5 minutes", "After 15 minutes", "Never"], 1, _ => { })),
            new SettingRow("Dim the light on low battery", Ui.Switch(true, _ => { }))));

        Loaded += (_, _) =>
        {
            AppState.Changed += Sync;
            Sync();
            if (App.StartTab > 0)
            {
                App.StartTab = 0;
                ToggleAdvanced();
            }
            Ui.StartScroll(Scroller);
        };
        Unloaded += (_, _) => AppState.Changed -= Sync;
        _ = new Ticker(this, (t, _) => _light.Color = Rgb.Led(AppState.Light(AppState.Mouse, 0, t)));
    }

    // ---------- Picture ----------

    private Viewbox BuildHero()
    {
        const double ox = 270, oy = 14;
        var stage = new Canvas { Width = 720, Height = 328 };
        var mouse = Art.Mouse(out _parts, _light);
        Canvas.SetLeft(mouse, ox);
        Canvas.SetTop(mouse, oy);
        stage.Children.Add(mouse);
        for (int i = 0; i < 6; i++) _partFill[i] = _parts[i].Fill;

        // Each label sits level with its part, joined by one straight hairline.
        (int index, bool left, double x, double y)[] spots =
        [
            (0, true, 52, 38),
            (4, true, 15, 138),
            (5, true, 15, 182),
            (1, false, 128, 38),
            (2, false, 90, 78),
            (3, false, 90, 123),
        ];
        var line = Pal.B(Pal.Text3);
        foreach (var (index, left, x, y) in spots)
        {
            double tx = ox + x, ty = oy + y;
            double edge = left ? 214 : 506;
            stage.Children.Add(new Line { X1 = edge, Y1 = ty, X2 = tx, Y2 = ty, Stroke = line, StrokeThickness = 1, IsHitTestVisible = false });
            var dot = new Ellipse { Width = 5, Height = 5, Fill = Pal.B(Pal.Text2), IsHitTestVisible = false };
            Canvas.SetLeft(dot, tx - 2.5);
            Canvas.SetTop(dot, ty - 2.5);
            stage.Children.Add(dot);

            var align = left ? HorizontalAlignment.Right : HorizontalAlignment.Left;
            var name = Ui.Text(ButtonNames[index], 12, Pal.Text2);
            name.HorizontalAlignment = align;
            _values[index] = Ui.Text(_assign[index], 14);
            _values[index].HorizontalAlignment = align;
            var text = new StackPanel { Spacing = 0 };
            text.Children.Add(name);
            text.Children.Add(_values[index]);

            var b = new Button
            {
                Content = text,
                Width = 196,
                Height = 42,
                Padding = new Thickness(8, 0, 8, 1),
                HorizontalContentAlignment = align,
                Background = new SolidColorBrush(Colors.Transparent),
                BorderThickness = new Thickness(0),
                CornerRadius = new CornerRadius(6),
            };
            int captured = index;
            b.Click += (_, _) => ShowMenu(captured, b);
            b.PointerEntered += (_, _) => Highlight(captured, true);
            b.PointerExited += (_, _) => Highlight(captured, false);
            ToolTipService.SetToolTip(b, "Change what this button does");
            Canvas.SetLeft(b, left ? edge - 4 - 196 : edge + 4);
            Canvas.SetTop(b, ty - 21);
            stage.Children.Add(b);

            _parts[index].PointerEntered += (_, _) => Highlight(captured, true);
            _parts[index].PointerExited += (_, _) => Highlight(captured, false);
            _parts[index].Tapped += (_, _) => ShowMenu(captured, b);
        }
        return new Viewbox { Child = stage, Stretch = Stretch.Uniform, StretchDirection = StretchDirection.DownOnly, MaxWidth = 720 };
    }

    private void Highlight(int index, bool on) =>
        _parts[index].Fill = on ? Pal.B(Pal.Accent, 0x55) : _partFill[index];

    private void ShowMenu(int index, FrameworkElement anchor)
    {
        var menu = new MenuFlyout { Placement = FlyoutPlacementMode.Bottom };
        for (int g = 0; g < ActionGroups.Length; g++)
        {
            if (g > 0) menu.Items.Add(new MenuFlyoutSeparator());
            foreach (var action in ActionGroups[g])
            {
                var item = new RadioMenuFlyoutItem { Text = action, GroupName = "action", IsChecked = _assign[index] == action };
                item.Click += (_, _) => Assign(index, action);
                menu.Items.Add(item);
            }
        }
        menu.ShowAt(anchor);
    }

    private void Assign(int index, string action)
    {
        _assign[index] = action;
        _values[index].Text = action;
    }

    // ---------- Pointer speed ----------

    private void ToggleAdvanced()
    {
        bool open = _advanced.Visibility != Visibility.Visible;
        _advanced.Visibility = open ? Visibility.Visible : Visibility.Collapsed;
        _advancedChevron.Glyph = open ? "" : "";
        if (open) BuildAdvanced();
    }

    private void BuildAdvanced()
    {
        _advanced.Clear();
        var stages = AppState.DpiStages;
        for (int i = 0; i < stages.Count; i++)
        {
            int index = i;
            var box = new NumberBox
            {
                Value = stages[i],
                Minimum = 100,
                Maximum = 26000,
                SmallChange = 100,
                LargeChange = 400,
                SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Compact,
                Width = 120,
            };
            box.ValueChanged += (_, e) =>
            {
                if (double.IsNaN(e.NewValue)) { box.Value = stages[index]; return; }
                stages[index] = (int)Math.Round(e.NewValue / 50) * 50;
                Sync();
            };
            var right = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            right.Children.Add(Ui.Text("DPI", 13, Pal.Text2));
            right.Children.Add(box);
            if (stages.Count > 2)
            {
                var remove = new Button
                {
                    Content = Ui.Icon("", 10, Pal.Text2),
                    Width = 32,
                    Height = 32,
                    Padding = new Thickness(0),
                    Background = new SolidColorBrush(Colors.Transparent),
                    BorderThickness = new Thickness(0),
                };
                ToolTipService.SetToolTip(remove, "Remove this speed");
                remove.Click += (_, _) =>
                {
                    stages.RemoveAt(index);
                    AppState.DpiIndex = Math.Min(AppState.DpiIndex, stages.Count - 1);
                    BuildAdvanced();
                    Sync();
                };
                right.Children.Add(remove);
            }
            _advanced.Add(new SettingRow($"Speed {i + 1}", right));
        }
        if (stages.Count < 5)
        {
            var add = new Button { Content = "Add" };
            add.Click += (_, _) =>
            {
                stages.Add(Math.Min(26000, stages[^1] * 2));
                BuildAdvanced();
                Sync();
            };
            _advanced.Add(new SettingRow("Add a speed", add, "Up to five."));
        }
        _advanced.Add(new SettingRow("Report rate", Ui.Combo(ReportRates.Select(r => $"{r:#,0} times a second"), Array.IndexOf(ReportRates, AppState.PollingHz), i => AppState.PollingHz = ReportRates[i]),
            "Higher feels smoother and uses more battery."));
    }

    // ---------- Sync ----------

    private static string DpiText(double stage) =>
        $"{AppState.DpiStages[Math.Clamp((int)Math.Round(stage), 0, AppState.DpiStages.Count - 1)]:#,0} DPI";

    private void Sync()
    {
        _sync = true;
        _speed.Maximum = AppState.DpiStages.Count - 1;
        _speed.Value = AppState.DpiIndex;
        _speedValue.Text = DpiText(AppState.DpiIndex);
        var fx = AppState.Mouse;
        int e = Array.FindIndex(Effects, x => x.fx == fx.Effect);
        _effect.SelectedIndex = e < 0 ? 0 : e;
        _color.Refresh();
        _color.Visibility = fx.UsesColor ? Visibility.Visible : Visibility.Collapsed;
        _brightness.Value = fx.Brightness * 100;
        _brightnessRow.Visibility = fx.Effect == Fx.Off ? Visibility.Collapsed : Visibility.Visible;
        _sync = false;
    }
}
