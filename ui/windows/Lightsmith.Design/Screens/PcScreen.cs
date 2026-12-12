// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using Windows.UI;

namespace Lightsmith.Design.Screens;

/// <summary>This PC: the motherboard's light connectors with their light counts and live previews, then the fan curve.</summary>
public sealed class PcScreen : Screen
{
    private readonly StackPanel _content = new();
    private readonly List<LedStrip> _previews = [];
    private readonly TextBlock[] _heroDetail = new TextBlock[4];
    private readonly ArtBoard _board;
    private readonly Viewbox _hero;
    private Action? _tick;

    public PcScreen() : base("Cooling & lights", "MSI MAG X870E Tomahawk")
    {
        int tab = Math.Clamp(App.StartTab, 0, 1);
        App.StartTab = 0;
        var tabs = new Segmented(["Lights", "Cooling"], tab);
        tabs.Changed += Show;
        HeaderRight(tabs);

        _board = Art.Motherboard(out var connectors);
        _hero = BuildHero(connectors);
        Add(_hero);
        Add(_content);
        Show(tab);
        Frame((t, dt) =>
        {
            _board.Paint(t, dt);
            foreach (var p in _previews) p.Paint(t);
        });
        Every(1000, () => _tick?.Invoke());
    }

    /// <summary>The motherboard with a hairline from each light connector to its plain-text name.</summary>
    private Viewbox BuildHero(Point[] connectors)
    {
        Zone[] zones = [State.Cooler, State.CaseFans, State.TopStrip, State.BottomStrip];
        var stage = new Canvas { Width = 560, Height = 268 };
        Canvas.SetTop(_board, 4);
        stage.Children.Add(_board);
        for (int i = 0; i < 4; i++)
        {
            double y = connectors[i].Y + 4;
            stage.Children.Add(new Line { X1 = connectors[i].X + 12, X2 = 300, Y1 = y, Y2 = y, Stroke = Ui.B(Pal.Text3), StrokeThickness = 1 });
            var dot = new Ellipse { Width = 5, Height = 5, Fill = Ui.B(Pal.Text2) };
            Canvas.SetLeft(dot, 298);
            Canvas.SetTop(dot, y - 2.5);
            stage.Children.Add(dot);
            _heroDetail[i] = Ui.T("", 12, Pal.Text2);
            var label = Ui.V(0, Ui.T(zones[i].Name, 14), _heroDetail[i]);
            Canvas.SetLeft(label, 314);
            Canvas.SetTop(label, y - 19);
            stage.Children.Add(label);
        }
        HeroText();
        return new Viewbox { Child = stage, Stretch = Stretch.Uniform, StretchDirection = StretchDirection.DownOnly, MaxWidth = 560, Margin = new Thickness(0, 20, 0, 0), HorizontalAlignment = HorizontalAlignment.Center };
    }

    private void HeroText()
    {
        Zone[] zones = [State.Cooler, State.CaseFans, State.TopStrip, State.BottomStrip];
        for (int i = 0; i < 4; i++)
            _heroDetail[i].Text = zones[i].On ? $"{zones[i].Detail} · {zones[i].Leds} lights" : $"{zones[i].Detail} · switched off";
    }

    private void Show(int tab)
    {
        _content.Children.Clear();
        _previews.Clear();
        _tick = null;
        _hero.Visibility = tab == 0 ? Visibility.Visible : Visibility.Collapsed;
        if (tab == 0) BuildLights(); else BuildCooling();
    }

    // =========================================================================================
    // Lights
    // =========================================================================================

    private void BuildLights()
    {
        var total = Ui.T("", 13, Pal.Text2);
        void UpdateTotal()
        {
            total.Text = $"{State.Strips.Sum(s => s.Leds)} lights in total";
            HeroText();
        }
        UpdateTotal();

        _content.Children.Add(Ui.Section("Light strips", "Set how many lights each strip has, so colours and effects line up properly.", total));

        var rows = new List<FrameworkElement>();
        foreach (var strip in State.Strips)
        {
            var preview = new LedStrip(() => strip.Leds, (pos, t) => Light.At(strip, pos, t));
            _previews.Add(preview);

            var box = new NumberBox
            {
                Value = strip.Leds, Minimum = 1, Maximum = 300, SmallChange = 1, LargeChange = 10, Width = 168,
                SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Inline, VerticalAlignment = VerticalAlignment.Center,
            };
            box.Named($"Number of lights on {strip.Name}");
            ToolTipService.SetToolTip(box, "Number of lights on this strip (1 to 300)");
            void Commit(double value)
            {
                if (double.IsNaN(value)) return;
                int leds = (int)Math.Clamp(Math.Round(value), 1, 300);
                if (leds == strip.Leds) return;
                strip.Leds = leds;
                preview.Rebuild();
                UpdateTotal();
            }
            box.ValueChanged += (_, e) =>
            {
                if (double.IsNaN(e.NewValue)) { box.Value = strip.Leds; return; }
                Commit(e.NewValue);
            };
            // Redraw the preview while typing, not only when the box loses focus.
            box.Loaded += (_, _) =>
            {
                if (FindTextBox(box) is { } inner)
                    inner.TextChanged += (_, _) => { if (double.TryParse(inner.Text, out double typed) && typed >= 1) Commit(typed); };
            };
            var count = Ui.H(8, box, Ui.T("lights", 13, Pal.Text2));

            var text = Ui.V(1, Ui.T(strip.Name), Ui.T(strip.Detail, 12, Pal.Text2));
            text.VerticalAlignment = VerticalAlignment.Center;
            var toggle = Ui.Toggle(strip.On, v => { strip.On = v; HeroText(); }, $"{strip.Name} on");
            toggle.Margin = new Thickness(0, 0, -4, 0);
            ToolTipService.SetToolTip(toggle, "Turn this strip on or off");
            var g = Ui.G("A,150,*,A", 16, toggle, text, Ui.Well(preview), count);
            g.Padding = new Thickness(20, 10, 20, 10);
            g.MinHeight = 64;
            rows.Add(g);
        }
        _content.Children.Add(Ui.Rows([.. rows]));

        // ---- Look ----
        var open = new Button { Content = "Open Lighting" };
        open.Click += (_, _) => Window.Navigate("lighting");
        _content.Children.Add(Ui.Rows(
            new RowView("Colours and effects", $"Now: {State.LightSummary(State.TopStrip)}. Choose a style for all your lights, or one strip at a time.", open, "")).Mar(0, 12, 0, 0));
    }

    private static TextBox? FindTextBox(DependencyObject root)
    {
        for (int i = 0; i < VisualTreeHelper.GetChildrenCount(root); i++)
        {
            var child = VisualTreeHelper.GetChild(root, i);
            if (child is TextBox tb) return tb;
            if (FindTextBox(child) is { } found) return found;
        }
        return null;
    }

    // =========================================================================================
    // Cooling
    // =========================================================================================

    private void BuildCooling()
    {
        // ---- Temperatures ----
        _content.Children.Add(Ui.Section("Temperatures", "Under 80 °C is comfortable for everyday use."));
        var cpu = Ui.Big(); var gpu = Ui.Big(); var board = Ui.Big();
        _content.Children.Add(Ui.Card(Ui.G("*,A,*,A,*", 0,
            Stat("Processor", cpu), Ui.VLine(), Stat("Graphics card", gpu), Ui.VLine(), Stat("Motherboard", board)), 0));

        // ---- Fan curve + fans ----
        var presets = new Segmented(State.FanPresetNames, State.FanPreset);
        _content.Children.Add(Ui.Section("Fan speed", "Quiet keeps noise down. Performance keeps your PC cooler.", presets));

        var custom = Ui.T("", 12, Pal.Text2);
        var curve = new FanCurve();
        void CustomText() => custom.Text = State.FanPreset < 0 ? "Custom curve" : "";
        CustomText();
        presets.Changed += i =>
        {
            State.SetFanPreset(i);
            State.CurrentScene = null;
            curve.Redraw();
            CustomText();
            _tick?.Invoke();
        };
        curve.Edited += () =>
        {
            State.FanPreset = -1;
            State.CurrentScene = null;
            presets.Select(-1);
            CustomText();
            _tick?.Invoke();
        };
        var chartHead = Ui.G("*,A", 12, Ui.T("Drag the dots to choose how fast the fans spin as your PC warms up.", 12, Pal.Text2, wrap: true), custom);
        var chart = Ui.Card(Ui.V(12, chartHead, curve), 16);

        var fanRows = new StackPanel { Spacing = 14 };
        var updates = new List<Action>();
        const double barWidth = 200;
        foreach (var fan in State.Fans.Take(3))
        {
            var rpm = Ui.T("", 13, Pal.Text2).Right();
            var bar = Ui.Bar(0, barWidth, Pal.Accent, 4);
            bar.Root.HorizontalAlignment = HorizontalAlignment.Left;
            fanRows.Children.Add(Ui.V(6, Ui.G("*,A", 8, Ui.T(fan.Name), rpm), bar.Root));
            updates.Add(() =>
            {
                double value = fan.Rpm();
                rpm.Text = value == 0 ? "Stopped" : $"{value:0} rpm";
                bar.Fill.Width = barWidth * Math.Clamp(fan.Percent(), 0, 100) / 100;
            });
        }
        var more = new HyperlinkButton { Content = "See all fans in System health", Padding = new Thickness(0, 4, 0, 4), FontSize = 12 };
        more.Click += (_, _) => Window.Navigate("health");
        var fansCard = Ui.Card(Ui.V(16, Ui.T("Fans right now", 14, semi: true), fanRows, more), 20);
        fansCard.VerticalAlignment = VerticalAlignment.Stretch;

        _content.Children.Add(new Split(chart, fansCard, 2.4, 1, 660));

        _tick = () =>
        {
            cpu.Text = $"{State.CpuTemp:0}";
            gpu.Text = $"{State.GpuTemp:0}";
            board.Text = $"{State.BoardTemp:0}";
            foreach (var u in updates) u();
            curve.SetNow(State.CpuTemp);
        };
        _tick();
    }

    private static FrameworkElement Stat(string label, TextBlock value)
    {
        var unit = Ui.T("°C", 13, Pal.Text2).Mar(0, 0, 0, 5);
        unit.VerticalAlignment = VerticalAlignment.Bottom;
        var p = Ui.V(2, Ui.T(label, 13, Pal.Text2), Ui.H(6, value, unit));
        p.Margin = new Thickness(20, 14, 20, 16);
        return p;
    }

    /// <summary>Fan speed against temperature, with points you can drag.</summary>
    private sealed class FanCurve : Canvas
    {
        private const double L = 40, R = 12, Top = 10, Bottom = 26;
        private const double TMin = 20, TMax = 100;
        private int _drag = -1;
        private double _now = 50;

        public event Action? Edited;

        public FanCurve()
        {
            Height = 250;
            Background = new SolidColorBrush(Colors.Transparent);
            SizeChanged += (_, _) => Redraw();
            PointerPressed += OnPressed;
            PointerMoved += OnMoved;
            PointerReleased += (_, e) => { _drag = -1; ReleasePointerCapture(e.Pointer); Redraw(); };
            PointerCaptureLost += (_, _) => { _drag = -1; Redraw(); };
        }

        private double X(double temp) => L + (temp - TMin) / (TMax - TMin) * (ActualWidth - L - R);
        private double Y(double pct) => Top + (1 - pct / 100) * (ActualHeight - Top - Bottom);
        private double TempAt(double x) => TMin + (x - L) / (ActualWidth - L - R) * (TMax - TMin);
        private double PctAt(double y) => (1 - (y - Top) / (ActualHeight - Top - Bottom)) * 100;

        public void SetNow(double temp)
        {
            _now = temp;
            if (_drag < 0) Redraw();
        }

        private void OnPressed(object sender, PointerRoutedEventArgs e)
        {
            var p = e.GetCurrentPoint(this).Position;
            double best = 18;
            for (int i = 0; i < State.FanCurve.Count; i++)
            {
                double d = Math.Sqrt(Math.Pow(X(State.FanCurve[i].X) - p.X, 2) + Math.Pow(Y(State.FanCurve[i].Y) - p.Y, 2));
                if (d < best) { best = d; _drag = i; }
            }
            if (_drag >= 0) { CapturePointer(e.Pointer); Redraw(); }
        }

        private void OnMoved(object sender, PointerRoutedEventArgs e)
        {
            if (_drag < 0) return;
            var p = e.GetCurrentPoint(this).Position;
            var c = State.FanCurve;
            double lo = _drag == 0 ? TMin : c[_drag - 1].X + 3;
            double hi = _drag == c.Count - 1 ? TMax : c[_drag + 1].X - 3;
            // Fans never slow down as it gets warmer: keep each point between its neighbours.
            double minPct = _drag == 0 ? 0 : c[_drag - 1].Y;
            double maxPct = _drag == c.Count - 1 ? 100 : c[_drag + 1].Y;
            c[_drag] = new Point(Math.Round(Math.Clamp(TempAt(p.X), lo, hi)), Math.Round(Math.Clamp(PctAt(p.Y), minPct, maxPct)));
            Edited?.Invoke();
            Redraw();
        }

        public void Redraw()
        {
            Children.Clear();
            if (ActualWidth < 80 || ActualHeight < 80) return;
            var grid = Ui.B(Pal.Grid);
            var c = State.FanCurve;

            for (int pct = 0; pct <= 100; pct += 25)
            {
                Children.Add(new Line { X1 = L, X2 = ActualWidth - R, Y1 = Y(pct), Y2 = Y(pct), Stroke = grid, StrokeThickness = 1 });
                var t = Ui.T($"{pct}%", 11, Pal.Text3);
                t.Width = L - 10;
                t.TextAlignment = TextAlignment.Right;
                SetLeft(t, 0);
                SetTop(t, Y(pct) - 8);
                Children.Add(t);
            }
            for (int temp = 20; temp <= 100; temp += 20)
            {
                var t = Ui.T($"{temp} °C", 11, Pal.Text3);
                t.Width = 50;
                t.TextAlignment = TextAlignment.Center;
                SetLeft(t, Math.Min(X(temp) - 25, ActualWidth - 50));
                SetTop(t, ActualHeight - Bottom + 8);
                Children.Add(t);
            }

            // The area under the curve, then the curve itself.
            var area = new Polygon { Fill = Ui.B(Pal.AccentSoft), Opacity = 0.55 };
            var line = new Polyline { Stroke = Ui.B(Pal.Accent), StrokeThickness = 2, StrokeLineJoin = PenLineJoin.Round };
            area.Points.Add(new Point(L, Y(0)));
            area.Points.Add(new Point(L, Y(c[0].Y)));
            line.Points.Add(new Point(L, Y(c[0].Y)));
            foreach (var p in c)
            {
                area.Points.Add(new Point(X(p.X), Y(p.Y)));
                line.Points.Add(new Point(X(p.X), Y(p.Y)));
            }
            area.Points.Add(new Point(ActualWidth - R, Y(c[^1].Y)));
            area.Points.Add(new Point(ActualWidth - R, Y(0)));
            line.Points.Add(new Point(ActualWidth - R, Y(c[^1].Y)));
            Children.Add(area);
            Children.Add(line);

            // Where the processor is right now.
            double nowPct = State.FanPercentAt(_now);
            Children.Add(new Line
            {
                X1 = X(_now), X2 = X(_now), Y1 = Top, Y2 = Y(0), Stroke = Ui.B(Pal.Text3), StrokeThickness = 1,
                StrokeDashArray = [3, 3],
            });
            var nowDot = new Ellipse { Width = 8, Height = 8, Fill = Ui.B(Pal.Text) };
            SetLeft(nowDot, X(_now) - 4);
            SetTop(nowDot, Y(nowPct) - 4);
            Children.Add(nowDot);
            var nowLabel = new Border
            {
                Child = Ui.T($"Now {_now:0} °C · fans {nowPct:0}%", 11, Pal.Text2),
                Background = Ui.B(Pal.Dark ? Color.FromArgb(255, 0x38, 0x38, 0x38) : Colors.White),
                BorderBrush = Ui.B(Pal.CardStroke), BorderThickness = new Thickness(1),
                CornerRadius = new CornerRadius(4), Padding = new Thickness(6, 2, 6, 3),
            };
            bool flip = X(_now) > ActualWidth - 170;
            nowLabel.Measure(new Size(300, 40));
            SetLeft(nowLabel, flip ? X(_now) - nowLabel.DesiredSize.Width - 8 : X(_now) + 8);
            SetTop(nowLabel, Top);
            Children.Add(nowLabel);

            for (int i = 0; i < c.Count; i++)
            {
                bool active = i == _drag;
                double size = active ? 18 : 14;
                var dot = new Ellipse
                {
                    Width = size, Height = size, StrokeThickness = 2, Stroke = Ui.B(Pal.Accent),
                    Fill = Ui.B(active ? Pal.Accent : Pal.Solid),
                };
                SetLeft(dot, X(c[i].X) - size / 2);
                SetTop(dot, Y(c[i].Y) - size / 2);
                Children.Add(dot);

                if (active)
                {
                    var tip = new Border
                    {
                        Child = Ui.T($"{c[i].X:0} °C · {c[i].Y:0}%", 12, Pal.OnAccent, semi: true),
                        Background = Ui.B(Pal.Accent), CornerRadius = new CornerRadius(4), Padding = new Thickness(8, 3, 8, 4),
                    };
                    tip.Measure(new Size(300, 40));
                    SetLeft(tip, Math.Clamp(X(c[i].X) - tip.DesiredSize.Width / 2, L, ActualWidth - R - tip.DesiredSize.Width));
                    SetTop(tip, Math.Max(0, Y(c[i].Y) - 38));
                    Children.Add(tip);
                }
            }
        }
    }
}
