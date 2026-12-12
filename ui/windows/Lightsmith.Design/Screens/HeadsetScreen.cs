// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using XPath = Microsoft.UI.Xaml.Shapes.Path;

namespace Lightsmith.Design.Screens;

/// <summary>Headset: picture and battery, an equalizer you drag directly, hearing your own voice, and power.</summary>
public sealed class HeadsetScreen : Screen
{
    private readonly EqCurve _curve = new();
    private readonly Segmented _presets;
    private readonly TextBlock _presetHelp = Ui.T("", 12, Pal.Text2, wrap: true);

    public HeadsetScreen() : base("Headset", null)
    {
        Add(Hero(Art.Fit(Art.Headset(), 168), "HyperX Cloud Alpha Wireless",
            BatteryStatus(State.HeadsetBattery, "About 190 hours left"), Ui.Connected("Connected · Wireless")));

        // ---- Equalizer ----
        _presets = new Segmented([.. State.EqPresets.Select(p => p.Name)], State.EqPreset);
        _presets.Changed += i =>
        {
            State.EqPreset = i;
            _curve.AnimateTo(State.EqPresets[i].Values);
            ShowHelp();
        };
        _curve.Edited += () =>
        {
            State.EqPreset = -1;
            _presets.Select(-1);
            ShowHelp();
        };
        Add(Ui.Section("Equalizer", "Shape how your headset sounds.", _presets));
        var ranges = Ui.G("3*,4*,3*", 0, Range("Bass"), Range("Voices"), Range("Treble"));
        ranges.Margin = new Thickness(36, 2, 36, 0);
        Add(Ui.Card(Ui.V(8, _presetHelp, _curve, ranges), 16));
        var foot = Ui.T("Drag the curve up for more of that part of the sound, down for less.", 12, Pal.Text3, wrap: true);
        Add(foot.Mar(16, 8, 16, 0));
        ShowHelp();

        // ---- Voice and power ----
        var voiceLevel = Ui.SlideWithValue(0, 100, State.HearMyVoiceLevel, v => $"{v:0}%", v => State.HearMyVoiceLevel = v, 160);
        voiceLevel.Opacity = State.HearMyVoice ? 1 : 0.4;
        ((Slider)voiceLevel.Children[1]).IsEnabled = State.HearMyVoice;
        var hear = Ui.H(16, voiceLevel, Ui.Toggle(State.HearMyVoice, v =>
        {
            State.HearMyVoice = v;
            voiceLevel.Opacity = v ? 1 : 0.4;
            ((Slider)voiceLevel.Children[1]).IsEnabled = v;
        }, "Hear my voice"));

        Add(Ui.Section("Voice and power"));
        Add(Ui.Rows(
            new RowView("Hear my voice", "Plays your own voice softly in the headset, so you don't end up shouting.", hear, ""),
            new RowView("Headset microphone", "How loud you sound to other people.",
                Ui.H(16,
                    Ui.SlideWithValue(0, 100, State.HeadsetMicVolume, v => $"{v:0}%", v => State.HeadsetMicVolume = v, 160),
                    MuteButton(State.HeadsetMicMuted, v => State.HeadsetMicMuted = v)), ""),
            new RowView("Turn off when not used", "Saves battery when you put the headset down.",
                Ui.Combo(["After 10 minutes", "After 20 minutes", "After 30 minutes", "Never"], State.AutoOffIndex, i => State.AutoOffIndex = i, 200), "")));

        Frame((_, dt) => _curve.Step(dt));
    }

    private void ShowHelp() =>
        _presetHelp.Text = State.EqPreset >= 0 ? State.EqPresets[State.EqPreset].Help : "Your own sound.";

    private static TextBlock Range(string text) => Ui.T(text, 12, Pal.Text2).Center();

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

    /// <summary>The equalizer as one smooth curve. Press anywhere and drag: the nearest band follows.</summary>
    private sealed class EqCurve : Canvas
    {
        private const double MaxDb = 12, PadX = 36, PadTop = 16, PadBottom = 28;
        private static readonly string[] Bands = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

        private readonly XPath _line = new() { StrokeThickness = 2, StrokeLineJoin = PenLineJoin.Round, IsHitTestVisible = false };
        private readonly XPath _area = new() { IsHitTestVisible = false };
        private readonly Ellipse[] _handles = new Ellipse[10];
        private readonly TextBlock[] _bandText = new TextBlock[10];
        private readonly List<(Line Line, double Db)> _grid = [];
        private readonly List<(TextBlock Text, double Db)> _gridText = [];
        private readonly Border _readout;
        private readonly TextBlock _readoutText = Ui.T("", 12, Pal.OnAccent, semi: true);
        private double[]? _target;
        private int _drag = -1;

        public event Action? Edited;

        public EqCurve()
        {
            Height = 200;
            Background = new SolidColorBrush(Colors.Transparent);
            foreach (double db in new[] { 12d, 6, 0, -6, -12 })
            {
                var line = new Line { Stroke = Ui.B(db == 0 ? Pal.A(Pal.Text, 0x38) : Pal.Grid), StrokeThickness = 1, IsHitTestVisible = false };
                _grid.Add((line, db));
                Children.Add(line);
                if (db is 12 or 0 or -12)
                {
                    var t = Ui.T(db > 0 ? $"+{db:0}" : $"{db:0}", 11, Pal.Text3);
                    t.Width = 24;
                    t.TextAlignment = TextAlignment.Right;
                    t.IsHitTestVisible = false;
                    _gridText.Add((t, db));
                    Children.Add(t);
                }
            }
            _area.Fill = Ui.B(Pal.AccentSoft);
            _line.Stroke = Ui.B(Pal.Accent);
            Children.Add(_area);
            Children.Add(_line);
            for (int i = 0; i < 10; i++)
            {
                _handles[i] = new Ellipse { Width = 12, Height = 12, Fill = Ui.B(Pal.Solid), Stroke = Ui.B(Pal.Accent), StrokeThickness = 2, IsHitTestVisible = false };
                Children.Add(_handles[i]);
                _bandText[i] = Ui.T(Bands[i], 11, Pal.Text3);
                _bandText[i].Width = 40;
                _bandText[i].TextAlignment = TextAlignment.Center;
                _bandText[i].IsHitTestVisible = false;
                Children.Add(_bandText[i]);
            }
            _readout = new Border
            {
                Child = _readoutText, Background = Ui.B(Pal.Accent), CornerRadius = new CornerRadius(4), Padding = new Thickness(8, 3, 8, 4),
                Visibility = Visibility.Collapsed, IsHitTestVisible = false,
            };
            Children.Add(_readout);

            SizeChanged += (_, _) => Draw();
            PointerPressed += (_, e) =>
            {
                var p = e.GetCurrentPoint(this).Position;
                _drag = Math.Clamp((int)Math.Round((p.X - PadX) / StepX), 0, 9);
                CapturePointer(e.Pointer);
                _target = null;
                DragTo(p);
            };
            PointerMoved += (_, e) => { if (_drag >= 0) DragTo(e.GetCurrentPoint(this).Position); };
            PointerReleased += EndDrag;
            PointerCaptureLost += EndDrag;
        }

        private double StepX => Math.Max(1, (ActualWidth - PadX * 2) / 9);
        private double PlotHeight => Height - PadTop - PadBottom;
        private double Xof(int i) => PadX + i * StepX;
        private double Yof(double db) => PadTop + (1 - (db + MaxDb) / (2 * MaxDb)) * PlotHeight;

        public void AnimateTo(double[] values) => _target = [.. values];

        /// <summary>Ease toward the chosen preset.</summary>
        public void Step(double dt)
        {
            if (_target is null) return;
            bool done = true;
            for (int i = 0; i < 10; i++)
            {
                State.Eq[i] += (_target[i] - State.Eq[i]) * Math.Min(1, dt * 12);
                if (Math.Abs(_target[i] - State.Eq[i]) > 0.02) done = false;
            }
            if (done)
            {
                _target.CopyTo(State.Eq, 0);
                _target = null;
            }
            Draw();
        }

        private void DragTo(Point p)
        {
            double db = (1 - (p.Y - PadTop) / PlotHeight) * 2 * MaxDb - MaxDb;
            State.Eq[_drag] = Math.Clamp(Math.Round(db), -MaxDb, MaxDb);
            _readoutText.Text = State.Eq[_drag] > 0 ? $"+{State.Eq[_drag]:0} dB" : $"{State.Eq[_drag]:0} dB";
            _readout.Visibility = Visibility.Visible;
            _handles[_drag].Fill = Ui.B(Pal.Accent);
            Edited?.Invoke();
            Draw();
        }

        private void EndDrag(object sender, PointerRoutedEventArgs e)
        {
            if (_drag < 0) return;
            _handles[_drag].Fill = Ui.B(Pal.Solid);
            _drag = -1;
            _readout.Visibility = Visibility.Collapsed;
            ReleasePointerCapture(e.Pointer);
        }

        private void Draw()
        {
            double w = ActualWidth;
            if (w <= PadX * 2) return;
            foreach (var (line, db) in _grid)
            {
                line.X1 = PadX - 6;
                line.X2 = w - PadX + 6;
                line.Y1 = line.Y2 = Math.Round(Yof(db)) + 0.5;
            }
            foreach (var (text, db) in _gridText)
            {
                SetLeft(text, PadX - 38);
                SetTop(text, Yof(db) - 8);
            }

            // A smooth curve through the ten points (Catmull-Rom turned into Bezier segments).
            var pts = new Point[10];
            for (int i = 0; i < 10; i++) pts[i] = new Point(Xof(i), Yof(State.Eq[i]));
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
            _line.Data = curve;
            var area = new PathGeometry();
            area.Figures.Add(fill);
            _area.Data = area;

            for (int i = 0; i < 10; i++)
            {
                SetLeft(_handles[i], pts[i].X - 6);
                SetTop(_handles[i], pts[i].Y - 6);
                SetLeft(_bandText[i], pts[i].X - 20);
                SetTop(_bandText[i], Height - 18);
            }
            if (_drag >= 0)
            {
                _readout.Measure(new Size(200, 40));
                SetLeft(_readout, pts[_drag].X - _readout.DesiredSize.Width / 2);
                SetTop(_readout, Math.Max(0, pts[_drag].Y - 36));
            }
        }
    }
}
