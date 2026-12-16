// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;

namespace Orlum.App.Controls;

/// <summary>
/// Small building blocks shared by the code-built pages (device panels, Cooling &amp; lights): app styles, the card
/// surface, small headings, "fact" blocks in big words, the main-column-and-side-panel layout, colour swatches and
/// responsive tile grids. Everything here is plain construction: no state, no services beyond the app resources.
/// </summary>
public static class UiFactory
{
    /// <summary>Width of the side panel beside the main column.</summary>
    public const double SideWidth = 300;

    /// <summary>Narrower than this, the side panel goes under the main column.</summary>
    public const double SideBySideWidth = 760;

    /// <summary>An app style by key (<c>App.xaml</c> resources).</summary>
    public static Style S(string key) => (Style)Application.Current.Resources[key];

    /// <summary>A card: the card background and stroke with the app's corner radius.</summary>
    public static Border Surface(UIElement child, Thickness padding)
    {
        var b = new Border
        {
            Child = child,
            Padding = padding,
            BorderThickness = new Thickness(1),
            CornerRadius = (CornerRadius)Application.Current.Resources[Res.Layout.CardCornerRadius],
        };
        ThemeBrushes.Bind(b, Border.BackgroundProperty, Res.Brush.Card);
        ThemeBrushes.Bind(b, Border.BorderBrushProperty, Res.Brush.CardStroke);
        return b;
    }

    /// <summary>A small upper-case label ("BATTERY") in the tertiary text colour.</summary>
    public static TextBlock SmallLabel(string text)
    {
        var label = new TextBlock { Text = text, Style = S(Res.TextStyle.Small), FontWeight = Microsoft.UI.Text.FontWeights.SemiBold };
        ThemeBrushes.Bind(label, TextBlock.ForegroundProperty, Res.Brush.TextTertiary);
        return label;
    }

    /// <summary>A caption in the secondary text colour.</summary>
    public static TextBlock Caption(string? text = null)
    {
        var caption = new TextBlock { Style = S(Res.TextStyle.Caption) };
        if (text is not null)
        {
            caption.Text = text;
        }
        ThemeBrushes.Bind(caption, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        return caption;
    }

    /// <summary>A small label with an optional control on the right (a side-panel block's heading).</summary>
    public static Grid Heading(string text, FrameworkElement? right)
    {
        var label = SmallLabel(text);
        label.VerticalAlignment = VerticalAlignment.Center;
        var g = new Grid();
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        g.Children.Add(label);
        if (right is not null)
        {
            right.VerticalAlignment = VerticalAlignment.Center;
            Grid.SetColumn(right, 1);
            g.Children.Add(right);
        }
        return g;
    }

    /// <summary>A fact in big words: a small label, the value and a note under it.</summary>
    public static (StackPanel Block, TextBlock Value, TextBlock Note) Fact(string label)
    {
        var l = SmallLabel(label);
        AutomationProperties.SetAccessibilityView(l, AccessibilityView.Raw);
        var value = new TextBlock { Style = S(Res.TextStyle.BigNumber), TextTrimming = TextTrimming.CharacterEllipsis, Margin = new Thickness(0, 2, 0, 0) };
        var note = Caption();
        note.TextTrimming = TextTrimming.CharacterEllipsis;
        var block = new StackPanel();
        block.Children.Add(l);
        block.Children.Add(value);
        block.Children.Add(note);
        return (block, value, note);
    }

    /// <summary>Main column and side panel side by side on wide windows; stacked (main first) on narrow ones.</summary>
    public static Grid SideBySide(FrameworkElement left, FrameworkElement side)
    {
        var layout = new Grid { ColumnSpacing = 20, Margin = new Thickness(0, 16, 0, 0) };
        layout.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        layout.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(SideWidth) });
        layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        left.VerticalAlignment = VerticalAlignment.Top;
        side.VerticalAlignment = VerticalAlignment.Top;
        layout.Children.Add(left);
        layout.Children.Add(side);
        // Side by side on wide windows; on one column the main column stays right under the picture.
        void Arrange(double width)
        {
            var wide = width >= SideBySideWidth;
            layout.ColumnDefinitions[1].Width = wide ? new GridLength(SideWidth) : new GridLength(0);
            layout.ColumnSpacing = wide ? 20 : 0;
            Grid.SetColumn(side, wide ? 1 : 0);
            Grid.SetRow(left, 0);
            Grid.SetRow(side, wide ? 0 : 1);
            side.Margin = wide ? new Thickness(0) : new Thickness(0, 16, 0, 0);
        }
        layout.SizeChanged += (_, e) => Arrange(e.NewSize.Width);
        Arrange(1000);
        return layout;
    }

    /// <summary>
    /// Lay <paramref name="tiles"/> out in equal columns, as many as <paramref name="columnsFor"/> gives for the grid's
    /// width, and again whenever that number changes.
    /// </summary>
    public static void LayTiles(Grid grid, IReadOnlyList<FrameworkElement> tiles, Func<double, int> columnsFor, double initialWidth)
    {
        var columns = 0;
        void Lay(double width)
        {
            var n = Math.Max(1, columnsFor(width));
            if (n == columns)
            {
                return;
            }
            columns = n;
            grid.ColumnDefinitions.Clear();
            grid.RowDefinitions.Clear();
            for (var c = 0; c < n; c++)
            {
                grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            }
            for (var r = 0; r < (tiles.Count + n - 1) / n; r++)
            {
                grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            }
            for (var i = 0; i < tiles.Count; i++)
            {
                Grid.SetColumn(tiles[i], i % n);
                Grid.SetRow(tiles[i], i / n);
            }
        }
        foreach (var t in tiles)
        {
            if (!grid.Children.Contains(t))
            {
                grid.Children.Add(t);
            }
        }
        grid.SizeChanged += (_, e) => Lay(e.NewSize.Width);
        Lay(initialWidth);
    }

    /// <summary>A parsed <c>#rrggbb</c> colour (grey when it does not parse).</summary>
    public static Windows.UI.Color Hex(string hex) =>
        ColorUtil.TryParseHex(hex, out var r, out var g, out var b) ? Windows.UI.Color.FromArgb(255, r, g, b) : Microsoft.UI.Colors.Gray;

    /// <summary>A round colour button; its <c>Tag</c> is the colour, for <see cref="MarkSwatches"/>.</summary>
    public static Button Swatch(string name, string hex, Action onClick)
    {
        var dot = new Ellipse { Width = 24, Height = 24, Fill = new SolidColorBrush(Hex(hex)), StrokeThickness = 1 };
        ThemeBrushes.Bind(dot, Shape.StrokeProperty, Res.Brush.CardStroke);
        var b = new Button
        {
            Content = dot,
            Tag = hex,
            Padding = new Thickness(2),
            CornerRadius = new CornerRadius(16),
            BorderThickness = new Thickness(2),
            Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
        };
        AutomationProperties.SetName(b, name);
        ToolTipService.SetToolTip(b, name);
        b.Click += (_, _) => onClick();
        return b;
    }

    /// <summary>A filled round colour button (the lighting pages' quick colours).</summary>
    public static Button FlatSwatch(string name, string hex, Action onClick)
    {
        var b = new Button
        {
            Width = 28,
            Height = 28,
            Padding = new Thickness(0),
            CornerRadius = new CornerRadius(14),
            Background = new SolidColorBrush(Hex(hex)),
        };
        ThemeBrushes.Bind(b, Control.BorderBrushProperty, Res.Brush.CardStroke);
        AutomationProperties.SetName(b, name);
        ToolTipService.SetToolTip(b, name);
        b.Click += (_, _) => onClick();
        return b;
    }

    /// <summary>Ring the swatch whose colour is <paramref name="current"/> (none when null) and say "In use".</summary>
    public static void MarkSwatches(IEnumerable<Button> swatches, string? current, FrameworkElement themeRoot)
    {
        foreach (var b in swatches)
        {
            if (b.Tag is not string hex)
            {
                continue;
            }
            var on = current is not null && string.Equals(hex, current, StringComparison.OrdinalIgnoreCase);
            b.BorderBrush = on ? ThemeBrushes.Resolve(themeRoot, Res.Brush.TextPrimary) : new SolidColorBrush(Microsoft.UI.Colors.Transparent);
            AutomationProperties.SetItemStatus(b, on ? "In use" : "");
        }
    }

    /// <summary>"+": any colour from a picker, passed to <paramref name="use"/> (hex, lower-case name) by its button.</summary>
    public static Button CustomColourButton(Action<string, string> use, string action)
    {
        var picker = new ColorPicker
        {
            Color = Hex("#4aa3ff"),
            IsAlphaEnabled = false,
            IsAlphaSliderVisible = false,
            IsAlphaTextInputVisible = false,
            IsMoreButtonVisible = false,
            IsColorChannelTextInputVisible = false,
            IsHexInputVisible = true,
        };
        var flyout = new Flyout();
        var apply = new Button { Content = action, Style = S("AccentButtonStyle"), HorizontalAlignment = HorizontalAlignment.Stretch };
        apply.Click += (_, _) =>
        {
            var c = picker.Color;
            flyout.Hide();
            var hex = ColorUtil.ToHex(c.R, c.G, c.B);
            use(hex, ColorNames.Describe(hex).ToLowerInvariant());
        };
        var panel = new StackPanel { Spacing = 12 };
        panel.Children.Add(picker);
        panel.Children.Add(apply);
        flyout.Content = panel;
        var icon = new FontIcon { Glyph = "", FontSize = 12 };
        var b = new Button
        {
            Content = icon,
            Width = 32,
            Height = 32,
            Padding = new Thickness(0),
            CornerRadius = new CornerRadius(16),
            Flyout = flyout,
        };
        AutomationProperties.SetName(b, "Another colour");
        ToolTipService.SetToolTip(b, "Another colour");
        return b;
    }

    /// <summary>A slider with its value in words before it, the way Windows Settings shows volume: the content of a setting row.</summary>
    public static (StackPanel Panel, Slider Slider, TextBlock Value) ValueSlider(string name, double min, double max, double step)
    {
        var value = new TextBlock { Style = S(Res.TextStyle.Body), MinWidth = 44, TextAlignment = TextAlignment.Right, TextWrapping = TextWrapping.NoWrap, VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetAccessibilityView(value, AccessibilityView.Raw);
        var slider = new Slider
        {
            Minimum = min,
            Maximum = max,
            StepFrequency = step,
            SmallChange = step,
            LargeChange = Math.Max(step, (max - min) / 10),
            Width = 220,
            IsThumbToolTipEnabled = false,
            VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetName(slider, name);
        value.RegisterPropertyChangedCallback(TextBlock.TextProperty, (_, _) => AutomationProperties.SetItemStatus(slider, value.Text));
        var panel = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
        panel.Children.Add(value);
        panel.Children.Add(slider);
        return (panel, slider, value);
    }

    /// <summary>A label, a slider and its value text in one row (the side panels' brightness row).</summary>
    public static Grid SliderRow(string label, Slider slider, TextBlock value)
    {
        var l = new TextBlock { Text = label, Style = S(Res.TextStyle.Caption), VerticalAlignment = VerticalAlignment.Center };
        var row = new Grid { ColumnSpacing = 10 };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.Children.Add(l);
        Grid.SetColumn(slider, 1);
        row.Children.Add(slider);
        Grid.SetColumn(value, 2);
        row.Children.Add(value);
        return row;
    }
}
