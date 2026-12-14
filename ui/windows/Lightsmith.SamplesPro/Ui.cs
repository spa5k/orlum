// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Globalization;
using Microsoft.UI;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using Microsoft.UI.Xaml.Shapes;
using Windows.UI;
using XPath = Microsoft.UI.Xaml.Shapes.Path;

namespace Lightsmith.SamplesPro;

/// <summary>
/// The palette. Neutral chrome, one accent, and three status colours. Everything custom-drawn
/// reads its colours from here so light and dark stay in step.
/// </summary>
public static class Pal
{
    public static bool Dark = true;

    private static Color C(uint v) => Color.FromArgb((byte)(v >> 24), (byte)(v >> 16), (byte)(v >> 8), (byte)v);
    private static Color Pick(uint dark, uint light) => C(Dark ? dark : light);

    public static Color Text => Pick(0xFFFFFFFF, 0xE4000000);
    public static Color Text2 => Pick(0xC5FFFFFF, 0x9E000000);
    public static Color Text3 => Pick(0x87FFFFFF, 0x72000000);

    public static Color Card => Pick(0x0DFFFFFF, 0xB3FFFFFF);
    public static Color CardStroke => Pick(0x14FFFFFF, 0x12000000);
    public static Color Divider => Pick(0x12FFFFFF, 0x0D000000);
    public static Color Hover => Pick(0x0BFFFFFF, 0x08000000);
    public static Color Inset => Pick(0x12FFFFFF, 0x0C000000);
    public static Color Raised => Pick(0x1FFFFFFF, 0xFFFFFFFF);

    public static Color Accent => Pick(0xFF7AA7F2, 0xFF2F6BD9);
    public static Color AccentSoft => Pick(0x2E7AA7F2, 0x1A2F6BD9);
    public static Color OnAccent => Pick(0xFF0B1B36, 0xFFFFFFFF);

    public static Color Good => Pick(0xFF6CCB5F, 0xFF0F7B0F);
    public static Color Warn => Pick(0xFFF2C661, 0xFF9D5D00);
    public static Color Bad => Pick(0xFFFF99A4, 0xFFC42B1C);

    // Device illustrations: opaque neutrals so overlapping parts stay clean.
    public static Color Ill => Pick(0xFF3A3A3A, 0xFFFFFFFF);
    public static Color IllPart => Pick(0xFF464646, 0xFFF4F4F4);
    public static Color IllHover => Pick(0xFF555555, 0xFFE9E9E9);
    public static Color IllStroke => Pick(0xFF707070, 0xFFB4B4B4);

    // Lights: what an unlit LED looks like, and the hairline that keeps pale colours visible.
    public static Color LedOff => Pick(0xFF3C3C3C, 0xFFDCDCDC);
    public static Color LedStroke => Pick(0x00000000, 0x38000000);

    // Light strips are previewed in a dark well in both themes, the way they look inside a PC.
    public static Color Well => Pick(0x47000000, 0xFF2D2F33);
    public static Color WellOff => Pick(0xFF3C3C3C, 0xFF4C4F54);

    public static Color Mix(Color a, Color b, double t)
    {
        t = Math.Clamp(t, 0, 1);
        return Color.FromArgb(
            (byte)(a.A + (b.A - a.A) * t),
            (byte)(a.R + (b.R - a.R) * t),
            (byte)(a.G + (b.G - a.G) * t),
            (byte)(a.B + (b.B - a.B) * t));
    }

    /// <summary>A light colour at a given strength (0 = off, 1 = full).</summary>
    public static Color Lit(Color c, double strength) => Mix(LedOff, c, strength);

    public static Color Hsv(double h, double s, double v)
    {
        h = ((h % 360) + 360) % 360;
        double c = v * s, x = c * (1 - Math.Abs(h / 60 % 2 - 1)), m = v - c;
        (double r, double g, double b) = h switch
        {
            < 60 => (c, x, 0d),
            < 120 => (x, c, 0d),
            < 180 => (0d, c, x),
            < 240 => (0d, x, c),
            < 300 => (x, 0d, c),
            _ => (c, 0d, x),
        };
        return Color.FromArgb(255, (byte)((r + m) * 255), (byte)((g + m) * 255), (byte)((b + m) * 255));
    }
}

/// <summary>Small building blocks shared by every screen: type, cards, rows, layout.</summary>
public static class Ui
{
    public static readonly FontFamily Display = new("Segoe UI Variable Display");

    public static SolidColorBrush B(Color c) => new(c);

    public static TextBlock T(string text, double size = 14, Color? color = null, bool semi = false, bool wrap = false) => new()
    {
        Text = text,
        FontSize = size,
        Foreground = B(color ?? Pal.Text),
        FontWeight = semi ? FontWeights.SemiBold : FontWeights.Normal,
        TextWrapping = wrap ? TextWrapping.Wrap : TextWrapping.NoWrap,
        TextTrimming = wrap ? TextTrimming.None : TextTrimming.CharacterEllipsis,
        VerticalAlignment = VerticalAlignment.Center,
    };

    public static FontIcon Icon(string glyph, double size = 16, Color? color = null) => new()
    {
        Glyph = glyph,
        FontSize = size,
        Foreground = B(color ?? Pal.Text),
        VerticalAlignment = VerticalAlignment.Center,
    };

    public static StackPanel V(double spacing, params UIElement[] kids)
    {
        var p = new StackPanel { Spacing = spacing };
        foreach (var k in kids) p.Children.Add(k);
        return p;
    }

    public static StackPanel H(double spacing, params UIElement[] kids)
    {
        var p = new StackPanel { Spacing = spacing, Orientation = Orientation.Horizontal };
        foreach (var k in kids) p.Children.Add(k);
        return p;
    }

    /// <summary>A grid from a column spec such as "A,*,120" (A = auto).</summary>
    public static Grid G(string cols, double gap = 0, params FrameworkElement[] kids)
    {
        var g = new Grid { ColumnSpacing = gap };
        foreach (var c in cols.Split(','))
        {
            GridLength w = c == "A" ? GridLength.Auto
                : c.EndsWith('*') ? new GridLength(c.Length == 1 ? 1 : double.Parse(c[..^1], CultureInfo.InvariantCulture), GridUnitType.Star)
                : new GridLength(double.Parse(c, CultureInfo.InvariantCulture));
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = w });
        }
        for (int i = 0; i < kids.Length; i++)
        {
            Grid.SetColumn(kids[i], i);
            g.Children.Add(kids[i]);
        }
        return g;
    }

    public static T At<T>(this T el, int col, int row = 0, int colSpan = 1) where T : FrameworkElement
    {
        Grid.SetColumn(el, col);
        Grid.SetRow(el, row);
        if (colSpan > 1) Grid.SetColumnSpan(el, colSpan);
        return el;
    }

    public static T Mar<T>(this T el, double l, double t = 0, double r = 0, double b = 0) where T : FrameworkElement
    {
        el.Margin = new Thickness(l, t, r, b);
        return el;
    }

    public static T Right<T>(this T el) where T : FrameworkElement
    {
        el.HorizontalAlignment = HorizontalAlignment.Right;
        return el;
    }

    public static T Mid<T>(this T el) where T : FrameworkElement
    {
        el.VerticalAlignment = VerticalAlignment.Center;
        return el;
    }

    public static Border Card(UIElement child, double pad = 20) => new()
    {
        Child = child,
        Background = B(Pal.Card),
        BorderBrush = B(Pal.CardStroke),
        BorderThickness = new Thickness(1),
        CornerRadius = new CornerRadius(8),
        Padding = new Thickness(pad),
    };

    public static Border Divider() => new() { Height = 1, Background = B(Pal.Divider) };

    /// <summary>A card of setting rows separated by hairlines, like Windows Settings.</summary>
    public static Border Rows(params FrameworkElement[] rows)
    {
        var p = new StackPanel();
        for (int i = 0; i < rows.Length; i++)
        {
            if (i > 0) p.Children.Add(Divider());
            p.Children.Add(rows[i]);
        }
        return Card(p, 0);
    }

    /// <summary>Section heading with an optional one-line explanation.</summary>
    public static FrameworkElement Section(string title, string? caption = null, FrameworkElement? right = null)
    {
        var text = V(2, T(title, 16, semi: true));
        if (caption != null) text.Children.Add(T(caption, 13, Pal.Text2, wrap: true));
        var g = G("*,A", 16, text);
        if (right != null) g.Children.Add(right.At(1).Mid());
        g.Margin = new Thickness(0, 32, 0, 12);
        return g;
    }

    /// <summary>Card title used inside a card.</summary>
    public static TextBlock Label(string text) => T(text, 13, Pal.Text2);

    public static ToggleSwitch Toggle(bool on, Action<bool> changed)
    {
        var t = new ToggleSwitch { IsOn = on, OnContent = "", OffContent = "", MinWidth = 0, Margin = new Thickness(0, 0, -10, 0) };
        t.Toggled += (_, _) => changed(t.IsOn);
        return t;
    }

    public static Slider Slide(double min, double max, double value, Action<double> changed, double width = 200, double step = 1)
    {
        var s = new Slider { Minimum = min, Maximum = max, StepFrequency = step, Value = value, Width = width, IsThumbToolTipEnabled = false, VerticalAlignment = VerticalAlignment.Center };
        s.ValueChanged += (_, e) => changed(e.NewValue);
        return s;
    }

    /// <summary>A slider with its current value written to the left of it.</summary>
    public static StackPanel SlideWithValue(double min, double max, double value, Func<double, string> format, Action<double> changed, double width = 200)
    {
        var label = T(format(value), 13, Pal.Text2);
        label.Width = 44;
        label.TextAlignment = TextAlignment.Right;
        var s = Slide(min, max, value, v => { label.Text = format(v); changed(v); }, width);
        return H(12, label, s);
    }

    public static ComboBox Combo(string[] items, int selected, Action<int> changed, double width = 220)
    {
        var c = new ComboBox { Width = width, VerticalAlignment = VerticalAlignment.Center };
        foreach (var i in items) c.Items.Add(i);
        c.SelectedIndex = selected;
        c.SelectionChanged += (_, _) => { if (c.SelectedIndex >= 0) changed(c.SelectedIndex); };
        return c;
    }

    public static Ellipse Dot(Color c, double size = 8) => new() { Width = size, Height = size, Fill = B(c), VerticalAlignment = VerticalAlignment.Center };

    /// <summary>A small neutral battery glyph with the percentage next to it.</summary>
    public static StackPanel Battery(int pct, double textSize = 13)
    {
        var shell = new Border { Width = 23, Height = 12, CornerRadius = new CornerRadius(3.5), BorderBrush = B(Pal.Text2), BorderThickness = new Thickness(1), HorizontalAlignment = HorizontalAlignment.Left };
        var fill = new Border
        {
            Width = Math.Max(2, 17 * pct / 100.0), Height = 6, CornerRadius = new CornerRadius(1.5), Margin = new Thickness(3, 0, 0, 0),
            Background = B(pct <= 20 ? Pal.Bad : Pal.Text2), HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Center,
        };
        var nub = new Border { Width = 2, Height = 5, CornerRadius = new CornerRadius(0, 1, 1, 0), Background = B(Pal.Text2), HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Center };
        var g = new Grid { Width = 26, Height = 12, VerticalAlignment = VerticalAlignment.Center };
        g.Children.Add(shell);
        g.Children.Add(fill);
        g.Children.Add(nub);
        return H(8, g, T($"{pct}%", textSize));
    }

    /// <summary>A thin neutral track with a filled part, for batteries, fans and levels.</summary>
    public static (Grid Root, Border Fill) Bar(double fraction, double width, Color? color = null, double height = 4)
    {
        var track = new Border { Height = height, CornerRadius = new CornerRadius(height / 2), Background = B(Pal.Inset) };
        var fill = new Border { Height = height, CornerRadius = new CornerRadius(height / 2), Background = B(color ?? Pal.Accent), HorizontalAlignment = HorizontalAlignment.Left, Width = Math.Clamp(fraction, 0, 1) * width };
        var g = new Grid { Width = width, VerticalAlignment = VerticalAlignment.Center };
        g.Children.Add(track);
        g.Children.Add(fill);
        return (g, fill);
    }

    /// <summary>Hover feedback and a click action for a custom surface.</summary>
    public static void Clickable(Border b, Action click, Func<Color>? normal = null, Func<Color>? hover = null)
    {
        normal ??= () => Colors.Transparent;
        hover ??= () => Pal.Hover;
        b.Background = B(normal());
        b.PointerEntered += (_, _) => b.Background = B(hover());
        b.PointerExited += (_, _) => b.Background = B(normal());
        b.Tapped += (_, _) => click();
    }

    public static XPath Shape(string data, Color? fill, Color? stroke = null, double thickness = 1.5)
    {
        var p = (XPath)XamlReader.Load($"<Path xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' Data='{data}'/>");
        if (fill is { } f) p.Fill = B(f);
        if (stroke is { } s)
        {
            p.Stroke = B(s);
            p.StrokeThickness = thickness;
            p.StrokeLineJoin = PenLineJoin.Round;
            p.StrokeStartLineCap = PenLineCap.Round;
            p.StrokeEndLineCap = PenLineCap.Round;
        }
        return p;
    }

    public static Rectangle Rect(double x, double y, double w, double h, double r, Color? fill, Color? stroke = null, double thickness = 1.5)
    {
        var e = new Rectangle { Width = w, Height = h, RadiusX = r, RadiusY = r };
        if (fill is { } f) e.Fill = B(f);
        if (stroke is { } s) { e.Stroke = B(s); e.StrokeThickness = thickness; }
        Canvas.SetLeft(e, x);
        Canvas.SetTop(e, y);
        return e;
    }

    /// <summary>The only page transition: a short fade with a few pixels of rise.</summary>
    public static void Enter(FrameworkElement el)
    {
        var move = new TranslateTransform { Y = 8 };
        el.RenderTransform = move;
        el.Opacity = 0;
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        var fade = new DoubleAnimation { From = 0, To = 1, Duration = TimeSpan.FromMilliseconds(180) };
        var rise = new DoubleAnimation { From = 8, To = 0, Duration = TimeSpan.FromMilliseconds(220), EasingFunction = ease };
        Storyboard.SetTarget(fade, el);
        Storyboard.SetTargetProperty(fade, "Opacity");
        Storyboard.SetTarget(rise, move);
        Storyboard.SetTargetProperty(rise, "Y");
        var sb = new Storyboard();
        sb.Children.Add(fade);
        sb.Children.Add(rise);
        sb.Begin();
    }
}

/// <summary>One setting: a title, an optional explanation, and a control on the right.</summary>
public sealed class RowView : Grid
{
    public TextBlock TitleText { get; }
    public TextBlock DescText { get; }

    public RowView(string title, string? desc, FrameworkElement? right, string? glyph = null, double minHeight = 64)
    {
        Padding = new Thickness(20, 10, 20, 10);
        MinHeight = minHeight;
        ColumnSpacing = 16;
        ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        TitleText = Ui.T(title);
        DescText = Ui.T(desc ?? "", 12, Pal.Text2, wrap: true);
        DescText.Visibility = desc == null ? Visibility.Collapsed : Visibility.Visible;
        var text = Ui.V(2, TitleText, DescText);
        text.VerticalAlignment = VerticalAlignment.Center;

        if (glyph != null)
        {
            Children.Add(Ui.Icon(glyph, 18, Pal.Text2));
            Children.Add(text.At(1));
        }
        else
        {
            Children.Add(text.At(0, 0, 2));
        }
        if (right != null) Children.Add(right.At(2).Mid());
    }

    public void SetDesc(string text)
    {
        DescText.Text = text;
        DescText.Visibility = Visibility.Visible;
    }
}

/// <summary>A quiet segmented choice: one of a few options, shown side by side.</summary>
public sealed class Segmented : Grid
{
    private readonly List<Border> _segs = [];
    private readonly List<TextBlock> _labels = [];

    public int Selected { get; private set; }
    public event Action<int>? Changed;

    public Segmented(string[] labels, int selected, bool stretch = false)
    {
        var shell = new Border { Background = Ui.B(Pal.Inset), CornerRadius = new CornerRadius(7), Padding = new Thickness(3) };
        Children.Add(shell);
        HorizontalAlignment = stretch ? HorizontalAlignment.Stretch : HorizontalAlignment.Left;
        VerticalAlignment = VerticalAlignment.Center;

        var g = new Grid { ColumnSpacing = 2 };
        for (int i = 0; i < labels.Length; i++)
        {
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = stretch ? new GridLength(1, GridUnitType.Star) : GridLength.Auto });
            var t = Ui.T(labels[i], 13);
            t.HorizontalAlignment = HorizontalAlignment.Center;
            var b = new Border { CornerRadius = new CornerRadius(5), Padding = stretch ? new Thickness(4, 5, 4, 6) : new Thickness(14, 5, 14, 6), Child = t, BorderThickness = new Thickness(1), Background = Ui.B(Colors.Transparent) };
            int idx = i;
            b.Tapped += (_, _) =>
            {
                if (idx == Selected) return;
                Select(idx);
                Changed?.Invoke(idx);
            };
            b.PointerEntered += (_, _) => { if (idx != Selected) b.Background = Ui.B(Pal.Hover); };
            b.PointerExited += (_, _) => { if (idx != Selected) b.Background = Ui.B(Colors.Transparent); };
            Grid.SetColumn(b, i);
            g.Children.Add(b);
            _segs.Add(b);
            _labels.Add(t);
        }
        shell.Child = g;
        Select(selected);
    }

    public void Select(int index)
    {
        Selected = index;
        for (int i = 0; i < _segs.Count; i++)
        {
            bool on = i == index;
            _segs[i].Background = Ui.B(on ? Pal.Raised : Colors.Transparent);
            _segs[i].BorderBrush = Ui.B(on ? Pal.CardStroke : Colors.Transparent);
            _labels[i].Foreground = Ui.B(on ? Pal.Text : Pal.Text2);
            _labels[i].FontWeight = on ? FontWeights.SemiBold : FontWeights.Normal;
        }
    }
}

/// <summary>A short row of named colours plus a "more colours" picker.</summary>
public sealed class SwatchPicker : StackPanel
{
    public static readonly (string Name, Color Color)[] Swatches =
    [
        ("Soft white", Color.FromArgb(255, 0xFF, 0xF1, 0xDC)),
        ("Warm amber", Color.FromArgb(255, 0xFF, 0xB0, 0x5C)),
        ("Red", Color.FromArgb(255, 0xEE, 0x5A, 0x52)),
        ("Pink", Color.FromArgb(255, 0xEC, 0x6F, 0xB1)),
        ("Purple", Color.FromArgb(255, 0x9A, 0x7D, 0xEE)),
        ("Blue", Color.FromArgb(255, 0x4F, 0x8F, 0xF7)),
        ("Teal", Color.FromArgb(255, 0x3F, 0xC4, 0xD0)),
        ("Green", Color.FromArgb(255, 0x52, 0xC2, 0x8B)),
    ];

    private readonly List<(Ellipse Ring, Color Color)> _rings = [];

    public event Action<Color>? Picked;

    public static string NameOf(Color c)
    {
        foreach (var s in Swatches) if (s.Color == c) return s.Name;
        return "Custom colour";
    }

    public SwatchPicker(Color selected)
    {
        Orientation = Orientation.Horizontal;
        Spacing = 4;
        foreach (var (name, color) in Swatches)
        {
            var ring = new Ellipse { Width = 30, Height = 30, StrokeThickness = 2, Stroke = Ui.B(Pal.Accent) };
            var dot = new Ellipse { Width = 22, Height = 22, Fill = Ui.B(color), Stroke = Ui.B(Pal.LedStroke), StrokeThickness = 1 };
            var cell = new Grid { Width = 30, Height = 30, Background = Ui.B(Colors.Transparent) };
            cell.Children.Add(ring);
            cell.Children.Add(dot);
            ToolTipService.SetToolTip(cell, name);
            cell.Tapped += (_, _) => { Mark(color); Picked?.Invoke(color); };
            Children.Add(cell);
            _rings.Add((ring, color));
        }

        var picker = new ColorPicker
        {
            Color = selected, IsAlphaEnabled = false, IsMoreButtonVisible = false, IsColorChannelTextInputVisible = false,
            IsHexInputVisible = true, ColorSpectrumShape = ColorSpectrumShape.Ring,
        };
        picker.ColorChanged += (_, e) => { Mark(e.NewColor); Picked?.Invoke(e.NewColor); };
        var more = new Button
        {
            Content = Ui.Icon("", 14), Padding = new Thickness(8), Margin = new Thickness(6, 0, 0, 0), VerticalAlignment = VerticalAlignment.Center,
            Flyout = new Flyout { Content = picker },
        };
        ToolTipService.SetToolTip(more, "More colours");
        Children.Add(more);
        Mark(selected);
    }

    public void Mark(Color selected)
    {
        foreach (var (ring, color) in _rings) ring.Opacity = color == selected ? 1 : 0;
    }
}

/// <summary>Two columns side by side that stack when the page gets narrow.</summary>
public sealed class Split : Grid
{
    public Split(FrameworkElement left, FrameworkElement right, double leftStar = 1, double rightStar = 1, double breakAt = 620, double gap = 16)
    {
        Children.Add(left);
        Children.Add(right);
        bool? stacked = null;
        SizeChanged += (_, e) =>
        {
            bool stack = e.NewSize.Width < breakAt;
            if (stack == stacked) return;
            stacked = stack;
            ColumnDefinitions.Clear();
            RowDefinitions.Clear();
            if (stack)
            {
                RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
                RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
                RowSpacing = gap;
                left.At(0, 0);
                right.At(0, 1);
            }
            else
            {
                ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(leftStar, GridUnitType.Star) });
                ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(rightStar, GridUnitType.Star) });
                ColumnSpacing = gap;
                left.At(0, 0);
                right.At(1, 0);
            }
        };
    }
}
