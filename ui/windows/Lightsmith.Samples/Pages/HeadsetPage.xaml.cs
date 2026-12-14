// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using ShapePath = Microsoft.UI.Xaml.Shapes.Path;

namespace Lightsmith.Samples.Pages;

/// <summary>Headset and microphone: picture and battery, an equalizer you drag directly, then grouped options.</summary>
public sealed partial class HeadsetPage : Page
{
    private const double MaxDb = 12, PadX = 36, PadTop = 16, PadBottom = 30;
    private static readonly string[] Bands = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
    private static readonly (string name, string help, double[] values)[] Presets =
    [
        ("Flat", "Sound exactly as it was made.", [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        ("Bass", "More rumble and punch.", [7, 6, 4, 2, 0, 0, 0, 0, 1, 1]),
        ("Footsteps", "Quiet game sounds are easier to hear.", [-3, -2, -1, 0, 1, 3, 5, 6, 4, 2]),
        ("Voice", "Clearer speech for calls and podcasts.", [-4, -3, -1, 2, 4, 5, 4, 2, 0, -1]),
        ("Movie", "Big sound and crisp dialogue.", [5, 4, 2, 0, -1, 0, 2, 3, 4, 3]),
    ];

    private readonly double[] _eq = new double[10];
    private double[]? _target;
    private readonly Canvas _chart = new() { Height = 208, Background = new SolidColorBrush(Colors.Transparent) };
    private readonly ShapePath _curve = new() { StrokeThickness = 2, StrokeLineJoin = PenLineJoin.Round, IsHitTestVisible = false };
    private readonly ShapePath _area = new() { IsHitTestVisible = false };
    private readonly Ellipse[] _handles = new Ellipse[10];
    private readonly TextBlock[] _bandText = new TextBlock[10];
    private readonly List<(Line line, double db)> _grid = [];
    private readonly List<(TextBlock text, double db)> _gridText = [];
    private readonly TextBlock _readout = Ui.Text("", 12, Pal.Text);
    private readonly Segmented _presets;
    private readonly SettingRow _presetRow, _voiceLevelRow;
    private readonly ToggleSwitch _sidetone, _mute;
    private readonly Border _meterFill;
    private readonly TextBlock _meterText = Ui.Text("", 13, Pal.Text2);
    private int _drag = -1;
    private double _mic;
    private bool _sync = true;

    public HeadsetPage()
    {
        InitializeComponent();
        Root.Children.Add(Ui.Title("Headset & microphone", null, out _));
        Root.Children.Add(Art.Fit(Art.Headset(), 188));
        Root.Children.Add(Ui.HeroCaption("HyperX Cloud Alpha Wireless", AppState.HeadsetBattery, "About 190 hours left"));

        // Sound
        _presets = new Segmented([.. Presets.Select(p => p.name)], 0, 84);
        _presets.Changed += i => SelectPreset(i, animate: true);
        _presetRow = new SettingRow("Sound", _presets, Presets[0].help);
        BuildChart();
        var chartHost = new Grid { Padding = new Thickness(16, 8, 16, 8) };
        chartHost.Children.Add(_chart);
        Root.Children.Add(Ui.Section("Equalizer"));
        Root.Children.Add(new Group(_presetRow, chartHost));
        Root.Children.Add(Ui.Footnote("Drag the curve up for more of that part of the sound, down for less. Bass is on the left, treble on the right."));

        // Headset
        _sidetone = Ui.Switch(AppState.Sidetone, on =>
        {
            if (_sync) return;
            AppState.Sidetone = on;
            AppState.Notify();
        });
        _voiceLevelRow = new SettingRow("Voice level", Ui.Slider(0, 100, 40, _ => { }));
        Root.Children.Add(Ui.Section("Headset"));
        Root.Children.Add(new Group(
            new SettingRow("Hear my own voice", _sidetone, "So you don't raise your voice while wearing the headset."),
            _voiceLevelRow,
            new SettingRow("Turn off when idle", Ui.Combo(["After 10 minutes", "After 20 minutes", "After 30 minutes", "Never"], 1, _ => { })),
            new SettingRow("Headset microphone", Ui.Switch(false, _ => { }), "Off while the Seiren microphone is in use.")));

        // Microphone
        _mute = Ui.Switch(AppState.MicMuted, on =>
        {
            if (_sync) return;
            AppState.MicMuted = on;
            AppState.Notify();
        });
        _meterFill = new Border { Height = 4, CornerRadius = new CornerRadius(2), Background = Pal.B(Pal.Accent), HorizontalAlignment = HorizontalAlignment.Left, Width = 0 };
        var meter = new Grid { Width = 220, Height = 4, VerticalAlignment = VerticalAlignment.Center };
        meter.Children.Add(new Border { CornerRadius = new CornerRadius(2), Background = Pal.B(Pal.Text, 0x24) });
        meter.Children.Add(_meterFill);
        _meterText.MinWidth = 64;
        _meterText.TextAlignment = TextAlignment.Right;
        var meterHost = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 16 };
        meterHost.Children.Add(_meterText);
        meterHost.Children.Add(meter);

        var volume = Ui.Slider(0, 100, 62, _ => { });
        Root.Children.Add(Ui.Section("Microphone", "Razer Seiren V3 Mini, connected by USB"));
        Root.Children.Add(new Group(
            new SettingRow("Input level", meterHost),
            new SettingRow("Volume", Ui.WithValue(volume, v => $"{v:0}%", out _)),
            new SettingRow("Mute", _mute),
            new SettingRow("Hear myself in the headset", Ui.Switch(false, _ => { })),
            new SettingRow("Reduce background noise", Ui.Switch(true, _ => { }), "Filters out keyboard clicks and fan hum.")));

        Loaded += (_, _) =>
        {
            AppState.Changed += Sync;
            Sync();
            Ui.StartScroll(Scroller);
        };
        Unloaded += (_, _) => AppState.Changed -= Sync;
        _ = new Ticker(this, Tick);
        SelectPreset(1, animate: false);
        _presets.Select(1, animate: false);
    }

    // ---------- Equalizer ----------

    private void BuildChart()
    {
        foreach (double db in new[] { 12d, 6, 0, -6, -12 })
        {
            var line = new Line { Stroke = Pal.B(Pal.Text, db == 0 ? (byte)0x38 : (byte)0x14), StrokeThickness = 1, IsHitTestVisible = false };
            _grid.Add((line, db));
            _chart.Children.Add(line);
            if (db is 12 or 0 or -12)
            {
                var t = Ui.Text(db > 0 ? $"+{db:0}" : $"{db:0}", 11, Pal.Text3);
                t.Width = 24;
                t.TextAlignment = TextAlignment.Right;
                t.IsHitTestVisible = false;
                _gridText.Add((t, db));
                _chart.Children.Add(t);
            }
        }
        _area.Fill = Pal.B(Pal.Accent, 0x1C);
        _curve.Stroke = Pal.B(Pal.Accent);
        _chart.Children.Add(_area);
        _chart.Children.Add(_curve);
        for (int i = 0; i < 10; i++)
        {
            _handles[i] = new Ellipse { Width = 12, Height = 12, Fill = Pal.B(Pal.Knob), Stroke = Pal.B(Pal.Accent), StrokeThickness = 2, IsHitTestVisible = false };
            _chart.Children.Add(_handles[i]);
            _bandText[i] = Ui.Text(Bands[i], 11, Pal.Text3);
            _bandText[i].Width = 40;
            _bandText[i].TextAlignment = TextAlignment.Center;
            _bandText[i].IsHitTestVisible = false;
            _chart.Children.Add(_bandText[i]);
        }
        _readout.Visibility = Visibility.Collapsed;
        _readout.IsHitTestVisible = false;
        _readout.Width = 60;
        _readout.TextAlignment = TextAlignment.Center;
        _chart.Children.Add(_readout);

        _chart.SizeChanged += (_, _) => Draw();
        _chart.PointerPressed += (_, e) =>
        {
            var p = e.GetCurrentPoint(_chart).Position;
            _drag = Math.Clamp((int)Math.Round((p.X - PadX) / Step), 0, 9);
            _chart.CapturePointer(e.Pointer);
            _target = null;
            DragTo(p);
        };
        _chart.PointerMoved += (_, e) => { if (_drag >= 0) DragTo(e.GetCurrentPoint(_chart).Position); };
        _chart.PointerReleased += EndDrag;
        _chart.PointerCaptureLost += EndDrag;
    }

    private double Step => Math.Max(1, (_chart.ActualWidth - PadX * 2) / 9);
    private double PlotHeight => _chart.Height - PadTop - PadBottom;
    private double Xof(int i) => PadX + i * Step;
    private double Yof(double db) => PadTop + (1 - (db + MaxDb) / (2 * MaxDb)) * PlotHeight;

    private void DragTo(Point p)
    {
        double db = (1 - (p.Y - PadTop) / PlotHeight) * 2 * MaxDb - MaxDb;
        _eq[_drag] = Math.Clamp(Math.Round(db), -MaxDb, MaxDb);
        _presets.Select(-1);
        _presetRow.SetNote("Your own sound.");
        _readout.Text = _eq[_drag] > 0 ? $"+{_eq[_drag]:0} dB" : $"{_eq[_drag]:0} dB";
        _readout.Visibility = Visibility.Visible;
        Draw();
    }

    private void EndDrag(object sender, PointerRoutedEventArgs e)
    {
        if (_drag < 0) return;
        _drag = -1;
        _readout.Visibility = Visibility.Collapsed;
        _chart.ReleasePointerCapture(e.Pointer);
    }

    private void SelectPreset(int index, bool animate)
    {
        _presetRow.SetNote(Presets[index].help);
        if (animate)
        {
            _target = [.. Presets[index].values];
            return;
        }
        Presets[index].values.CopyTo(_eq, 0);
        Draw();
    }

    private void Draw()
    {
        double w = _chart.ActualWidth;
        if (w <= PadX * 2) return;
        foreach (var (line, db) in _grid)
        {
            line.X1 = PadX - 6;
            line.X2 = w - PadX + 6;
            line.Y1 = line.Y2 = Math.Round(Yof(db)) + 0.5;
        }
        foreach (var (text, db) in _gridText)
        {
            Canvas.SetLeft(text, PadX - 38);
            Canvas.SetTop(text, Yof(db) - 8);
        }

        // A smooth curve through the ten points (Catmull-Rom turned into Bezier segments).
        var pts = new Point[10];
        for (int i = 0; i < 10; i++) pts[i] = new Point(Xof(i), Yof(_eq[i]));
        var figure = new PathFigure { StartPoint = pts[0], IsClosed = false };
        var fill = new PathFigure { StartPoint = new Point(pts[0].X, Yof(0)), IsClosed = true };
        fill.Segments.Add(new LineSegment { Point = pts[0] });
        for (int i = 0; i < 9; i++)
        {
            var p0 = pts[Math.Max(0, i - 1)];
            var p1 = pts[i];
            var p2 = pts[i + 1];
            var p3 = pts[Math.Min(9, i + 2)];
            var c1 = new Point(p1.X + (p2.X - p0.X) / 6, p1.Y + (p2.Y - p0.Y) / 6);
            var c2 = new Point(p2.X - (p3.X - p1.X) / 6, p2.Y - (p3.Y - p1.Y) / 6);
            figure.Segments.Add(new BezierSegment { Point1 = c1, Point2 = c2, Point3 = p2 });
            fill.Segments.Add(new BezierSegment { Point1 = c1, Point2 = c2, Point3 = p2 });
        }
        fill.Segments.Add(new LineSegment { Point = new Point(pts[9].X, Yof(0)) });
        var curve = new PathGeometry();
        curve.Figures.Add(figure);
        _curve.Data = curve;
        var area = new PathGeometry();
        area.Figures.Add(fill);
        _area.Data = area;

        for (int i = 0; i < 10; i++)
        {
            Canvas.SetLeft(_handles[i], pts[i].X - 6);
            Canvas.SetTop(_handles[i], pts[i].Y - 6);
            Canvas.SetLeft(_bandText[i], pts[i].X - 20);
            Canvas.SetTop(_bandText[i], _chart.Height - 18);
        }
        if (_drag >= 0)
        {
            Canvas.SetLeft(_readout, pts[_drag].X - 30);
            Canvas.SetTop(_readout, Math.Max(0, pts[_drag].Y - 28));
        }
    }

    // ---------- Sync and frame ----------

    private void Sync()
    {
        _sync = true;
        _sidetone.IsOn = AppState.Sidetone;
        _voiceLevelRow.Visibility = AppState.Sidetone ? Visibility.Visible : Visibility.Collapsed;
        _mute.IsOn = AppState.MicMuted;
        _sync = false;
    }

    private void Tick(double t, double dt)
    {
        if (_target is not null)
        {
            bool done = true;
            for (int i = 0; i < 10; i++)
            {
                _eq[i] += (_target[i] - _eq[i]) * Math.Min(1, dt * 12);
                if (Math.Abs(_target[i] - _eq[i]) > 0.02) done = false;
            }
            if (done)
            {
                _target.CopyTo(_eq, 0);
                _target = null;
            }
            Draw();
        }

        // A made-up voice level that rises and falls like speech.
        double speech = Math.Max(0, Math.Sin(t * 1.1) * 0.5 + Math.Sin(t * 3.7) * 0.25 + Math.Sin(t * 9.1) * 0.12 + 0.25);
        double level = AppState.MicMuted ? 0 : Math.Clamp(speech * 0.8, 0.02, 1);
        _mic += (level - _mic) * Math.Min(1, dt * (level > _mic ? 14 : 5));
        _meterFill.Width = 220 * _mic;
        _meterText.Text = AppState.MicMuted ? "Muted" : _mic > 0.85 ? "Loud" : _mic > 0.12 ? "Good" : "Quiet";
    }
}
