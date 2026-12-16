// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Controls;
using Orlum.App.Models;
using Orlum.App.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;

namespace Orlum.App.Views.DevicePanels;

/// <summary>
/// The mouse page's picture: the mouse on a card with a small dot on each button the page lists. Pointing at a dot
/// marks the button's row (<see cref="Hovered"/>), clicking it goes to that row (<see cref="Invoked"/>), and the page
/// marks a button here while its row is pointed at or focused (<see cref="Highlight"/>). No labels: the rows beside it
/// say what each button does. The picture itself is decoration for screen readers, which use the rows.
/// </summary>
internal sealed class MousePicture : IDisposable
{
    private const double DotSize = 8;
    private const double LitSize = 12;
    private const double HaloSize = 28;
    private const double HitSize = 30;

    private readonly CatalogDevice? _device;
    private readonly double _artHeight;
    private readonly Canvas _stage = new();
    private readonly Image _image = new() { Stretch = Stretch.Uniform };
    private readonly List<Marker> _markers = [];
    private int _loads;
    private int? _lit;

    /// <param name="device">The picture to draw (the page's catalog device, with the mouse shape).</param>
    /// <param name="buttons">Every button the page lists.</param>
    /// <param name="sideButtons">Buttons under "Side buttons": they share the picture's one dot for the side grid.</param>
    /// <param name="artHeight">Height of the picture before it is scaled down to fit.</param>
    /// <param name="card">On a card (beside the button rows), or on the page itself.</param>
    public MousePicture(CatalogDevice? device, IReadOnlyCollection<int> buttons, IReadOnlyCollection<int> sideButtons, double artHeight, bool card)
    {
        _device = device;
        _artHeight = artHeight;
        var aspect = device?.AspectFor(CatalogImageRole.Hero) is > 0 and var a ? a : 1.2;
        var width = artHeight * aspect;
        _stage.Width = width;
        _stage.Height = artHeight;
        _image.Width = width;
        _image.Height = artHeight;
        AutomationProperties.SetAccessibilityView(_image, AccessibilityView.Raw);
        _stage.Children.Add(_image);

        foreach (var c in device?.Callouts ?? [])
        {
            var number = MouseWording.ButtonNumber(c.Binds ?? "");
            if (number == 0 || c.Anchor.Length < 2)
            {
                continue;
            }
            IReadOnlySet<int> covers = c.Id == "side-grid" && sideButtons.Count > 0 ? sideButtons.ToHashSet()
                : buttons.Contains(number) ? new HashSet<int> { number }
                : new HashSet<int>();
            if (covers.Count == 0 || _markers.Any(m => m.Buttons.Overlaps(covers)))
            {
                continue;
            }
            _markers.Add(AddMarker(c.Anchor[0] * width, c.Anchor[1] * artHeight, covers));
        }

        var viewbox = new Viewbox { Child = _stage, Stretch = Stretch.Uniform, StretchDirection = StretchDirection.DownOnly };
        Element = new Border
        {
            Child = viewbox,
            Padding = new Thickness(16),
            BorderThickness = new Thickness(1),
            CornerRadius = (CornerRadius)Application.Current.Resources[Res.Layout.CardCornerRadius],
            MinHeight = 160,
        };
        if (card)
        {
            ThemeBrushes.Bind(Element, Border.BackgroundProperty, Res.Brush.Card);
            ThemeBrushes.Bind(Element, Border.BorderBrushProperty, Res.Brush.CardStroke);
        }
        AutomationProperties.SetAccessibilityView(Element, AccessibilityView.Raw);
        Element.Loaded += (_, _) => Load();
        Element.ActualThemeChanged += (_, _) => Load();
        Element.Unloaded += (_, _) => _loads++;
    }

    /// <summary>The card to put on the page.</summary>
    public Border Element { get; }

    /// <summary>A dot was pointed at (its first button), or the pointer left it (null).</summary>
    public event Action<int?>? Hovered;

    /// <summary>A dot was clicked (its first button).</summary>
    public event Action<int>? Invoked;

    /// <summary>True when the picture has a dot for <paramref name="button"/>.</summary>
    public bool Shows(int button) => _markers.Any(m => m.Buttons.Contains(button));

    /// <summary>Mark the dot of <paramref name="button"/>, or none.</summary>
    public void Highlight(int? button)
    {
        if (_lit == button)
        {
            return;
        }
        _lit = button;
        foreach (var m in _markers)
        {
            var on = button is { } b && m.Buttons.Contains(b);
            m.Lit.Visibility = on ? Visibility.Visible : Visibility.Collapsed;
            m.Dot.Visibility = on ? Visibility.Collapsed : Visibility.Visible;
        }
    }

    private Marker AddMarker(double x, double y, IReadOnlySet<int> buttons)
    {
        // The lit dot: an accent dot with a soft ring, shown instead of the plain one.
        var lit = new Grid { Width = HaloSize, Height = HaloSize, Visibility = Visibility.Collapsed, IsHitTestVisible = false };
        var halo = new Ellipse { Opacity = 0.3 };
        ThemeBrushes.Bind(halo, Shape.FillProperty, Res.Brush.Accent);
        var core = new Ellipse { Width = LitSize, Height = LitSize, StrokeThickness = 2 };
        ThemeBrushes.Bind(core, Shape.FillProperty, Res.Brush.Accent);
        ThemeBrushes.Bind(core, Shape.StrokeProperty, Res.Brush.OnAccent);
        lit.Children.Add(halo);
        lit.Children.Add(core);
        Place(lit, x, y, HaloSize);
        var dot = new Ellipse { Width = DotSize, Height = DotSize, StrokeThickness = 1.5, Opacity = 0.7, IsHitTestVisible = false };
        ThemeBrushes.Bind(dot, Shape.FillProperty, Res.Brush.TextSecondary);
        ThemeBrushes.Bind(dot, Shape.StrokeProperty, Res.Brush.Card);
        Place(dot, x, y, DotSize);
        // A larger see-through target, so the dot is easy to point at.
        var hit = new Ellipse { Width = HitSize, Height = HitSize, Fill = new SolidColorBrush(Microsoft.UI.Colors.Transparent) };
        Place(hit, x, y, HitSize);
        var first = buttons.Min();
        hit.PointerEntered += (_, _) => Hovered?.Invoke(first);
        hit.PointerExited += (_, _) => Hovered?.Invoke(null);
        hit.Tapped += (_, e) =>
        {
            e.Handled = true;
            Invoked?.Invoke(first);
        };
        _stage.Children.Add(dot);
        _stage.Children.Add(lit);
        _stage.Children.Add(hit);
        return new Marker(buttons, dot, lit);
    }

    private static void Place(FrameworkElement e, double x, double y, double size)
    {
        Canvas.SetLeft(e, x - size / 2);
        Canvas.SetTop(e, y - size / 2);
    }

    /// <summary>Fetch the picture for the theme and display scale; a later call wins over an earlier one.</summary>
    private async void Load()
    {
        var ticket = ++_loads;
        if (_device is null)
        {
            return;
        }
        try
        {
            var scale = Element.XamlRoot?.RasterizationScale ?? 1;
            var source = await App.Catalog.GetImageAsync(_device, CatalogImageRole.Hero, ArtStyles.For(Element), _artHeight, scale);
            if (ticket == _loads)
            {
                _image.Source = source;
            }
        }
        catch (Exception ex)
        {
            AppLog.Error("Loading the mouse picture", ex);
        }
    }

    public void Dispose()
    {
        _loads++;
        Hovered = null;
        Invoked = null;
    }

    private sealed record Marker(IReadOnlySet<int> Buttons, Ellipse Dot, Grid Lit);
}
