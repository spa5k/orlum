// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;
using Orlum.App.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Automation.Provider;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;

namespace Orlum.App.Controls;

/// <summary>
/// A small time-series chart drawn with plain XAML shapes (grid lines, a soft area, the line and a dot at Now; no chart
/// library, no animations). Colours come from the app's theme brushes, so light, dark and contrast themes work. With
/// <see cref="FitToHistory"/> the time axis covers only the history there is (whole minutes, up to
/// <see cref="WindowSeconds"/>), so a chart soon after the app opened is not a sliver at the right edge. Keyboard
/// focusable, with a UI Automation <see cref="IValueProvider"/> text alternative (<see cref="SummaryText"/>). Updates
/// never raise announcements.
/// </summary>
public sealed partial class ReadingChart : UserControl
{
    private const double MinPlotHeight = 84.0;
    private const double DefaultChartHeight = 132.0;

    private readonly Canvas _canvas = new();
    private SensorWindow _window = new([], null, null, null);
    private double _minBound;
    private double _maxBound = 100.0;
    private bool _autoExpandMax;
    private bool _autoShrinkMin;
    private double _expandStep = 10.0;
    private double _hardMax = 10000.0;
    private string _axisSuffix = "";
    private string _accessibleName = "Reading chart";
    private string _summaryText = "Waiting for reading";

    public ReadingChart()
    {
        IsTabStop = true;
        UseSystemFocusVisuals = true;
        FocusVisualMargin = new Thickness(-2);
        HorizontalAlignment = HorizontalAlignment.Stretch;
        MinHeight = DefaultChartHeight;
        Height = DefaultChartHeight;
        Content = _canvas;

        SizeChanged += (_, _) => Redraw();
        ActualThemeChanged += (_, _) => Redraw();
        Loaded += (_, _) => Redraw();
    }

    /// <summary>Length of the plotted window in seconds (60 unless set; the window passed to <see cref="Update"/> must match).</summary>
    public double WindowSeconds { get; set; } = SensorHistory.WindowSeconds;

    /// <summary>Show only the history there is (whole minutes) instead of the whole window.</summary>
    public bool FitToHistory { get; set; }

    /// <summary>Seconds the time axis covers now (see <see cref="FitToHistory"/>).</summary>
    public double ShownSeconds => FitToHistory && _window.Points.Count > 0
        ? ReadingWords.ChartSpan(_window.Points[0].OffsetSeconds, WindowSeconds)
        : WindowSeconds;

    /// <summary>Accessible name of the chart (e.g. "Processor load chart").</summary>
    public string AccessibleName
    {
        get => _accessibleName;
        set
        {
            _accessibleName = value;
            AutomationProperties.SetName(this, value);
        }
    }

    /// <summary>Plain-language summary exposed via UI Automation <see cref="IValueProvider"/>.</summary>
    public string SummaryText
    {
        get => _summaryText;
        private set => _summaryText = value;
    }

    /// <summary>Configure the Y-axis bounds and label suffix before plotting.</summary>
    public void ConfigureAxis(
        double minBound,
        double maxBound,
        string axisSuffix,
        bool autoExpandMax = false,
        bool autoShrinkMin = false,
        double expandStep = 10.0,
        double hardMax = 10000.0)
    {
        _minBound = minBound;
        _maxBound = maxBound;
        _axisSuffix = axisSuffix;
        _autoExpandMax = autoExpandMax;
        _autoShrinkMin = autoShrinkMin;
        _expandStep = Math.Max(1.0, expandStep);
        _hardMax = hardMax;
        Redraw();
    }

    /// <summary>Update the plotted window and text alternative without triggering animations or announcements.</summary>
    public void Update(SensorWindow window, string summaryText)
    {
        _window = window;
        SummaryText = summaryText;
        Redraw();
    }

    /// <summary>Redraw the chart immediately using current theme brushes and dimensions.</summary>
    public void Redraw()
    {
        _canvas.Children.Clear();
        var w = ActualWidth;
        if (w < 60)
        {
            return;
        }

        var res = Application.Current.Resources;
        var smallStyle = (Style)res[Res.TextStyle.Small];
        var dividerBrush = ThemeBrushes.Resolve(this, Res.Brush.Divider);
        var accentBrush = ThemeBrushes.Resolve(this, Res.Brush.Accent);
        var accentSoftBrush = ThemeBrushes.Resolve(this, Res.Brush.AccentSoft);
        var solidBrush = ThemeBrushes.Resolve(this, Res.Brush.Solid);

        var (yMin, yMax) = ComputeAxisRange();
        var yMid = yMin + (yMax - yMin) / 2.0;
        var yLabels = new[]
        {
            MakeAxisText(FormatAxis(yMax), smallStyle),
            MakeAxisText(FormatAxis(yMid), smallStyle),
            MakeAxisText(FormatAxis(yMin), smallStyle),
        };
        var shown = ShownSeconds;
        var hidden = WindowSeconds - shown;
        var minutes = (int)Math.Round(shown / 60.0);
        // A chart that has less history than its window starts at the first reading.
        var agoLabel = MakeAxisText(hidden > 1 ? "First reading" : minutes <= 1 ? "1 minute ago" : $"{minutes} minutes ago", smallStyle);
        var nowLabel = MakeAxisText("Now", smallStyle);

        var inf = new Size(double.PositiveInfinity, double.PositiveInfinity);
        double maxYLabelWidth = 0;
        double yLabelHeight = 16;
        foreach (var label in yLabels)
        {
            label.Measure(inf);
            maxYLabelWidth = Math.Max(maxYLabelWidth, label.DesiredSize.Width);
            yLabelHeight = Math.Max(yLabelHeight, label.DesiredSize.Height);
        }
        agoLabel.Measure(inf);
        nowLabel.Measure(inf);

        var left = Math.Max(36.0, Math.Ceiling(maxYLabelWidth) + 8.0);
        var top = Math.Max(8.0, Math.Ceiling(yLabelHeight / 2.0) + 2.0);
        var bottom = Math.Max(20.0, Math.Ceiling(Math.Max(agoLabel.DesiredSize.Height, nowLabel.DesiredSize.Height)) + 6.0);
        var desiredHeight = Math.Max(DefaultChartHeight, MinPlotHeight + top + bottom);
        if (Math.Abs(Height - desiredHeight) > 0.5)
        {
            Height = desiredHeight;
        }

        var h = ActualHeight > 0 ? ActualHeight : desiredHeight;
        var plotH = Math.Max(20.0, h - top - bottom);
        var plotW = Math.Max(20.0, w - left - 4.0);

        double Y(double v)
        {
            var span = Math.Max(1e-6, yMax - yMin);
            var frac = (Math.Clamp(v, yMin, yMax) - yMin) / span;
            return top + (1.0 - frac) * plotH;
        }

        double X(double offsetSeconds) =>
            left + plotW * Math.Clamp((offsetSeconds - hidden) / shown, 0.0, 1.0);

        // Horizontal grid lines and Y-axis labels (top = max, middle = mid, bottom = min).
        var gridValues = new[] { yMax, yMid, yMin };
        for (var i = 0; i < 3; i++)
        {
            var y = Math.Round(Y(gridValues[i])) + 0.5;
            _canvas.Children.Add(new Line
            {
                X1 = left,
                X2 = left + plotW,
                Y1 = y,
                Y2 = y,
                Stroke = dividerBrush,
                StrokeThickness = 1,
            });
            var label = yLabels[i];
            label.Width = left - 8.0;
            label.TextAlignment = TextAlignment.Right;
            Canvas.SetLeft(label, 0);
            Canvas.SetTop(label, Math.Max(0, y - label.DesiredSize.Height / 2.0));
            _canvas.Children.Add(label);
        }

        // X-axis labels ("2 minutes ago" and "Now"). Hide the first only if the labels would collide.
        var xLabelTop = top + plotH + 4.0;
        var nowX = Math.Max(left, left + plotW - nowLabel.DesiredSize.Width);
        // "First reading" stands under the first point (the line starts there when history is only seconds old).
        var agoX = hidden > 1 && _window.Points.Count > 0 ? Math.Max(left, X(_window.Points[0].OffsetSeconds)) : left;
        if (agoX + agoLabel.DesiredSize.Width + 8.0 <= nowX)
        {
            Canvas.SetLeft(agoLabel, agoX);
            Canvas.SetTop(agoLabel, xLabelTop);
            _canvas.Children.Add(agoLabel);
        }
        Canvas.SetLeft(nowLabel, nowX);
        Canvas.SetTop(nowLabel, xLabelTop);
        _canvas.Children.Add(nowLabel);

        var pts = _window.Points;
        if (pts.Count == 0)
        {
            var waiting = MakeAxisText("Waiting for a reading", smallStyle);
            waiting.Measure(inf);
            Canvas.SetLeft(waiting, left + Math.Max(0, (plotW - waiting.DesiredSize.Width) / 2.0));
            Canvas.SetTop(waiting, top + Math.Max(0, (plotH - waiting.DesiredSize.Height) / 2.0));
            _canvas.Children.Add(waiting);
            return;
        }

        if (pts.Count >= 2)
        {
            var baselineY = Y(yMin);
            var area = new Polygon { Fill = accentSoftBrush };
            var line = new Polyline
            {
                Stroke = accentBrush,
                StrokeThickness = 1.75,
                StrokeLineJoin = PenLineJoin.Round,
                StrokeStartLineCap = PenLineCap.Round,
                StrokeEndLineCap = PenLineCap.Round,
            };

            area.Points.Add(new Point(X(pts[0].OffsetSeconds), baselineY));
            foreach (var p in pts)
            {
                var pt = new Point(X(p.OffsetSeconds), Y(p.Value));
                line.Points.Add(pt);
                area.Points.Add(pt);
            }
            area.Points.Add(new Point(X(pts[^1].OffsetSeconds), baselineY));

            _canvas.Children.Add(area);
            _canvas.Children.Add(line);
        }

        // Current value dot at the right-most sample.
        var last = pts[^1];
        var dot = new Ellipse
        {
            Width = 7,
            Height = 7,
            Fill = accentBrush,
            Stroke = solidBrush,
            StrokeThickness = 1.5,
        };
        Canvas.SetLeft(dot, X(last.OffsetSeconds) - 3.5);
        Canvas.SetTop(dot, Y(last.Value) - 3.5);
        _canvas.Children.Add(dot);
    }

    private (double Min, double Max) ComputeAxisRange()
    {
        var min = _minBound;
        var max = _maxBound;
        if (_window.Min is { } obsMin && _autoShrinkMin && obsMin < min)
        {
            min = Math.Max(0.0, Math.Floor(obsMin / _expandStep) * _expandStep);
        }
        if (_window.Max is { } obsMax && _autoExpandMax && obsMax > max)
        {
            max = Math.Min(_hardMax, Math.Ceiling(obsMax / _expandStep) * _expandStep);
        }
        if (max <= min)
        {
            max = min + _expandStep;
        }
        return (min, max);
    }

    private string FormatAxis(double v) =>
        $"{Math.Round(v).ToString("0", CultureInfo.InvariantCulture)}{_axisSuffix}";

    private static TextBlock MakeAxisText(string text, Style style)
    {
        var tb = new TextBlock { Text = text, Style = style };
        AutomationProperties.SetAccessibilityView(tb, AccessibilityView.Raw);
        return tb;
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new ReadingChartPeer(this);

    /// <summary>
    /// Automation peer exposing the chart as a focusable control with <see cref="IValueProvider"/> so screen readers
    /// read the current reading and its range on demand without announcing every periodic tick.
    /// </summary>
    private sealed partial class ReadingChartPeer(ReadingChart owner) : FrameworkElementAutomationPeer(owner), IValueProvider
    {
        private ReadingChart Chart => (ReadingChart)Owner;

        public bool IsReadOnly => true;

        public string Value => Chart.SummaryText;

        public void SetValue(string value) => throw new InvalidOperationException("Reading charts are read-only.");

        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Custom;

        protected override string GetClassNameCore() => nameof(ReadingChart);

        protected override string GetLocalizedControlTypeCore() => "chart";

        protected override string GetNameCore() =>
            string.IsNullOrWhiteSpace(Chart.AccessibleName) ? Chart.SummaryText : Chart.AccessibleName;

        protected override bool IsControlElementCore() => true;

        protected override bool IsContentElementCore() => true;

        protected override object? GetPatternCore(PatternInterface patternInterface) =>
            patternInterface == PatternInterface.Value ? this : base.GetPatternCore(patternInterface);

        protected override IList<AutomationPeer> GetChildrenCore() => [];
    }
}
