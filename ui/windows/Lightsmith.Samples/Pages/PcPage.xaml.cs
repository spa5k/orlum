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

namespace Lightsmith.Samples.Pages;

/// <summary>PC: the lights plugged into the motherboard, and the fan curve.</summary>
public sealed partial class PcPage : Page
{
    private const double MinT = 30, MaxT = 90, PadL = 44, PadR = 16, PadT = 16, PadB = 30;
    private static readonly string[] FanHelp = ["Slower fans. Runs a little warmer.", "A sensible mix of quiet and cool.", "Faster fans. Cooler, and a little louder."];

    private readonly StackPanel _lightsView = new(), _coolingView = new();
    private readonly List<LightStrip> _strips = [];
    private readonly List<FontIcon> _checks = [];
    private readonly List<SettingRow> _zoneRows = [];
    private int _zone = -1; // -1 = all lights

    private TextBlock _styleTitle = null!;
    private ComboBox _effect = null!;
    private ColorWell _color = null!, _color2 = null!;
    private Slider _brightness = null!, _speed = null!;
    private ToggleSwitch _reverse = null!;
    private NumberBox _leds = null!;
    private SettingRow _colorRow = null!, _speedRow = null!, _reverseRow = null!, _ledsRow = null!, _brightnessRow = null!;

    private Segmented _fanMode = null!;
    private SettingRow _fanRow = null!;
    private readonly Canvas _chart = new() { Height = 280, Background = new SolidColorBrush(Colors.Transparent) };
    private readonly Polyline _curve = new() { StrokeThickness = 2, StrokeLineJoin = PenLineJoin.Round, IsHitTestVisible = false };
    private readonly Polygon _area = new() { IsHitTestVisible = false };
    private readonly List<Ellipse> _handles = [];
    private readonly List<(Line line, TextBlock text, double value, bool vertical)> _grid = [];
    private readonly Line _nowLine = new() { StrokeThickness = 1, StrokeDashArray = [3, 3], IsHitTestVisible = false };
    private readonly Ellipse _nowDot = new() { Width = 8, Height = 8, IsHitTestVisible = false };
    private readonly TextBlock _nowText = Ui.Text("", 12, Pal.Text2);
    private readonly TextBlock[] _live = new TextBlock[5];
    private int _drag = -1;
    private double _nextLive;
    private bool _sync = true;

    private FxState Target => AppState.Zones[Math.Max(0, _zone)].Fx;
    private IEnumerable<Zone> Targets => _zone < 0 ? AppState.Zones : [AppState.Zones[_zone]];

    public PcPage()
    {
        InitializeComponent();

        var view = new Segmented(["Lights", "Cooling"], 0, 88);
        view.Changed += i => SetView(i);
        Root.Children.Add(Ui.Title("Cooling & lights", "MSI MAG X870E Tomahawk, GeForce RTX 5070 Ti", out _, view));

        BuildLights();
        BuildCooling();
        Root.Children.Add(_lightsView);
        Root.Children.Add(_coolingView);
        _coolingView.Visibility = Visibility.Collapsed;

        Loaded += (_, _) =>
        {
            AppState.Changed += Sync;
            Sync();
            if (App.StartTab > 0)
            {
                App.StartTab = 0;
                view.Select(1, animate: false);
                SetView(1);
            }
            Ui.StartScroll(Scroller);
        };
        Unloaded += (_, _) => AppState.Changed -= Sync;
        _ = new Ticker(this, Tick);
    }

    private void SetView(int index)
    {
        _lightsView.Visibility = index == 0 ? Visibility.Visible : Visibility.Collapsed;
        _coolingView.Visibility = index == 1 ? Visibility.Visible : Visibility.Collapsed;
    }

    // ---------- Lights ----------

    private void BuildLights()
    {
        var list = new Group();
        for (int i = -1; i < AppState.Zones.Length; i++)
        {
            int index = i;
            var strip = new LightStrip(72, 4);
            strip.Sample = index < 0
                ? (p, t) => AppState.Light(AppState.Zones[0].Fx, p, t)
                : (p, t) => AppState.Light(AppState.Zones[index].Fx, p, t);
            _strips.Add(strip);
            var check = Ui.Icon("", 14, Pal.Accent);
            check.Width = 16;
            _checks.Add(check);
            var right = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 16 };
            right.Children.Add(strip);
            right.Children.Add(check);
            var row = new SettingRow(index < 0 ? "All lights" : AppState.Zones[index].Name, right, "");
            _zoneRows.Add(row);
            list.Add(Ui.RowButton(row, () =>
            {
                _zone = index;
                Sync();
            }));
        }
        _lightsView.Children.Add(list);

        // Style of the chosen light.
        _effect = new ComboBox { MinWidth = 200 };
        foreach (var (fx, name, _) in FxState.Catalog)
        {
            var preview = new LightStrip(28, 4) { Sample = (p, _) => PreviewColor(fx, p) };
            preview.Update(0);
            var item = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
            item.Children.Add(preview);
            item.Children.Add(Ui.Text(name));
            _effect.Items.Add(new ComboBoxItem { Content = item, Tag = fx });
        }
        _effect.SelectionChanged += (_, _) =>
        {
            if (_sync || _effect.SelectedItem is not ComboBoxItem { Tag: Fx fx }) return;
            foreach (var z in Targets) z.Fx.Effect = fx;
            Sync();
        };

        _color = new ColorWell(() => Target.Primary, c => { foreach (var z in Targets) z.Fx.Primary = c; });
        _color2 = new ColorWell(() => Target.Secondary, c => { foreach (var z in Targets) z.Fx.Secondary = c; });
        var wells = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        wells.Children.Add(_color);
        wells.Children.Add(_color2);
        _colorRow = new SettingRow("Color", wells);

        _brightness = Ui.Slider(0, 100, 100, v => { if (!_sync) foreach (var z in Targets) z.Fx.Brightness = v / 100; });
        _brightnessRow = new SettingRow("Brightness", Ui.WithValue(_brightness, v => $"{v:0}%", out _));
        _speed = Ui.Slider(0, 100, 50, v => { if (!_sync) foreach (var z in Targets) z.Fx.Speed = v / 100; });
        _speedRow = new SettingRow("Speed", _speed);
        _reverse = Ui.Switch(false, on => { if (!_sync) foreach (var z in Targets) z.Fx.Reverse = on; });
        _reverseRow = new SettingRow("Reverse direction", _reverse);

        _leds = new NumberBox { Minimum = 1, Maximum = 300, SmallChange = 1, LargeChange = 10, SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Compact, Width = 120 };
        _leds.ValueChanged += (_, e) =>
        {
            if (_sync || _zone < 0) return;
            if (double.IsNaN(e.NewValue)) { _leds.Value = AppState.Zones[_zone].Leds; return; }
            AppState.Zones[_zone].Leds = (int)e.NewValue;
            UpdateZoneNotes();
        };
        _ledsRow = new SettingRow("Number of LEDs", _leds, "Count the small lights on the strip, so effects line up.");

        _lightsView.Children.Add(Ui.Section("All lights", out _styleTitle));
        _lightsView.Children.Add(new Group(new SettingRow("Effect", _effect), _colorRow, _brightnessRow, _speedRow, _reverseRow, _ledsRow));
    }

    private Color PreviewColor(Fx fx, double p) => fx switch
    {
        Fx.Static => Rgb.Parse("0A84FF"),
        Fx.Breathing => Rgb.Lerp(Rgb.Unlit, Rgb.Parse("0A84FF"), 0.15 + 0.85 * Math.Sin(p * Math.PI)),
        Fx.Spectrum => Rgb.Hsv(200 + p * 110, 0.8),
        Fx.RainbowWave => Rgb.Hsv(p * 320, 0.85),
        Fx.Gradient => Rgb.Lerp(Rgb.Parse("0A84FF"), Rgb.Parse("64D2FF"), p),
        Fx.Temperature => Rgb.Lerp(Rgb.Parse("0A84FF"), Rgb.Parse("FF453A"), p),
        _ => Rgb.Unlit,
    };

    private void UpdateZoneNotes()
    {
        _zoneRows[0].SetNote($"{AppState.Zones.Length} lights, {AppState.Zones.Sum(z => z.Leds)} LEDs");
        for (int i = 0; i < AppState.Zones.Length; i++)
        {
            var z = AppState.Zones[i];
            _zoneRows[i + 1].SetNote(z.CanEdit ? $"{z.Plug} header, {z.Leds} LEDs" : $"Built in, {z.Leds} LEDs");
        }
    }

    // ---------- Cooling ----------

    private void BuildCooling()
    {
        _fanMode = new Segmented(AppState.FanPresetNames, AppState.FanPreset, 104);
        _fanMode.Changed += i =>
        {
            AppState.SetFanPreset(i);
            AppState.Notify();
        };
        _fanRow = new SettingRow("Fan mode", _fanMode, "");

        _area.Fill = Pal.B(Pal.Accent, 0x18);
        _curve.Stroke = Pal.B(Pal.Accent);
        foreach (double p in new[] { 0d, 25, 50, 75, 100 }) AddGrid(p, false, $"{p:0}%");
        foreach (double t in new[] { 30d, 40, 50, 60, 70, 80, 90 }) AddGrid(t, true, $"{t:0}°");
        _chart.Children.Add(_area);
        _nowLine.Stroke = Pal.B(Pal.Text3);
        _chart.Children.Add(_nowLine);
        _chart.Children.Add(_curve);
        for (int i = 0; i < AppState.FanCurve.Count; i++)
        {
            var h = new Ellipse { Width = 12, Height = 12, Fill = Pal.B(Pal.Knob), Stroke = Pal.B(Pal.Accent), StrokeThickness = 2, IsHitTestVisible = false };
            _handles.Add(h);
            _chart.Children.Add(h);
        }
        _nowDot.Fill = Pal.B(Pal.Text);
        _chart.Children.Add(_nowDot);
        _nowText.IsHitTestVisible = false;
        _chart.Children.Add(_nowText);

        _chart.SizeChanged += (_, _) => DrawChart();
        _chart.PointerPressed += OnChartPressed;
        _chart.PointerMoved += (_, e) => { if (_drag >= 0) DragTo(e.GetCurrentPoint(_chart).Position); };
        _chart.PointerReleased += EndDrag;
        _chart.PointerCaptureLost += EndDrag;

        var host = new Grid { Padding = new Thickness(16, 12, 16, 8) };
        host.Children.Add(_chart);
        _coolingView.Children.Add(new Group(_fanRow, host));
        _coolingView.Children.Add(Ui.Footnote("Drag a point to set how fast the fans spin at each processor temperature. The dot on the dashed line is your PC right now."));

        string[] names = ["Processor", "Graphics card", "Processor fan", "Case fans", "Graphics card fans"];
        var now = new Group();
        for (int i = 0; i < names.Length; i++)
        {
            _live[i] = Ui.Text("", 14, Pal.Text2);
            now.Add(new SettingRow(names[i], _live[i]));
        }
        _coolingView.Children.Add(Ui.Section("Right now"));
        _coolingView.Children.Add(now);
    }

    private void AddGrid(double value, bool vertical, string label)
    {
        var line = new Line { Stroke = Pal.B(Pal.Text, 0x14), StrokeThickness = 1, IsHitTestVisible = false };
        var text = Ui.Text(label, 11, Pal.Text3);
        text.Width = 36;
        text.TextAlignment = vertical ? TextAlignment.Center : TextAlignment.Right;
        text.IsHitTestVisible = false;
        _grid.Add((line, text, value, vertical));
        _chart.Children.Add(line);
        _chart.Children.Add(text);
    }

    private double PlotW => Math.Max(1, _chart.ActualWidth - PadL - PadR);
    private double PlotH => _chart.Height - PadT - PadB;
    private double Xof(double t) => PadL + (t - MinT) / (MaxT - MinT) * PlotW;
    private double Yof(double p) => PadT + (1 - p / 100) * PlotH;

    private void DrawChart()
    {
        if (_chart.ActualWidth <= PadL + PadR) return;
        foreach (var (line, text, value, vertical) in _grid)
        {
            if (vertical)
            {
                line.X1 = line.X2 = Math.Round(Xof(value)) + 0.5;
                line.Y1 = PadT;
                line.Y2 = PadT + PlotH;
                Canvas.SetLeft(text, Xof(value) - 18);
                Canvas.SetTop(text, PadT + PlotH + 8);
            }
            else
            {
                line.Y1 = line.Y2 = Math.Round(Yof(value)) + 0.5;
                line.X1 = PadL;
                line.X2 = PadL + PlotW;
                Canvas.SetLeft(text, PadL - 44);
                Canvas.SetTop(text, Yof(value) - 8);
            }
        }

        var c = AppState.FanCurve;
        var pts = new PointCollection { new Point(Xof(MinT), Yof(c[0].p)) };
        foreach (var (t, p) in c) pts.Add(new Point(Xof(t), Yof(p)));
        pts.Add(new Point(Xof(MaxT), Yof(c[^1].p)));
        _curve.Points = pts;
        var area = new PointCollection();
        foreach (var p in pts) area.Add(p);
        area.Add(new Point(Xof(MaxT), Yof(0)));
        area.Add(new Point(Xof(MinT), Yof(0)));
        _area.Points = area;
        for (int i = 0; i < _handles.Count && i < c.Count; i++)
        {
            Canvas.SetLeft(_handles[i], Xof(c[i].t) - 6);
            Canvas.SetTop(_handles[i], Yof(c[i].p) - 6);
        }
        DrawNow();
    }

    private void DrawNow()
    {
        double t = Math.Clamp(Sensors.CpuTemp, MinT, MaxT), p = AppState.FanPercent(t);
        double x = Xof(t), y = Yof(p);
        _nowLine.X1 = _nowLine.X2 = x;
        _nowLine.Y1 = y;
        _nowLine.Y2 = PadT + PlotH;
        Canvas.SetLeft(_nowDot, x - 4);
        Canvas.SetTop(_nowDot, y - 4);
        _nowText.Text = $"{t:0}°, {p:0}%";
        Canvas.SetLeft(_nowText, Math.Min(x + 10, PadL + PlotW - 64));
        Canvas.SetTop(_nowText, y + 6);
    }

    private void OnChartPressed(object sender, PointerRoutedEventArgs e)
    {
        var p = e.GetCurrentPoint(_chart).Position;
        var c = AppState.FanCurve;
        double best = 28 * 28;
        _drag = -1;
        for (int i = 0; i < c.Count; i++)
        {
            double dx = Xof(c[i].t) - p.X, dy = Yof(c[i].p) - p.Y, d = dx * dx + dy * dy;
            if (d < best) { best = d; _drag = i; }
        }
        if (_drag >= 0) _chart.CapturePointer(e.Pointer);
    }

    private void DragTo(Point pos)
    {
        var c = AppState.FanCurve;
        double lo = _drag > 0 ? c[_drag - 1].t + 3 : MinT;
        double hi = _drag < c.Count - 1 ? c[_drag + 1].t - 3 : MaxT;
        double t = Math.Clamp(Math.Round(MinT + (pos.X - PadL) / PlotW * (MaxT - MinT)), lo, hi);
        double p = Math.Clamp(Math.Round((1 - (pos.Y - PadT) / PlotH) * 100), 0, 100);
        c[_drag] = (t, p);
        if (AppState.FanPreset != -1)
        {
            AppState.FanPreset = -1;
            Sync();
        }
        DrawChart();
    }

    private void EndDrag(object sender, PointerRoutedEventArgs e)
    {
        if (_drag < 0) return;
        _drag = -1;
        _chart.ReleasePointerCapture(e.Pointer);
        AppState.Notify();
    }

    // ---------- Sync and frame ----------

    private void Sync()
    {
        _sync = true;
        for (int i = 0; i < _checks.Count; i++) _checks[i].Opacity = i - 1 == _zone ? 1 : 0;
        UpdateZoneNotes();
        _styleTitle.Text = _zone < 0 ? "All lights" : AppState.Zones[_zone].Name;

        var fx = Target;
        _effect.SelectedItem = _effect.Items.OfType<ComboBoxItem>().FirstOrDefault(i => i.Tag is Fx f && f == fx.Effect);
        _color.Refresh();
        _color2.Refresh();
        _colorRow.Visibility = fx.UsesColor ? Visibility.Visible : Visibility.Collapsed;
        _colorRow.Label.Text = fx.Effect == Fx.Gradient ? "Colors" : "Color";
        _color2.Visibility = fx.Effect == Fx.Gradient ? Visibility.Visible : Visibility.Collapsed;
        _brightness.Value = fx.Brightness * 100;
        _brightnessRow.Visibility = fx.Effect == Fx.Off ? Visibility.Collapsed : Visibility.Visible;
        _speed.Value = fx.Speed * 100;
        _speedRow.Visibility = fx.UsesSpeed ? Visibility.Visible : Visibility.Collapsed;
        _reverse.IsOn = fx.Reverse;
        _reverseRow.Visibility = fx.Effect is Fx.RainbowWave or Fx.Gradient ? Visibility.Visible : Visibility.Collapsed;
        bool one = _zone >= 0 && AppState.Zones[_zone].CanEdit;
        _ledsRow.Visibility = one ? Visibility.Visible : Visibility.Collapsed;
        if (one) _leds.Value = AppState.Zones[_zone].Leds;

        _fanMode.Select(AppState.FanPreset);
        _fanRow.SetNote(AppState.FanPreset < 0 ? "Your own curve." : FanHelp[AppState.FanPreset]);
        _sync = false;
        DrawChart();
    }

    private void Tick(double t, double dt)
    {
        if (_lightsView.Visibility == Visibility.Visible)
        {
            foreach (var s in _strips) s.Update(t);
            return;
        }
        DrawNow();
        if (t < _nextLive) return;
        _nextLive = t + 1;
        static string Rpm(double v) => v < 50 ? "Stopped" : $"{Math.Round(v / 10) * 10:#,0} rpm";
        _live[0].Text = $"{Sensors.CpuTemp:0} °C";
        _live[1].Text = $"{Sensors.GpuTemp:0} °C";
        _live[2].Text = Rpm(Sensors.CpuFanRpm);
        _live[3].Text = Rpm(Sensors.CaseFanRpm);
        _live[4].Text = Rpm(Sensors.GpuFanRpm);
    }
}
