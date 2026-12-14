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

namespace Lightsmith.SamplesPro.Screens;

/// <summary>This PC: light strips with their LED counts and a live preview, then fans, temperatures and the fan curve.</summary>
public sealed class PcScreen : Screen
{
    private readonly StackPanel _content = new();
    private readonly List<LedStrip> _previews = [];
    private Action? _tick;
    private double _time;

    public PcScreen() : base("Cooling & lights", "MSI MAG X870E Tomahawk · Gigabyte GeForce RTX 5070 Ti")
    {
        int tab = Math.Clamp(App.StartTab, 0, 1);
        App.StartTab = 0;
        var tabs = new Segmented(["Lights", "Cooling"], tab);
        tabs.Changed += Show;
        HeaderRight(tabs);
        Add(_content);
        Show(tab);
        Every(33, () =>
        {
            _time += 0.033;
            foreach (var p in _previews) p.Paint(_time);
        });
        Every(1000, () => _tick?.Invoke());
    }

    private void Show(int tab)
    {
        _content.Children.Clear();
        _previews.Clear();
        _tick = null;
        if (tab == 0) BuildLights(); else BuildCooling();
    }

    // =========================================================================================
    // Lights
    // =========================================================================================

    private void BuildLights()
    {
        var total = Ui.T("", 13, Pal.Text2);
        void UpdateTotal() => total.Text = $"{State.Strips.Sum(s => s.Leds)} lights in total";
        UpdateTotal();

        _content.Children.Add(Ui.Section("Light strips", "Set how many lights each strip has, so colours and effects line up properly.", total));

        var rows = new List<FrameworkElement>();
        foreach (var strip in State.Strips)
        {
            var preview = new LedStrip(strip);
            _previews.Add(preview);

            FrameworkElement count;
            if (strip.FixedCount)
            {
                count = Ui.T($"{strip.Leds} lights, built in", 13, Pal.Text2);
            }
            else
            {
                var box = new NumberBox
                {
                    Value = strip.Leds, Minimum = 1, Maximum = 300, SmallChange = 1, LargeChange = 10, Width = 132,
                    SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Inline, VerticalAlignment = VerticalAlignment.Center,
                };
                ToolTipService.SetToolTip(box, "Number of lights on this strip (1 to 300)");
                box.ValueChanged += (_, e) =>
                {
                    if (double.IsNaN(e.NewValue)) { box.Value = strip.Leds; return; }
                    strip.Leds = (int)Math.Clamp(Math.Round(e.NewValue), 1, 300);
                    preview.Rebuild();
                    UpdateTotal();
                };
                count = Ui.H(8, box, Ui.T("lights", 13, Pal.Text2));
            }

            var text = Ui.V(1, Ui.T(strip.Name), Ui.T(strip.Port, 12, Pal.Text2));
            text.VerticalAlignment = VerticalAlignment.Center;
            var toggle = Ui.Toggle(strip.On, v => { strip.On = v; preview.Rebuild(); });
            toggle.Margin = new Thickness(0, 0, -4, 0);
            ToolTipService.SetToolTip(toggle, "Turn this strip on or off");
            var well = new Border { Child = preview, Background = Ui.B(Pal.Well), CornerRadius = new CornerRadius(7), Padding = new Thickness(6), VerticalAlignment = VerticalAlignment.Center };
            var g = Ui.G("A,180,*,190", 16, toggle, text, well, count);
            g.Padding = new Thickness(20, 10, 20, 10);
            g.MinHeight = 64;
            rows.Add(g);
        }
        _content.Children.Add(Ui.Rows([.. rows]));

        // ---- Look ----
        _content.Children.Add(Ui.Section("How they look", "These settings apply to every strip that is switched on."));
        var style = new Segmented(State.LightStyles, State.LightStyle, stretch: true);
        var swatches = new SwatchPicker(State.LightColor);
        var colourLabel = Ui.Label(State.LightStyle == 3 ? "Colour (not used by Colour cycle)" : "Colour");
        swatches.Opacity = State.LightStyle == 3 ? 0.4 : 1;
        var speed = Ui.SlideWithValue(5, 100, State.LightSpeed, v => $"{v:0}%", v => State.LightSpeed = v, 200);
        void SpeedEnabled()
        {
            ((Slider)speed.Children[1]).IsEnabled = State.LightStyle != 0;
            speed.Opacity = State.LightStyle != 0 ? 1 : 0.4;
        }
        SpeedEnabled();
        style.Changed += i =>
        {
            State.LightStyle = i;
            State.LightsOn = true;
            colourLabel.Text = i == 3 ? "Colour (not used by Colour cycle)" : "Colour";
            swatches.Opacity = i == 3 ? 0.4 : 1;
            SpeedEnabled();
        };
        swatches.Picked += c => { State.LightColor = c; State.LightsOn = true; };

        var left = Ui.Card(Ui.V(0, Ui.Label("Light style").Mar(0, 0, 0, 8), style, colourLabel.Mar(0, 20, 0, 6), swatches));
        var right = Ui.Rows(
            new RowView("Brightness", null, Ui.SlideWithValue(5, 100, State.Brightness, v => $"{v:0}%", v => { State.Brightness = v; State.LightsOn = true; }, 200)),
            new RowView("Speed", "For styles that move.", speed));
        right.VerticalAlignment = VerticalAlignment.Top;
        _content.Children.Add(new Split(left, right, 1.1, 1, 700));
    }

    /// <summary>A live preview of one strip: one small light per LED.</summary>
    private sealed class LedStrip : Canvas
    {
        private readonly State.LightStrip _strip;
        private readonly List<SolidColorBrush> _leds = [];
        private double _lastTime;

        public LedStrip(State.LightStrip strip)
        {
            _strip = strip;
            Height = 12;
            VerticalAlignment = VerticalAlignment.Center;
            SizeChanged += (_, _) => Rebuild();
        }

        public void Rebuild()
        {
            Children.Clear();
            _leds.Clear();
            double width = ActualWidth;
            int n = _strip.Leds;
            if (width <= 0 || n <= 0) return;
            double pitch = width / n;
            double gap = pitch >= 5 ? 2 : pitch >= 2.2 ? 1 : 0;
            double w = Math.Max(1, pitch - gap);
            double r = Math.Min(3, w / 2);
            for (int i = 0; i < n; i++)
            {
                var brush = new SolidColorBrush();
                var led = new Rectangle { Width = w, Height = 12, RadiusX = r, RadiusY = r, Fill = brush };
                SetLeft(led, i * pitch);
                Children.Add(led);
                _leds.Add(brush);
            }
            Paint(_lastTime);
        }

        private static Color Glow(Color c, double strength) => Pal.Mix(Pal.WellOff, c, strength);

        public void Paint(double time)
        {
            _lastTime = time;
            int n = _leds.Count;
            bool on = State.LightsOn && _strip.On;
            double level = 0.3 + 0.7 * State.Brightness / 100;
            double speed = 0.5 + State.LightSpeed / 100 * 4;
            for (int i = 0; i < n; i++)
            {
                Color c;
                if (!on) c = Pal.WellOff;
                else
                {
                    double pos = (double)i / n;
                    c = State.LightStyle switch
                    {
                        1 => Glow(State.LightColor, level * (0.2 + 0.8 * (0.5 + 0.5 * Math.Sin(time * speed)))),
                        2 => Glow(State.LightColor, level * (0.15 + 0.85 * (0.5 + 0.5 * Math.Sin(pos * 9 - time * speed * 1.5)))),
                        3 => Glow(Pal.Hsv(pos * 360 - time * speed * 40, 0.62, 1), level),
                        _ => Glow(State.LightColor, level),
                    };
                }
                if (_leds[i].Color != c) _leds[i].Color = c;
            }
        }
    }

    // =========================================================================================
    // Cooling
    // =========================================================================================

    private void BuildCooling()
    {
        // ---- Temperatures ----
        _content.Children.Add(Ui.Section("Temperatures", "Under 80 °C is comfortable for everyday use."));
        var cpu = Big(); var gpu = Big(); var board = Big();
        _content.Children.Add(Ui.Card(Ui.G("*,A,*,A,*", 0,
            Stat("Processor", cpu), VLine(), Stat("Graphics card", gpu), VLine(), Stat("Motherboard", board)), 0));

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
            curve.Redraw();
            CustomText();
            _tick?.Invoke();
        };
        curve.Edited += () =>
        {
            State.FanPreset = -1;
            presets.Select(-1);
            CustomText();
            _tick?.Invoke();
        };
        var chartHead = Ui.G("*,A", 12, Ui.T("Drag the dots to choose how fast the fans spin as your PC warms up.", 12, Pal.Text2, wrap: true), custom);
        var chart = Ui.Card(Ui.V(12, chartHead, curve), 16);

        var fans = new (string Name, int Max, Func<double> Temp)[]
        {
            ("Processor fan", 1800, () => State.CpuTemp),
            ("Front fans", 1400, () => State.CpuTemp - 4),
            ("Rear fan", 1400, () => State.CpuTemp - 6),
            ("Graphics card fans", 2200, () => State.GpuTemp),
        };
        var fanRows = new StackPanel { Spacing = 14 };
        var updates = new List<Action>();
        const double barWidth = 232;
        foreach (var fan in fans)
        {
            var rpm = Ui.T("", 13, Pal.Text2).Right();
            var bar = Ui.Bar(0, barWidth, Pal.Accent, 4);
            bar.Root.HorizontalAlignment = HorizontalAlignment.Left;
            fanRows.Children.Add(Ui.V(6, Ui.G("*,A", 8, Ui.T(fan.Name), rpm), bar.Root));
            updates.Add(() =>
            {
                double pct = State.FanPercentAt(fan.Temp());
                int value = State.Rpm(fan.Temp(), fan.Max);
                rpm.Text = value == 0 ? "Stopped" : $"{value} rpm";
                bar.Fill.Width = barWidth * pct / 100;
            });
        }
        var fansCard = Ui.Card(Ui.V(16, Ui.T("Fans right now", 14, semi: true), fanRows), 20);
        fansCard.Width = 272;
        fansCard.VerticalAlignment = VerticalAlignment.Stretch;

        _content.Children.Add(Ui.G("*,A", 16, chart, fansCard));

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

    private static TextBlock Big()
    {
        var t = Ui.T("", 28, semi: true);
        t.FontFamily = Ui.Display;
        return t;
    }

    private static Border VLine() => new() { Width = 1, Background = Ui.B(Pal.Divider), Margin = new Thickness(0, 16, 0, 16) };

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
            var grid = Ui.B(Pal.Divider);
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
                    Fill = Ui.B(active ? Pal.Accent : Pal.Dark ? Color.FromArgb(255, 0x2B, 0x2B, 0x2B) : Colors.White),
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
