// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.UI;
using Colors = Microsoft.UI.Colors;

namespace Orlum.App.Controls;

/// <summary>
/// The light strip picture on the Light strip page: a dark strip with one light per LED in its live colour, the glow it
/// throws on the wall behind it, and light numbers under it. A short strip is drawn short, with its lights spaced as
/// on a real strip; a long one fills the width with small lights side by side (more than <see cref="MaxLights"/> are
/// sampled). For screen readers it is an image named by <see cref="Description"/>.
/// </summary>
public sealed partial class StripView : UserControl
{
    /// <summary>At most this many lights are drawn; longer strips are sampled.</summary>
    public const int MaxLights = 150;

    private const double NumbersHeight = 20;
    private const double Pad = 16;
    private const double BarHeight = 40;
    private const double Wash = 14;
    private const double MaxStep = 56;
    private const int WashStops = 32;

    /// <summary>Opacity of the glow's layers, widest first.</summary>
    private static readonly double[] WashOpacity = [0.10, 0.12, 0.16];

    private static readonly Color Housing = Color.FromArgb(255, 0x16, 0x17, 0x1b);
    private static readonly Color HousingStroke = Color.FromArgb(0x30, 0xff, 0xff, 0xff);
    private static readonly Color Off = Color.FromArgb(255, 0x2e, 0x30, 0x36);

    private readonly Canvas _canvas = new();
    private readonly Rectangle _bar;
    private readonly Rectangle[] _wash;
    private readonly LinearGradientBrush _washBrush = new() { StartPoint = new Windows.Foundation.Point(0, 0.5), EndPoint = new Windows.Foundation.Point(1, 0.5) };
    private readonly List<(Rectangle Glow, Rectangle Light, SolidColorBrush Brush, SolidColorBrush GlowBrush)> _lights = [];
    private readonly List<TextBlock> _numbers = [];
    private int _count;

    public StripView()
    {
        IsTabStop = false;
        Height = Wash + BarHeight + Wash / 2 + NumbersHeight;
        // The glow on the wall: the strip's colours in a few widening layers that fade out, a cheap soft blur.
        _wash = [.. WashOpacity.Select(o => new Rectangle { Fill = _washBrush, Opacity = o })];
        for (var i = 0; i < WashStops; i++)
        {
            _washBrush.GradientStops.Add(new GradientStop { Offset = (double)i / (WashStops - 1), Color = Colors.Transparent });
        }
        _bar = new Rectangle
        {
            RadiusX = BarHeight / 2,
            RadiusY = BarHeight / 2,
            Height = BarHeight,
            StrokeThickness = 1,
            Fill = new SolidColorBrush(Housing),
            Stroke = new SolidColorBrush(HousingStroke),
        };
        foreach (var layer in _wash)
        {
            _canvas.Children.Add(layer);
        }
        _canvas.Children.Add(_bar);
        Content = _canvas;
        SizeChanged += (_, _) => Arrange();
    }

    /// <summary>Text alternative for the picture.</summary>
    public string Description
    {
        get => AutomationProperties.GetName(this);
        set => AutomationProperties.SetName(this, value);
    }

    /// <summary>Show one frame: one colour per light of the strip (black is drawn as an unlit light).</summary>
    public void SetColors(IReadOnlyList<Color> colors)
    {
        if (colors.Count != _count)
        {
            Build(colors.Count);
        }
        var n = _lights.Count;
        for (var i = 0; i < n; i++)
        {
            var c = colors[Sample(i, n, colors.Count)];
            var lit = IsLit(c);
            var (glow, _, brush, glowBrush) = _lights[i];
            brush.Color = lit ? c : Off;
            glowBrush.Color = c;
            glow.Visibility = lit ? Visibility.Visible : Visibility.Collapsed;
        }
        var stops = _washBrush.GradientStops;
        for (var i = 0; i < WashStops; i++)
        {
            var c = colors.Count == 0 ? Colors.Transparent : colors[Sample(i, WashStops, colors.Count)];
            stops[i].Color = IsLit(c) ? c : Colors.Transparent;
        }
    }

    private static bool IsLit(Color c) => c.R + c.G + c.B >= 24;

    /// <summary>The light shown at place <paramref name="i"/> of <paramref name="of"/> places along a strip of <paramref name="count"/>.</summary>
    private static int Sample(int i, int of, int count) => Math.Min(count - 1, (int)(((long)i * 2 + 1) * count / (2L * of)));

    private void Build(int count)
    {
        _count = count;
        foreach (var (glow, light, _, _) in _lights)
        {
            _canvas.Children.Remove(glow);
            _canvas.Children.Remove(light);
        }
        foreach (var t in _numbers)
        {
            _canvas.Children.Remove(t);
        }
        _lights.Clear();
        _numbers.Clear();

        var n = Math.Min(count, MaxLights);
        for (var i = 0; i < n; i++)
        {
            var brush = new SolidColorBrush(Off);
            var glowBrush = new SolidColorBrush(Off);
            var glow = new Rectangle { Fill = glowBrush, Opacity = 0.3 };
            var light = new Rectangle { Fill = brush };
            _canvas.Children.Add(glow);
            _canvas.Children.Add(light);
            _lights.Add((glow, light, brush, glowBrush));
        }
        foreach (var number in Numbers(count))
        {
            var t = new TextBlock { Text = number.ToString(System.Globalization.CultureInfo.CurrentCulture), FontSize = 11, Tag = number };
            ThemeBrushes.Bind(t, TextBlock.ForegroundProperty, Res.Brush.TextTertiary);
            _canvas.Children.Add(t);
            _numbers.Add(t);
        }
        Arrange();
    }

    /// <summary>Light numbers to write under the strip: 1, then every 5, 10, 20, 50 or 100, and the last one.</summary>
    internal static List<int> Numbers(int count)
    {
        var result = new List<int>();
        if (count <= 0)
        {
            return result;
        }
        var step = count <= 30 ? 5 : count <= 80 ? 10 : count <= 160 ? 20 : count <= 400 ? 50 : 100;
        result.Add(1);
        for (var k = step; k < count; k += step)
        {
            if (count - k >= step / 2)
            {
                result.Add(k);
            }
        }
        if (count > 1)
        {
            result.Add(count);
        }
        return result;
    }

    private void Arrange()
    {
        var w = ActualWidth;
        var n = _lights.Count;
        if (w <= 0)
        {
            return;
        }
        // A short strip keeps its real spacing and is centred; a long one fills the width.
        var stripWidth = n == 0 ? w - 2 * Wash : Math.Min(w - 2 * Wash, n * MaxStep + 2 * Pad);
        var x0 = (w - stripWidth) / 2;
        var top = Wash;
        _bar.Width = stripWidth;
        Canvas.SetLeft(_bar, x0);
        Canvas.SetTop(_bar, top);
        for (var i = 0; i < _wash.Length; i++)
        {
            var grow = Wash * (_wash.Length - i) / _wash.Length;
            var layer = _wash[i];
            layer.Width = stripWidth + 2 * grow;
            layer.Height = BarHeight + 2 * grow;
            layer.RadiusX = layer.RadiusY = layer.Height / 2;
            Canvas.SetLeft(layer, x0 - grow);
            Canvas.SetTop(layer, top - grow);
        }
        if (n == 0)
        {
            return;
        }
        var step = (stripWidth - 2 * Pad) / n;
        // Few lights: round lights with a glow. Many: small chips side by side, like a dense strip.
        var dense = step < 10;
        var lw = dense ? Math.Max(1.5, step * 0.66) : Math.Clamp(step * 0.5, 4, 18);
        var lh = dense ? 12 : lw;
        var cy = top + BarHeight / 2;
        for (var i = 0; i < n; i++)
        {
            var cx = x0 + Pad + (i + 0.5) * step;
            var (glow, light, _, _) = _lights[i];
            light.Width = lw;
            light.Height = lh;
            light.RadiusX = light.RadiusY = dense ? Math.Min(lw, lh) / 2 : lw / 2;
            Canvas.SetLeft(light, cx - lw / 2);
            Canvas.SetTop(light, cy - lh / 2);
            var gw = dense ? step : lw + Math.Min(10, step * 0.3);
            var gh = dense ? lh + 8 : gw;
            glow.Width = gw;
            glow.Height = gh;
            glow.RadiusX = glow.RadiusY = Math.Min(gw, gh) / 2;
            Canvas.SetLeft(glow, cx - gw / 2);
            Canvas.SetTop(glow, cy - gh / 2);
        }
        // Numbers sit under the light they name (on a sampled strip, under where that light would be).
        foreach (var t in _numbers)
        {
            var number = (int)t.Tag;
            var cx = x0 + Pad + (number - 0.5) / Math.Max(1, _count) * (stripWidth - 2 * Pad);
            t.Measure(new Windows.Foundation.Size(double.PositiveInfinity, double.PositiveInfinity));
            Canvas.SetLeft(t, cx - t.DesiredSize.Width / 2);
            Canvas.SetTop(t, top + BarHeight + Wash / 2 + 2);
        }
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new ImagePeer(this);

    private sealed partial class ImagePeer(StripView owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Image;

        protected override string GetClassNameCore() => nameof(StripView);

        protected override IList<AutomationPeer>? GetChildrenCore() => null;
    }
}
