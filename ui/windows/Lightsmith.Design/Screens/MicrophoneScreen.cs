// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;

namespace Lightsmith.Design.Screens;

/// <summary>Microphone: a big live level meter, volume and mute, and a three-second "test my mic".</summary>
public sealed class MicrophoneScreen : Screen
{
    private const int Segments = 48, Bars = 96;
    private const double TestSeconds = 3;

    private readonly SolidColorBrush _statusLight = new();
    private readonly TextBlock _statusText = Ui.T("", 13, Pal.Text2);
    private readonly Ellipse _statusDot = Ui.Dot(Pal.Good);

    private readonly SolidColorBrush[] _segs = new SolidColorBrush[Segments];
    private readonly Canvas _meter = new() { Height = 28 };
    private readonly Rectangle _peak = new() { Width = 3, Height = 28, RadiusX = 1.5, RadiusY = 1.5 };
    private readonly TextBlock _verdict = Ui.Big("", 20);
    private readonly TextBlock _advice = Ui.T("", 12, Pal.Text2, wrap: true);

    private readonly Canvas _wave = new() { Height = 72 };
    private readonly Rectangle[] _bars = new Rectangle[Bars];
    private readonly double[] _recorded = new double[Bars];
    private readonly Rectangle _playhead = new() { Width = 2, Height = 72, RadiusX = 1, RadiusY = 1, Visibility = Visibility.Collapsed };
    private readonly Button _testButton = new() { MinWidth = 132 };
    private readonly TextBlock _testTitle = Ui.T("", 14, semi: true);
    private readonly TextBlock _testText = Ui.T("", 12, Pal.Text2, wrap: true);
    private readonly Ellipse _recDot = Ui.Dot(Pal.Bad, 10);

    private readonly Random _random = new(7);
    private double _level, _target, _hold, _peakLevel, _peakHold;
    private int _phase;            // 0 idle, 1 recording, 2 playing, 3 done
    private double _phaseTime, _recordedPeak;

    public MicrophoneScreen() : base("Microphone", null)
    {
        var status = Ui.H(8, _statusDot, _statusText);
        Add(Hero(Art.Fit(Art.Microphone(_statusLight), 168), "Razer Seiren V3 Mini", Ui.Connected("Connected · USB"), status));

        // ---- Level meter ----
        for (int i = 0; i < Segments; i++)
        {
            _segs[i] = new SolidColorBrush(Pal.Inset);
            _meter.Children.Add(new Rectangle { Height = 28, RadiusX = 2, RadiusY = 2, Fill = _segs[i] });
        }
        _peak.Fill = Ui.B(Pal.Text);
        _meter.Children.Add(_peak);
        _meter.SizeChanged += (_, _) => LayoutMeter();

        var scale = Ui.G("25*,60*,15*", 0, ZoneLabel("Too quiet"), ZoneLabel("Good"), ZoneLabel("Too loud"));
        var head = Ui.G("*,A", 16, Ui.V(2, Ui.T("Level right now", 14, semi: true), _advice), _verdict);
        Add(Ui.Card(Ui.V(12, head, _meter, scale), 20).Mar(0, 20, 0, 0));

        // ---- Settings ----
        Add(Ui.Section("Sound"));
        Add(Ui.Rows(
            new RowView("Microphone volume", "How loud you sound to other people.",
                Ui.SlideWithValue(0, 100, State.MicVolume, v => $"{v:0}%", v => State.MicVolume = v, 220), ""),
            new RowView("Mute microphone", "Nobody can hear you while this is on. The light on the microphone turns red.",
                Ui.Toggle(State.MicMuted, v => State.MicMuted = v), ""),
            new RowView("Hear myself", "Plays this microphone in your headphones, useful for checking how you sound.",
                Ui.Toggle(State.MicMonitor, v => State.MicMonitor = v), ""),
            new RowView("Noise reduction", "Filters out keyboard clicks and fan hum.",
                Ui.Combo(["Off", "Light", "Strong"], State.MicNoise, i => State.MicNoise = i, 160), "")));

        // ---- Test my mic ----
        Add(Ui.Section("Test my mic", "Record three seconds and hear how you sound to others."));
        for (int i = 0; i < Bars; i++)
        {
            _bars[i] = new Rectangle { RadiusX = 1.5, RadiusY = 1.5, Fill = Ui.B(Pal.Inset) };
            _wave.Children.Add(_bars[i]);
        }
        _playhead.Fill = Ui.B(Pal.Text);
        _wave.Children.Add(_playhead);
        _wave.SizeChanged += (_, _) => LayoutWave();
        _testButton.Click += (_, _) => StartTest();
        _testButton.Named("Test my mic");
        var testHead = Ui.G("*,A", 12, Ui.V(2, Ui.H(8, _recDot, _testTitle), _testText), _testButton);
        Add(Ui.Card(Ui.V(16, testHead, Ui.Well(_wave, 12)), 20));
        ShowPhase(0);

        Frame(Tick);
    }

    private static TextBlock ZoneLabel(string text) => Ui.T(text, 12, Pal.Text3).Center();

    private void LayoutMeter()
    {
        double w = _meter.ActualWidth;
        if (w <= 0) return;
        double pitch = w / Segments;
        for (int i = 0; i < Segments; i++)
        {
            var r = (Rectangle)_meter.Children[i];
            r.Width = Math.Max(2, pitch - 3);
            Canvas.SetLeft(r, i * pitch);
        }
    }

    private void LayoutWave()
    {
        double w = _wave.ActualWidth;
        if (w <= 0) return;
        double pitch = w / Bars;
        for (int i = 0; i < Bars; i++)
        {
            _bars[i].Width = Math.Max(1.5, pitch - 2);
            Canvas.SetLeft(_bars[i], i * pitch);
            SetBar(i, _recorded[i]);
        }
    }

    private void SetBar(int i, double level)
    {
        double h = Math.Max(3, level * 68);
        _bars[i].Height = h;
        Canvas.SetTop(_bars[i], (72 - h) / 2);
    }

    // ---- Test flow ----------------------------------------------------------------------------

    private void StartTest()
    {
        if (_phase is 1 or 2) return;
        Array.Clear(_recorded);
        _recordedPeak = 0;
        for (int i = 0; i < Bars; i++) SetBar(i, 0);
        ShowPhase(1);
    }

    private void ShowPhase(int phase)
    {
        _phase = phase;
        _phaseTime = 0;
        _recDot.Visibility = phase == 1 ? Visibility.Visible : Visibility.Collapsed;
        _playhead.Visibility = phase == 2 ? Visibility.Visible : Visibility.Collapsed;
        _testButton.IsEnabled = phase is 0 or 3;
        _testButton.Content = phase switch { 1 => "Recording…", 2 => "Playing…", 3 => "Test again", _ => "Test my mic" };
        switch (phase)
        {
            case 0:
                _testTitle.Text = "Ready when you are";
                _testText.Text = "Press the button and say a few words.";
                break;
            case 1:
                _testTitle.Text = "Recording · 3";
                _testText.Text = "Say something, like \"testing, one, two, three\".";
                break;
            case 2:
                _testTitle.Text = "Playing it back";
                _testText.Text = "This is how you sound to other people.";
                break;
            default:
                bool muted = _recordedPeak < 0.06, quiet = _recordedPeak < 0.3, loud = _recordedPeak > 0.92;
                _testTitle.Text = muted ? "We couldn't hear you" : quiet ? "A little quiet" : loud ? "A little loud" : "You sound good";
                _testText.Text = muted ? "The microphone is muted or the volume is at zero. Unmute it and try again."
                    : quiet ? "Turn the microphone volume up a little, or move closer."
                    : loud ? "Turn the microphone volume down a little so your voice doesn't crackle."
                    : "Your voice was clear and not too loud.";
                break;
        }
        var colour = phase == 3 ? Pal.Accent : Pal.WellOff;
        for (int i = 0; i < Bars; i++) _bars[i].Fill = Ui.B(_recorded[i] > 0 ? colour : Pal.WellOff);
    }

    // ---- Every frame --------------------------------------------------------------------------

    private void Tick(double t, double dt)
    {
        // Made-up voice activity so the meter has something to show.
        _hold -= dt;
        if (_hold <= 0)
        {
            bool pause = _random.NextDouble() < 0.22;
            _target = pause ? 0.05 : 0.35 + _random.NextDouble() * 0.55;
            _hold = 0.12 + _random.NextDouble() * 0.3;
        }
        double gain = 0.2 + State.MicVolume / 100 * 1.0;
        double target = State.MicMuted ? 0 : Math.Clamp(_target * gain, 0, 1);
        _level += (target - _level) * Math.Min(1, dt * (target > _level ? 16 : 6));
        double shown = Math.Clamp(_level, 0, 1);

        _peakHold -= dt;
        if (shown >= _peakLevel) { _peakLevel = shown; _peakHold = 0.9; }
        else if (_peakHold <= 0) _peakLevel = Math.Max(shown, _peakLevel - dt * 0.5);

        int lit = (int)Math.Round(shown * Segments);
        for (int i = 0; i < Segments; i++)
        {
            double pos = (i + 0.5) / Segments;
            var on = pos > 0.85 ? Pal.Bad : pos < 0.25 ? Pal.Mix(Pal.Accent, Pal.Text3, 0.4) : Pal.Accent;
            var c = i < lit ? on : Pal.Inset;
            if (_segs[i].Color != c) _segs[i].Color = c;
        }
        double mw = _meter.ActualWidth;
        Canvas.SetLeft(_peak, Math.Clamp(_peakLevel * mw - 1.5, 0, Math.Max(0, mw - 3)));
        _peak.Opacity = State.MicMuted ? 0 : 0.7;

        string verdict = State.MicMuted ? "Muted" : State.MicVolume < 25 ? "Too quiet" : State.MicVolume > 92 ? "Too loud" : "Good";
        if (_verdict.Text != verdict)
        {
            _verdict.Text = verdict;
            _verdict.Foreground = Ui.B(verdict == "Good" ? Pal.Good : verdict == "Muted" ? Pal.Text2 : Pal.Warn);
            _advice.Text = verdict switch
            {
                "Muted" => "Nobody can hear you right now.",
                "Too quiet" => "Turn the volume up so people can hear you.",
                "Too loud" => "Turn the volume down a little to avoid crackling.",
                _ => "Say something. The bar should move without filling up.",
            };
            _statusText.Text = State.MicMuted ? "Muted" : "Ready";
            _statusDot.Fill = Ui.B(State.MicMuted ? Pal.Bad : Pal.Good);
        }
        // The microphone's own status light: green when live, red when muted.
        var light = State.MicMuted ? Pal.Bad : Pal.Mix(Pal.Good, Pal.ArtDetail, 0.25 - 0.25 * shown);
        if (_statusLight.Color != light) _statusLight.Color = light;

        // The test: record for three seconds, then play it back.
        if (_phase == 1)
        {
            int before = (int)(_phaseTime / TestSeconds * Bars);
            _phaseTime += dt;
            int after = Math.Min(Bars, (int)(_phaseTime / TestSeconds * Bars));
            for (int i = before; i < after; i++)
            {
                _recorded[i] = Math.Max(0.02, shown * (0.75 + 0.5 * _random.NextDouble()));
                _recordedPeak = Math.Max(_recordedPeak, shown);
                SetBar(i, Math.Min(1, _recorded[i]));
                _bars[i].Fill = Ui.B(Pal.Mix(Pal.WellOff, Pal.Bad, 0.75));
            }
            _testTitle.Text = $"Recording · {Math.Max(1, (int)Math.Ceiling(TestSeconds - _phaseTime))}";
            _recDot.Opacity = 0.45 + 0.55 * Math.Abs(Math.Sin(t * 4));
            if (_phaseTime >= TestSeconds) ShowPhase(2);
        }
        else if (_phase == 2)
        {
            int before = (int)(_phaseTime / TestSeconds * Bars);
            _phaseTime += dt;
            int after = Math.Min(Bars, (int)(_phaseTime / TestSeconds * Bars));
            for (int i = before; i < after; i++) _bars[i].Fill = Ui.B(Pal.Accent);
            Canvas.SetLeft(_playhead, Math.Min(1, _phaseTime / TestSeconds) * Math.Max(0, _wave.ActualWidth - 2));
            if (_phaseTime >= TestSeconds) ShowPhase(3);
        }
    }
}
