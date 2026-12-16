// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.UI;

namespace Orlum.App.Controls;

/// <summary>
/// The light strip picture on the Light strip page: a dark strip with one round light per LED (long strips are sampled
/// down to <see cref="MaxLights"/>) and light numbers under it. Like <see cref="LedStripPreview"/> it is an image for
/// screen readers, named by <see cref="Description"/>.
/// </summary>
public sealed partial class StripView : UserControl
{
    /// <summary>At most this many lights are drawn; longer strips are sampled.</summary>
    public const int MaxLights = 120;

    private const double NumbersHeight = 22;
    private const double Pad = 14;

    private static readonly Color Housing = Color.FromArgb(255, 0x16, 0x17, 0x1b);
    private static readonly Color HousingStroke = Color.FromArgb(0x30, 0xff, 0xff, 0xff);
    private static readonly Color Off = Color.FromArgb(255, 0x2a, 0x2c, 0x32);

    private readonly Canvas _canvas = new();
    private readonly Rectangle _bar;
    private readonly double _barHeight;
    private readonly bool _numbersShown;
    private readonly List<(Ellipse Glow, Ellipse Light, SolidColorBrush Brush, SolidColorBrush GlowBrush)> _lights = [];
    private readonly List<TextBlock> _numbers = [];
    private int _count;

    /// <param name="compact">A thinner strip without light numbers (several strips in a list).</param>
    public StripView(bool compact = false)
    {
        IsTabStop = false;
        _barHeight = compact ? 22 : 34;
        _numbersShown = !compact;
        _bar = new Rectangle { RadiusX = _barHeight / 2, RadiusY = _barHeight / 2, Height = _barHeight, StrokeThickness = 1 };
        Height = _barHeight + (compact ? 0 : NumbersHeight) + 4;
        _bar.Fill = new SolidColorBrush(Housing);
        _bar.Stroke = new SolidColorBrush(HousingStroke);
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

    /// <summary>Show one frame: one colour per light of the whole strip (black is drawn as an unlit light).</summary>
    public void SetColors(IReadOnlyList<Color> colors)
    {
        if (colors.Count != _count)
        {
            Build(colors.Count);
        }
        var n = _lights.Count;
        for (var i = 0; i < n; i++)
        {
            var c = colors[colors.Count <= MaxLights ? i : (int)((long)i * colors.Count / n)];
            var lit = c.R + c.G + c.B >= 24;
            var (glow, _, brush, glowBrush) = _lights[i];
            brush.Color = lit ? c : Off;
            glowBrush.Color = c;
            glow.Visibility = lit ? Visibility.Visible : Visibility.Collapsed;
        }
    }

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
            var glow = new Ellipse { Fill = glowBrush, Opacity = 0.24 };
            var light = new Ellipse { Fill = brush };
            _canvas.Children.Add(glow);
            _canvas.Children.Add(light);
            _lights.Add((glow, light, brush, glowBrush));
        }
        foreach (var number in _numbersShown ? Numbers(count) : [])
        {
            var t = new TextBlock { Text = number.ToString(System.Globalization.CultureInfo.CurrentCulture), FontSize = 11, Tag = number };
            ThemeBrushes.Bind(t, TextBlock.ForegroundProperty, Res.Brush.TextTertiary);
            _canvas.Children.Add(t);
            _numbers.Add(t);
        }
        Arrange();
    }

    /// <summary>Light numbers to write under the strip: 1, then every 5, 10, 20 or 50, and the last one.</summary>
    private static List<int> Numbers(int count)
    {
        var result = new List<int>();
        if (count <= 0)
        {
            return result;
        }
        var step = count <= 30 ? 5 : count <= 80 ? 10 : count <= 160 ? 20 : 50;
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
        if (w <= 0)
        {
            return;
        }
        _bar.Width = w;
        Canvas.SetTop(_bar, 2);
        var n = _lights.Count;
        if (n == 0)
        {
            return;
        }
        var step = (w - 2 * Pad) / n;
        var r = Math.Clamp(step * 0.36, 1.5, _barHeight < 30 ? 5 : 7);
        var cy = 2 + _barHeight / 2;
        for (var i = 0; i < n; i++)
        {
            var cx = Pad + (i + 0.5) * step;
            var (glow, light, _, _) = _lights[i];
            light.Width = light.Height = 2 * r;
            Canvas.SetLeft(light, cx - r);
            Canvas.SetTop(light, cy - r);
            var g = r + Math.Min(3, step * 0.25);
            glow.Width = glow.Height = 2 * g;
            Canvas.SetLeft(glow, cx - g);
            Canvas.SetTop(glow, cy - g);
        }
        // Numbers sit under the light they name (on a sampled strip, under where that light would be).
        foreach (var t in _numbers)
        {
            var number = (int)t.Tag;
            var cx = Pad + (number - 0.5) / Math.Max(1, _count) * (w - 2 * Pad);
            t.Measure(new Windows.Foundation.Size(double.PositiveInfinity, double.PositiveInfinity));
            Canvas.SetLeft(t, cx - t.DesiredSize.Width / 2);
            Canvas.SetTop(t, _barHeight + 8);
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
