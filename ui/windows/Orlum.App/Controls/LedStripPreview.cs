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
/// A light strip preview: one small light per LED (sampled down to <see cref="MaxLights"/>) in a dark well, like the
/// design's strip rows. It is an approximation of the desired state (design D7). For screen readers it is an image
/// whose name is <see cref="Description"/> ("Preview: 60 lights, red"); colours update without announcements.
/// </summary>
public sealed partial class LedStripPreview : UserControl
{
    /// <summary>At most this many lights are drawn; longer strips are sampled.</summary>
    public const int MaxLights = 60;

    private readonly Grid _grid = new() { ColumnSpacing = 2 };
    private readonly List<SolidColorBrush> _brushes = [];

    public LedStripPreview()
    {
        IsTabStop = false;
        Height = 22;
        var well = new Border
        {
            Child = _grid,
            CornerRadius = new CornerRadius(6),
            Padding = new Thickness(6, 5, 6, 5),
        };
        ThemeBrushes.Bind(well, Border.BackgroundProperty, Res.Brush.Well);
        Content = well;
    }

    /// <summary>Text alternative for the preview.</summary>
    public string Description
    {
        get => AutomationProperties.GetName(this);
        set => AutomationProperties.SetName(this, value);
    }

    /// <summary>Show one frame: one colour per light.</summary>
    /// <summary>
    /// Draw the colours as one continuous gradient instead of a row of separate lights (style swatches: the look,
    /// not the number of lights).
    /// </summary>
    public bool IsSmooth { get; set; }

    private Rectangle? _smooth;
    private LinearGradientBrush? _gradient;

    public void SetColors(IReadOnlyList<Color> colors)
    {
        if (IsSmooth)
        {
            SetSmooth(colors);
            return;
        }
        var n = Math.Min(colors.Count, MaxLights);
        if (n != _brushes.Count)
        {
            _grid.Children.Clear();
            _grid.ColumnDefinitions.Clear();
            _brushes.Clear();
            for (var i = 0; i < n; i++)
            {
                _grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                var brush = new SolidColorBrush();
                _brushes.Add(brush);
                var r = new Rectangle { Fill = brush, RadiusX = 2, RadiusY = 2 };
                Grid.SetColumn(r, i);
                _grid.Children.Add(r);
            }
        }
        var off = (Color)Application.Current.Resources[Res.Color.LedOff];
        for (var i = 0; i < n; i++)
        {
            var c = colors[colors.Count <= MaxLights ? i : (int)((long)i * colors.Count / n)];
            _brushes[i].Color = c.R + c.G + c.B < 24 ? off : c;
        }
    }

    private void SetSmooth(IReadOnlyList<Color> colors)
    {
        if (_smooth is null)
        {
            _grid.Children.Clear();
            _grid.ColumnDefinitions.Clear();
            _brushes.Clear();
            _gradient = new LinearGradientBrush { StartPoint = new Windows.Foundation.Point(0, 0.5), EndPoint = new Windows.Foundation.Point(1, 0.5) };
            _smooth = new Rectangle { Fill = _gradient, RadiusX = 4, RadiusY = 4 };
            _grid.Children.Add(_smooth);
            if (Content is Border well)
            {
                well.Padding = new Thickness(0);
                well.Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent);
            }
        }
        var off = (Color)Application.Current.Resources[Res.Color.LedOff];
        var stops = _gradient!.GradientStops;
        var n = Math.Max(1, colors.Count);
        if (stops.Count != n)
        {
            stops.Clear();
            for (var i = 0; i < n; i++)
            {
                stops.Add(new GradientStop { Offset = n == 1 ? 0 : (double)i / (n - 1) });
            }
        }
        for (var i = 0; i < n; i++)
        {
            var c = colors.Count == 0 ? off : colors[i];
            stops[i].Color = c.R + c.G + c.B < 24 ? off : c;
        }
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new ImagePeer(this);

    private sealed partial class ImagePeer(LedStripPreview owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Image;

        protected override string GetClassNameCore() => nameof(LedStripPreview);

        protected override IList<AutomationPeer>? GetChildrenCore() => null;
    }
}
