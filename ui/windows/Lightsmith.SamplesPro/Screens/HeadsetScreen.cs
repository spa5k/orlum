// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Shapes;

namespace Lightsmith.SamplesPro.Screens;

/// <summary>Headset and microphone: battery, equalizer, hearing your own voice, power, and mic level.</summary>
public sealed class HeadsetScreen : Screen
{
    private static readonly string[] Bands = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

    private readonly Slider[] _eq = new Slider[10];
    private readonly Segmented _presets;
    private readonly Border _levelFill;
    private readonly TextBlock _levelText = Ui.T("", 13, Pal.Text2);
    private readonly Random _random = new(7);
    private bool _settingEq;
    private double _level, _target;
    private int _hold;
    private const double MeterWidth = 220;

    public HeadsetScreen() : base("Headset & microphone", "Two devices for listening and talking.")
    {
        // ================= Headset =================
        var battery = Ui.V(2, Ui.Battery(State.HeadsetBattery, 14).Right(), Ui.T("About 190 hours left", 12, Pal.Text2).Right());
        battery.VerticalAlignment = VerticalAlignment.Center;
        Add(DeviceBanner(HeadsetDrawing(), "Headset", "HyperX Cloud Alpha Wireless", "Connected · Wireless", battery).Mar(0, 24, 0, 0));

        // ---- Equalizer ----
        _presets = new Segmented(State.EqPresetNames, State.EqPreset);
        _presets.Changed += i =>
        {
            State.EqPreset = i;
            if (i >= State.EqPresets.Length) return;
            _settingEq = true;
            for (int b = 0; b < 10; b++)
            {
                State.Eq[b] = State.EqPresets[i][b];
                _eq[b].Value = State.Eq[b];
            }
            _settingEq = false;
        };

        var sliders = new Grid { Margin = new Thickness(0, 16, 0, 0) };
        for (int b = 0; b < 10; b++)
        {
            sliders.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            int band = b;
            var s = new Slider
            {
                Orientation = Orientation.Vertical, Minimum = -6, Maximum = 6, StepFrequency = 1, Value = State.Eq[b], Height = 116,
                HorizontalAlignment = HorizontalAlignment.Center, IsThumbToolTipEnabled = false,
            };
            s.ValueChanged += (_, e) =>
            {
                State.Eq[band] = e.NewValue;
                if (_settingEq) return;
                State.EqPreset = 4;
                _presets.Select(4);
            };
            _eq[b] = s;
            var label = Ui.T(Bands[b], 11, Pal.Text3);
            label.HorizontalAlignment = HorizontalAlignment.Center;
            sliders.Children.Add(Ui.V(4, s, label).At(b));
        }
        // Plain words under the technical numbers.
        var ranges = Ui.G("3*,4*,3*", 0, Range("Bass"), Range("Voices"), Range("Treble"));
        ranges.Margin = new Thickness(0, 8, 0, 0);

        var eqHead = Ui.G("*,A", 16,
            Ui.V(2, Ui.T("Equalizer"), Ui.T("Shape how your headset sounds. Drag a slider up for more, down for less.", 12, Pal.Text2, wrap: true)),
            _presets);
        var eq = Ui.V(0, eqHead, sliders, ranges);
        eq.Margin = new Thickness(20, 16, 20, 16);

        // ---- Voice and power ----
        var voiceLevel = Ui.SlideWithValue(0, 100, State.HearMyVoiceLevel, v => $"{v:0}%", v => State.HearMyVoiceLevel = v, 180);
        voiceLevel.Opacity = State.HearMyVoice ? 1 : 0.4;
        var hear = Ui.H(16, voiceLevel, Ui.Toggle(State.HearMyVoice, v =>
        {
            State.HearMyVoice = v;
            voiceLevel.Opacity = v ? 1 : 0.4;
            ((Slider)voiceLevel.Children[1]).IsEnabled = v;
        }));
        ((Slider)voiceLevel.Children[1]).IsEnabled = State.HearMyVoice;

        Add(Ui.Rows(
            eq,
            new RowView("Hear my voice", "Plays your own voice softly in the headset, so you don't end up shouting.", hear, ""),
            new RowView("Headset microphone", "How loud you sound to other people.",
                Ui.H(16,
                    Ui.SlideWithValue(0, 100, State.HeadsetMicVolume, v => $"{v:0}%", v => State.HeadsetMicVolume = v, 180),
                    MuteButton(State.HeadsetMicMuted, v => State.HeadsetMicMuted = v)), ""),
            new RowView("Turn off when not used", "Saves battery when you put the headset down.",
                Ui.Combo(["After 10 minutes", "After 20 minutes", "After 30 minutes", "Never"], State.AutoOffIndex, i => State.AutoOffIndex = i, 200), "")
        ).Mar(0, 12, 0, 0));

        // ================= Microphone =================
        Add(DeviceBanner(MicDrawing(), "Microphone", "Razer Seiren V3 Mini", "Connected · USB", null).Mar(0, 32, 0, 0));

        var meter = Ui.Bar(0, MeterWidth, Pal.Accent, 6);
        _levelFill = meter.Fill;
        _levelText.Width = 76;
        _levelText.TextAlignment = TextAlignment.Right;
        Add(Ui.Rows(
            new RowView("Microphone volume", "How loud you sound to other people.",
                Ui.SlideWithValue(0, 100, State.MicVolume, v => $"{v:0}%", v => State.MicVolume = v, 220), ""),
            new RowView("Level right now", "Say something. The bar should move without filling up.", Ui.H(12, _levelText, meter.Root), ""),
            new RowView("Mute microphone", "Nobody can hear you while this is on.", Ui.Toggle(State.MicMuted, v => State.MicMuted = v), ""),
            new RowView("Hear this microphone in my headphones", "Useful for checking how you sound.", Ui.Toggle(State.MicMonitor, v => State.MicMonitor = v), "")
        ).Mar(0, 12, 0, 0));

        Every(50, Meter);
    }

    private static TextBlock Range(string text)
    {
        var t = Ui.T(text, 12, Pal.Text2);
        t.HorizontalAlignment = HorizontalAlignment.Center;
        return t;
    }

    private static FrameworkElement MuteButton(bool muted, Action<bool> changed)
    {
        var b = new ToggleButton { IsChecked = muted, Content = muted ? "Muted" : "Mute", MinWidth = 72 };
        b.Click += (_, _) =>
        {
            bool on = b.IsChecked == true;
            b.Content = on ? "Muted" : "Mute";
            changed(on);
        };
        return b;
    }

    /// <summary>Made-up voice activity so the level meter has something to show.</summary>
    private void Meter()
    {
        if (--_hold <= 0)
        {
            bool pause = _random.NextDouble() < 0.25;
            _target = pause ? 0.04 : 0.3 + _random.NextDouble() * 0.6;
            _hold = _random.Next(3, 9);
        }
        double target = State.MicMuted ? 0 : _target * (0.25 + State.MicVolume / 100 * 0.95);
        _level += (target - _level) * (target > _level ? 0.5 : 0.18);
        double shown = Math.Clamp(_level, 0, 1);
        _levelFill.Width = shown * MeterWidth;
        _levelFill.Background = Ui.B(shown > 0.92 ? Pal.Bad : Pal.Accent);
        _levelText.Text = State.MicMuted ? "Muted" : State.MicVolume < 25 ? "Too quiet" : State.MicVolume > 92 ? "Too loud" : "Good";
    }

    private StackPanel ConnectedLine(string how) => Connected(how);

    private Border DeviceBanner(FrameworkElement drawing, string kind, string model, string link, FrameworkElement? right)
    {
        var name = Ui.T(kind, 20, semi: true);
        name.FontFamily = Ui.Display;
        var text = Ui.V(2, name, Ui.T(model, 13, Pal.Text2), ConnectedLine(link).Mar(0, 6, 0, 0));
        text.VerticalAlignment = VerticalAlignment.Center;
        var art = new Viewbox { Child = drawing, Width = 72, Height = 72 };
        var g = Ui.G("A,*,A", 20, art, text);
        if (right != null) g.Children.Add(right.At(2));
        return Ui.Card(g, 20);
    }

    private static Canvas HeadsetDrawing()
    {
        var c = new Canvas { Width = 120, Height = 120 };
        c.Children.Add(Ui.Shape("M22,70 C22,10 98,10 98,70 L89,70 C89,22 31,22 31,70 Z", Pal.IllPart, Pal.IllStroke));
        c.Children.Add(Ui.Rect(12, 60, 24, 44, 10, Pal.Ill, Pal.IllStroke));
        c.Children.Add(Ui.Rect(84, 60, 24, 44, 10, Pal.Ill, Pal.IllStroke));
        c.Children.Add(Ui.Shape("M24,104 C24,116 44,116 54,112", null, Pal.IllStroke, 2));
        c.Children.Add(Ui.Rect(52, 107, 14, 9, 4.5, Pal.IllPart, Pal.IllStroke));
        return c;
    }

    private static Canvas MicDrawing()
    {
        var c = new Canvas { Width = 120, Height = 120 };
        var baseShape = new Ellipse { Width = 56, Height = 14, Fill = Ui.B(Pal.IllPart), Stroke = Ui.B(Pal.IllStroke), StrokeThickness = 1.5 };
        Canvas.SetLeft(baseShape, 32);
        Canvas.SetTop(baseShape, 98);
        c.Children.Add(baseShape);
        c.Children.Add(Ui.Rect(56, 76, 8, 28, 2, Pal.IllPart, Pal.IllStroke));
        c.Children.Add(Ui.Rect(42, 10, 36, 70, 18, Pal.Ill, Pal.IllStroke));
        c.Children.Add(Ui.Shape("M50,28 L70,28 M50,36 L70,36 M50,44 L70,44", null, Pal.IllStroke, 1.5));
        var light = new Ellipse { Width = 6, Height = 6, Fill = Ui.B(Pal.IllStroke) };
        Canvas.SetLeft(light, 57);
        Canvas.SetTop(light, 60);
        c.Children.Add(light);
        return c;
    }
}
