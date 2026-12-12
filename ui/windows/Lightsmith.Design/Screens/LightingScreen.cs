// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.UI;

namespace Lightsmith.Design.Screens;

/// <summary>Lighting: every lit device drawn together and animated live, an effect gallery, and per-device overrides.</summary>
public sealed class LightingScreen : Screen
{
    private readonly ArtBoard _tower = Art.Tower(lit: true);
    private readonly ArtBoard _card = Art.GraphicsCard(lit: true, rpm: () => State.GpuFanRpm);
    private readonly ArtBoard _keys = Art.Keyboard(lit: true);
    private readonly StackPanel _content = new();
    private readonly List<LedStrip> _previews = [];
    private readonly ToggleSwitch _syncSwitch;
    private bool _building;

    public LightingScreen() : base("Lighting", "One look for everything, or a different one for each device.")
    {
        _syncSwitch = Ui.Toggle(State.Sync, on =>
        {
            if (_building) return;
            State.Sync = on;
            State.CurrentScene = null;
            Build();
        }, "Sync all devices");
        HeaderRight(Ui.H(12, Ui.T("Sync all devices", 14, Pal.Text2), _syncSwitch));

        Add(BuildSetup().Mar(0, 20, 0, 0));
        Add(_content);
        Build();
        Frame((t, dt) =>
        {
            _tower.Paint(t, dt);
            _card.Paint(t, dt);
            _keys.Paint(t, dt);
            foreach (var p in _previews) p.Paint(t);
        });
    }

    /// <summary>"Your setup": the PC, the graphics card and the keyboard, lit the way they are right now.</summary>
    private Border BuildSetup()
    {
        var stage = new Canvas { Width = 660, Height = 300 };
        void Place(FrameworkElement el, double x, double y)
        {
            Canvas.SetLeft(el, x);
            Canvas.SetTop(el, y);
            stage.Children.Add(el);
        }
        void Caption(string text, double centre, double y)
        {
            var t = Ui.T(text, 12, Pal.Text2);
            t.Width = 200;
            t.TextAlignment = TextAlignment.Center;
            Place(t, centre - 100, y);
        }

        // A hairline "desk" keeps the three drawings in one scene.
        Place(new Line { X1 = 0, X2 = 620, Y1 = 0, Y2 = 0, Stroke = Ui.B(Pal.Divider), StrokeThickness = 1 }, 20, 268.5);
        Place(_tower, 30, 6);
        Caption("This PC", 130, 276);
        Place(_card, 340, 6);
        Caption("Graphics card", 460, 128);
        Place(_keys, 310, 152);
        Caption("Keyboard", 460, 276);

        var box = new Viewbox { Child = stage, Stretch = Stretch.Uniform, StretchDirection = StretchDirection.DownOnly, MaxWidth = 660 };
        return Ui.Card(box, 16);
    }

    private void Build()
    {
        _building = true;
        _syncSwitch.IsOn = State.Sync;
        _building = false;
        _content.Children.Clear();
        _previews.Clear();

        // ---- Effect gallery ----
        _content.Children.Add(Ui.Section("Style", State.Sync
            ? "Pick a look. Every device shows it together."
            : "Sync is off, so each device uses its own style below. Picking a style here turns sync back on."));
        var gallery = new AutoGrid { MinItemWidth = 88, MaxColumns = 7, ColumnSpacing = 8, RowSpacing = 8 };
        for (int i = 0; i < State.FxNames.Length; i++) gallery.Children.Add(EffectTile((Fx)i));
        _content.Children.Add(gallery);

        // ---- Colour, brightness, speed ----
        var fx = State.Shared.Fx;
        var colour = new StackPanel();
        if (Light.UsesColour(fx))
        {
            var first = new SwatchPicker(State.Shared.Color);
            first.Picked += c => { State.Shared.Color = c; State.LightsOn = true; State.CurrentScene = null; };
            colour.Children.Add(Ui.Label(fx == Fx.Gradient ? "Starts as" : "Colour").Mar(0, 0, 0, 6));
            colour.Children.Add(first);
            if (fx == Fx.Gradient)
            {
                var second = new SwatchPicker(State.Shared.Color2);
                second.Picked += c => { State.Shared.Color2 = c; State.LightsOn = true; State.CurrentScene = null; };
                colour.Children.Add(Ui.Label("Blends into").Mar(0, 16, 0, 6));
                colour.Children.Add(second);
            }
        }
        else
        {
            colour.Children.Add(Ui.Label("Colour"));
            colour.Children.Add(Ui.T(fx switch
            {
                Fx.Cycle => "Colour cycle moves through every colour by itself.",
                Fx.Temperature => "The colour follows how warm your PC is: blue when cool, red when hot.",
                _ => "The lights are off.",
            }, 13, Pal.Text2, wrap: true).Mar(0, 6, 0, 0));
        }
        var speed = Ui.SlideWithValue(5, 100, State.Speed, v => $"{v:0}%", v => State.Speed = v, 128);
        ((Slider)speed.Children[1]).IsEnabled = Light.Moves(fx);
        speed.Opacity = Light.Moves(fx) ? 1 : 0.4;
        var sliders = Ui.Rows(
            new RowView("Brightness", null, Ui.SlideWithValue(5, 100, State.Brightness, v => $"{v:0}%", v => { State.Brightness = v; State.LightsOn = true; State.CurrentScene = null; }, 128)),
            new RowView("Speed", "For styles that move.", speed));
        sliders.VerticalAlignment = VerticalAlignment.Top;
        _content.Children.Add(new Split(Ui.Card(colour), sliders, 1.1, 1, 640).Mar(0, 12, 0, 0));

        // ---- Devices ----
        _content.Children.Add(Ui.Section("Devices", State.Sync
            ? "All synced. Turn off \"Sync all devices\" above to give a device its own look."
            : "Each device has its own style and colour."));
        var rows = new List<FrameworkElement>();
        foreach (var zone in State.Zones) rows.Add(ZoneRow(zone));
        _content.Children.Add(Ui.Rows([.. rows]));
    }

    private Border EffectTile(Fx fx)
    {
        bool on = State.Sync && State.Shared.Fx == fx && (State.LightsOn || fx == Fx.Off);
        var sample = new LightSettings { Fx = fx, Color = State.Shared.Color, Color2 = State.Shared.Color2 };
        var strip = new LedStrip(() => 9, (pos, t) => Light.Sample(sample, pos, t, State.CpuTemp, 100, 45), 10);
        _previews.Add(strip);
        var name = Ui.T(State.FxNames[(int)fx], 12, on ? Pal.Text : Pal.Text2, semi: on).Center();
        var tile = new Border
        {
            Child = Ui.V(8, Ui.Well(strip, 5), name),
            Padding = new Thickness(on ? 7 : 8, on ? 7 : 8, on ? 7 : 8, on ? 8 : 9),
            CornerRadius = new CornerRadius(8),
            BorderThickness = new Thickness(on ? 2 : 1),
            BorderBrush = Ui.B(on ? Pal.Accent : Pal.CardStroke),
        };
        tile.Named($"Style {State.FxNames[(int)fx]}");
        ToolTipService.SetToolTip(tile, State.FxHelp[(int)fx]);
        Ui.Clickable(tile, () =>
        {
            State.Shared.Fx = fx;
            State.Sync = true;
            State.LightsOn = fx != Fx.Off;
            State.CurrentScene = null;
            Build();
        }, () => Pal.Card, () => Pal.Mix(Pal.Card, Pal.Text, 0.04));
        return tile;
    }

    private FrameworkElement ZoneRow(Zone zone)
    {
        var preview = new LedStrip(() => 12, (pos, t) => Light.At(zone, pos, t), 10);
        _previews.Add(preview);
        var well = Ui.Well(preview, 5);
        well.Width = 130;

        var text = Ui.V(1, Ui.T(zone.Name), Ui.T(zone.Detail, 12, Pal.Text2));
        text.VerticalAlignment = VerticalAlignment.Center;
        var toggle = Ui.Toggle(zone.On, v => zone.On = v, $"{zone.Name} lights on");
        toggle.Margin = new Thickness(0, 0, -4, 0);

        FrameworkElement right;
        if (State.Sync)
        {
            right = Ui.H(8, Ui.Icon("", 14, Pal.Text3), Ui.T("Synced", 13, Pal.Text2));
        }
        else
        {
            var dot = new Ellipse { Width = 18, Height = 18, Fill = Ui.B(zone.Own.Color), Stroke = Ui.B(Pal.LedStroke), StrokeThickness = 1 };
            var picker = new SwatchPicker(zone.Own.Color, 28);
            picker.Picked += c =>
            {
                zone.Own.Color = c;
                dot.Fill = Ui.B(c);
                if (!Light.UsesColour(zone.Own.Fx)) zone.Own.Fx = Fx.Solid;
            };
            var colour = new Button { Content = dot, Padding = new Thickness(6), Flyout = new Flyout { Content = picker }, VerticalAlignment = VerticalAlignment.Center };
            colour.Named($"{zone.Name} colour");
            ToolTipService.SetToolTip(colour, "Colour for this device");
            var style = Ui.Combo(State.FxNames, (int)zone.Own.Fx, i => zone.Own.Fx = (Fx)i, 150);
            style.Named($"{zone.Name} style");
            right = Ui.H(8, style, colour);
        }
        right.HorizontalAlignment = HorizontalAlignment.Right;
        var g = Ui.G("A,*,A,200", 16, toggle, text, well, right);
        g.Padding = new Thickness(20, 10, 20, 10);
        g.MinHeight = 60;
        return g;
    }
}
