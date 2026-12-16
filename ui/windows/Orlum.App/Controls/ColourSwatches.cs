// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Orlum.App.Controls;

/// <summary>
/// The app's one way to choose a colour: the quick colours (<see cref="QuickColours.Wide"/>) and a button that opens a
/// colour picker, where dragging shows the colour on the lights at once. The colour in use is ringed; one that is not
/// a quick colour fills the picker's button.
/// </summary>
public sealed partial class ColourSwatches : StackPanel
{
    private readonly List<Button> _swatches = [];
    private readonly Button _custom;
    private readonly FontIcon _plus = new() { Glyph = Glyphs.Add, FontSize = 12 };
    private readonly Microsoft.UI.Xaml.Shapes.Ellipse _customDot = new() { Width = 24, Height = 24 };
    private readonly ColorPicker _picker;
    private string? _current;
    private bool _syncing;

    public ColourSwatches()
        : this(QuickColours.Wide)
    {
    }

    /// <param name="colours">The quick colours to offer.</param>
    public ColourSwatches(IReadOnlyList<(string Name, string Hex)> colours)
    {
        Orientation = Orientation.Horizontal;
        Spacing = 4;
        foreach (var (name, hex) in colours)
        {
            var b = UiFactory.Swatch(name, hex, () => Pick(hex));
            _swatches.Add(b);
            Children.Add(b);
        }

        _picker = new ColorPicker
        {
            IsAlphaEnabled = false,
            IsAlphaSliderVisible = false,
            IsAlphaTextInputVisible = false,
            IsMoreButtonVisible = false,
            IsColorChannelTextInputVisible = false,
            IsHexInputVisible = true,
        };
        _picker.ColorChanged += (_, e) =>
        {
            if (!_syncing)
            {
                Pick(ColorUtil.ToHex(e.NewColor.R, e.NewColor.G, e.NewColor.B));
            }
        };
        var flyout = new Flyout { Content = _picker };
        flyout.Opening += (_, _) => SyncPicker();
        _custom = new Button
        {
            Content = _plus,
            Width = 32,
            Height = 32,
            Padding = new Thickness(0),
            CornerRadius = new CornerRadius(16),
            BorderThickness = new Thickness(2),
            Flyout = flyout,
        };
        AutomationProperties.SetName(_custom, "Another colour");
        ToolTipService.SetToolTip(_custom, "Another colour");
        Children.Add(_custom);
        Loaded += (_, _) => Mark();
        ActualThemeChanged += (_, _) => Mark();
    }

    /// <summary>The user chose a colour (<c>#rrggbb</c>). Raised often while the picker is dragged: throttle the work.</summary>
    public event EventHandler<string>? Picked;

    /// <summary>The colour in use, ringed; none when null.</summary>
    public string? Current
    {
        get => _current;
        set
        {
            if (!string.Equals(_current, value, StringComparison.OrdinalIgnoreCase))
            {
                _current = value;
                Mark();
            }
        }
    }

    private void Pick(string hex)
    {
        Current = hex;
        Picked?.Invoke(this, hex);
    }

    private void SyncPicker()
    {
        _syncing = true;
        _picker.Color = UiFactory.Hex(_current ?? "#ffffff");
        _syncing = false;
    }

    private void Mark()
    {
        UiFactory.MarkSwatches(_swatches, _current, this);
        var custom = _current is not null && !_swatches.Any(b => string.Equals((string?)b.Tag, _current, StringComparison.OrdinalIgnoreCase));
        if (custom)
        {
            _customDot.Fill = new SolidColorBrush(UiFactory.Hex(_current!));
        }
        _custom.Content = custom ? _customDot : _plus;
        _custom.BorderBrush = ThemeBrushes.Resolve(this, custom ? Res.Brush.TextPrimary : Res.Brush.CardStroke);
        AutomationProperties.SetItemStatus(_custom, custom ? $"In use, {ColorNames.Describe(_current!)}" : "");
    }
}
