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
using Windows.Foundation;
using Windows.UI;
using XPath = Microsoft.UI.Xaml.Shapes.Path;

namespace Lightsmith.Design;

/// <summary>
/// The palette. Neutral chrome, one ink-blue accent, and three status colours. Everything custom-drawn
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
    public static Color Solid => Pick(0xFF2B2B2B, 0xFFFFFFFF);
    public static Color Grid => Pick(0x10FFFFFF, 0x0C000000);

    public static Color Accent => Pick(0xFF7AA7F2, 0xFF2F6BD9);
    public static Color AccentSoft => Pick(0x2E7AA7F2, 0x1A2F6BD9);
    public static Color OnAccent => Pick(0xFF0B1B36, 0xFFFFFFFF);

    public static Color Good => Pick(0xFF6CCB5F, 0xFF0F7B0F);
    public static Color Warn => Pick(0xFFF2C661, 0xFF9D5D00);
    public static Color Bad => Pick(0xFFFF99A4, 0xFFC42B1C);

    // Device illustrations: opaque neutrals with a soft top-to-bottom shade.
    public static Color ArtTop => Pick(0xFF58585D, 0xFFFFFFFF);
    public static Color ArtBottom => Pick(0xFF3C3C40, 0xFFE9E9EC);
    public static Color ArtStroke => Pick(0xFF707076, 0xFFBDBDC4);
    public static Color ArtDetail => Pick(0xFF232325, 0xFFD3D3D8);
    public static Color ArtSoft => Pick(0xFF48484C, 0xFFF3F3F5);
    public static Color ArtLine => Pick(0xFF5E5E64, 0xFFCFCFD5);

    // Lights: what an unlit LED looks like, and the hairline that keeps pale colours visible.
    public static Color LedOff => Pick(0xFF3C3C3C, 0xFFDCDCDC);
    public static Color LedStroke => Pick(0x00000000, 0x38000000);

    // Lights are previewed in a dark well in both themes, the way they look inside a PC.
    public static Color Well => Pick(0x47000000, 0xFF2D2F33);
    public static Color WellOff => Pick(0xFF3C3C3C, 0xFF4C4F54);
    public static Color Glass => Pick(0xFF1B1B1D, 0xFF2D2F33);
    public static Color GlassPart => Pick(0xFF2A2A2D, 0xFF3D4045);
    public static Color GlassLine => Pick(0xFF3D3D42, 0xFF565A61);

    public static Color A(Color c, byte alpha) => Color.FromArgb(alpha, c.R, c.G, c.B);

    public static Color Mix(Color a, Color b, double t)
    {
        t = Math.Clamp(t, 0, 1);
        return Color.FromArgb(
            (byte)(a.A + (b.A - a.A) * t),
            (byte)(a.R + (b.R - a.R) * t),
            (byte)(a.G + (b.G - a.G) * t),
            (byte)(a.B + (b.B - a.B) * t));
    }

    /// <summary>A light on the page background (0 = off, 1 = full).</summary>
    public static Color Lit(Glow g) => Mix(LedOff, g.C, g.S);

    /// <summary>A light inside a dark well.</summary>
    public static Color InWell(Glow g) => Mix(WellOff, g.C, g.S);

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

    /// <summary>Large numbers and titles use the display cut of Segoe UI Variable.</summary>
    public static TextBlock Big(string text = "", double size = 28, Color? color = null)
    {
        var t = T(text, size, color, semi: true);
        t.FontFamily = Display;
        return t;
    }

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

    public static T Center<T>(this T el) where T : FrameworkElement
    {
        el.HorizontalAlignment = HorizontalAlignment.Center;
        return el;
    }

    public static T Mid<T>(this T el) where T : FrameworkElement
    {
        el.VerticalAlignment = VerticalAlignment.Center;
        return el;
    }

    public static T Named<T>(this T el, string name) where T : DependencyObject
    {
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(el, name);
        return el;
    }

    public static Border Card(UIElement? child, double pad = 20) => new()
    {
        Child = child,
        Background = B(Pal.Card),
        BorderBrush = B(Pal.CardStroke),
        BorderThickness = new Thickness(1),
        CornerRadius = new CornerRadius(8),
        Padding = new Thickness(pad),
    };

    public static Border Divider() => new() { Height = 1, Background = B(Pal.Divider) };

    public static Border VLine() => new() { Width = 1, Background = B(Pal.Divider), Margin = new Thickness(0, 16, 0, 16) };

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
    public static Grid Section(string title, string? caption = null, FrameworkElement? right = null)
    {
        var text = V(2, T(title, 16, semi: true));
        if (caption != null) text.Children.Add(T(caption, 13, Pal.Text2, wrap: true));
        var g = G("*,A", 16, text);
        if (right != null) g.Children.Add(right.At(1).Mid());
        g.Margin = new Thickness(0, 32, 0, 12);
        return g;
    }

    /// <summary>Quiet label used above a control inside a card.</summary>
    public static TextBlock Label(string text) => T(text, 13, Pal.Text2);

    public static ToggleSwitch Toggle(bool on, Action<bool> changed, string? name = null)
    {
        var t = new ToggleSwitch { IsOn = on, OnContent = "", OffContent = "", MinWidth = 0, Margin = new Thickness(0, 0, -10, 0) };
        t.Toggled += (_, _) => changed(t.IsOn);
        if (name != null) t.Named(name);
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
        label.Width = 48;
        label.TextAlignment = TextAlignment.Right;
        var s = Slide(min, max, value, v => { label.Text = format(v); changed(v); }, width);
        return H(12, label, s);
    }

    public static ComboBox Combo(string[] items, int selected, Action<int> changed, double width = 220)
    {
        var c = new ComboBox { VerticalAlignment = VerticalAlignment.Center };
        if (!double.IsNaN(width)) c.Width = width;
        foreach (var i in items) c.Items.Add(i);
        c.SelectedIndex = selected;
        c.SelectionChanged += (_, _) => { if (c.SelectedIndex >= 0) changed(c.SelectedIndex); };
        return c;
    }

    public static Ellipse Dot(Color c, double size = 8) => new() { Width = size, Height = size, Fill = B(c), VerticalAlignment = VerticalAlignment.Center };

    /// <summary>Connection line used under device names: a green dot and plain words.</summary>
    public static StackPanel Connected(string how, double size = 13) => H(8, Dot(Pal.Good), T(how, size, Pal.Text2));

    /// <summary>A small neutral battery glyph with the percentage next to it.</summary>
    public static StackPanel Battery(int pct, double textSize = 13, Color? text = null)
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
        return H(8, g, T($"{pct}%", textSize, text));
    }

    /// <summary>A thin neutral track with a filled part, for fans and levels.</summary>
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

    /// <summary>A small square button that only shows an icon.</summary>
    public static Button IconButton(string glyph, string tip, Action click, double size = 32)
    {
        var b = new Button
        {
            Content = Icon(glyph, 14, Pal.Text2), Width = size, Height = size, Padding = new Thickness(0),
            Background = B(Colors.Transparent), BorderThickness = new Thickness(0), VerticalAlignment = VerticalAlignment.Center,
        };
        ToolTipService.SetToolTip(b, tip);
        b.Named(tip);
        b.Click += (_, _) => click();
        return b;
    }

    /// <summary>A rounded icon plate, used at the start of list rows.</summary>
    public static Border Plate(string glyph, double size = 36, Color? color = null) => new()
    {
        Width = size, Height = size, CornerRadius = new CornerRadius(8), Background = B(Pal.Inset),
        Child = Icon(glyph, size / 2, color), VerticalAlignment = VerticalAlignment.Center,
    };

    public static Geometry Geo(string data) => (Geometry)XamlBindingHelper.ConvertValue(typeof(Geometry), data);

    public static XPath Shape(string data, Brush? fill, Brush? stroke = null, double thickness = 1)
    {
        return new XPath
        {
            Data = Geo(data), Fill = fill, Stroke = stroke, StrokeThickness = stroke == null ? 0 : thickness,
            StrokeLineJoin = PenLineJoin.Round, StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round,
        };
    }

    /// <summary>The dark capsule that light previews sit in.</summary>
    public static Border Well(UIElement child, double pad = 6) => new()
    {
        Child = child, Background = B(Pal.Well), CornerRadius = new CornerRadius(7), Padding = new Thickness(pad), VerticalAlignment = VerticalAlignment.Center,
    };

    /// <summary>The only page transition: a short fade with a few pixels of rise.</summary>
    public static void Enter(FrameworkElement el, double rise = 8)
    {
        var move = new TranslateTransform { Y = rise };
        el.RenderTransform = move;
        el.Opacity = 0;
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        var fade = new DoubleAnimation { From = 0, To = 1, Duration = TimeSpan.FromMilliseconds(180) };
        var up = new DoubleAnimation { From = rise, To = 0, Duration = TimeSpan.FromMilliseconds(240), EasingFunction = ease };
        Storyboard.SetTarget(fade, el);
        Storyboard.SetTargetProperty(fade, "Opacity");
        Storyboard.SetTarget(up, move);
        Storyboard.SetTargetProperty(up, "Y");
        var sb = new Storyboard();
        sb.Children.Add(fade);
        sb.Children.Add(up);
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

        TitleText = Ui.T(title, wrap: true);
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
        if (right != null)
        {
            if (right is ToggleSwitch ts) ts.Named(title);
            Children.Add(right.At(2).Mid());
        }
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
    private readonly List<(Ellipse Ring, Color Color)> _rings = [];

    public event Action<Color>? Picked;

    public SwatchPicker(Color selected, double size = 30)
    {
        Orientation = Orientation.Horizontal;
        Spacing = 4;
        foreach (var (name, color) in Swatch.All)
        {
            var ring = new Ellipse { Width = size, Height = size, StrokeThickness = 2, Stroke = Ui.B(Pal.Accent) };
            var dot = new Ellipse { Width = size - 8, Height = size - 8, Fill = Ui.B(color), Stroke = Ui.B(Pal.LedStroke), StrokeThickness = 1 };
            var cell = new Grid { Width = size, Height = size, Background = Ui.B(Colors.Transparent) };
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
        more.Named("More colours");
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

/// <summary>A grid that picks its own number of equal columns from the space it has.</summary>
public sealed class AutoGrid : Grid
{
    private int _cols = -1, _n = -1;

    public double MinItemWidth { get; set; } = 200;
    public int MaxColumns { get; set; } = 3;

    public AutoGrid()
    {
        ColumnSpacing = 12;
        RowSpacing = 12;
        SizeChanged += (_, _) => Relayout();
        Loaded += (_, _) => Relayout();
    }

    public void Relayout()
    {
        double w = ActualWidth;
        if (w <= 0) return;
        int cols = Math.Clamp((int)Math.Floor((w + ColumnSpacing) / (MinItemWidth + ColumnSpacing)), 1, MaxColumns);
        if (cols == _cols && _n == Children.Count) return;
        _cols = cols;
        _n = Children.Count;
        ColumnDefinitions.Clear();
        RowDefinitions.Clear();
        for (int c = 0; c < cols; c++) ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        int rows = (int)Math.Ceiling(Children.Count / (double)cols);
        for (int r = 0; r < rows; r++) RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        for (int i = 0; i < Children.Count; i++)
        {
            SetRow((FrameworkElement)Children[i], i / cols);
            SetColumn((FrameworkElement)Children[i], i % cols);
        }
    }
}

/// <summary>A progress ring, used for batteries. It eases to its value when it appears.</summary>
public sealed class Ring : Grid
{
    private readonly XPath _arc;
    private readonly double _size, _thick;
    private double _shown, _target;
    private DispatcherTimer? _timer;

    public Ring(double fraction, double size = 56, double thickness = 5, Color? color = null, UIElement? center = null)
    {
        _size = size;
        _thick = thickness;
        _target = Math.Clamp(fraction, 0, 1);
        Width = Height = size;
        VerticalAlignment = VerticalAlignment.Center;
        Children.Add(new Ellipse { Stroke = Ui.B(Pal.Inset), StrokeThickness = thickness });
        _arc = new XPath
        {
            Stroke = Ui.B(color ?? Pal.Accent), StrokeThickness = thickness,
            StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round,
        };
        Children.Add(_arc);
        if (center is FrameworkElement fe)
        {
            fe.HorizontalAlignment = HorizontalAlignment.Center;
            fe.VerticalAlignment = VerticalAlignment.Center;
            Children.Add(fe);
        }
        Loaded += (_, _) => Animate();
        Unloaded += (_, _) => _timer?.Stop();
    }

    public void Set(double fraction)
    {
        _target = Math.Clamp(fraction, 0, 1);
        Animate();
    }

    private void Animate()
    {
        _timer?.Stop();
        _timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(16) };
        _timer.Tick += (_, _) =>
        {
            _shown += (_target - _shown) * 0.14;
            if (Math.Abs(_target - _shown) < 0.002)
            {
                _shown = _target;
                _timer?.Stop();
            }
            Draw();
        };
        _timer.Start();
    }

    private void Draw()
    {
        double f = Math.Min(_shown, 0.9999);
        if (f <= 0.001) { _arc.Data = null; return; }
        double c = _size / 2, r = (_size - _thick) / 2, a = 2 * Math.PI * f;
        var fig = new PathFigure { StartPoint = new Point(c, c - r), IsClosed = false };
        fig.Segments.Add(new ArcSegment
        {
            Point = new Point(c + r * Math.Sin(a), c - r * Math.Cos(a)), Size = new Size(r, r),
            IsLargeArc = f > 0.5, SweepDirection = SweepDirection.Clockwise,
        });
        var geo = new PathGeometry();
        geo.Figures.Add(fig);
        _arc.Data = geo;
    }
}

/// <summary>A thin-line chart of the last minute, with a subtle grid. One or two series.</summary>
public sealed class HistoryChart : Canvas
{
    private readonly List<(Func<double[]> Data, Func<Color> Color, bool Area)> _series = [];
    private readonly double _min, _max;
    private readonly string _unit;
    private readonly bool _labels;
    private readonly double _left;

    public HistoryChart(double min, double max, string unit, double height = 120, bool labels = true)
    {
        _min = min;
        _max = max;
        _unit = unit;
        _labels = labels;
        _left = labels ? 40 : 0;
        Height = height;
        SizeChanged += (_, _) => Redraw();
    }

    public HistoryChart Add(Func<double[]> data, Func<Color>? color = null, bool area = true)
    {
        _series.Add((data, color ?? (() => Pal.Accent), area));
        return this;
    }

    public void Redraw()
    {
        Children.Clear();
        double w = ActualWidth, h = ActualHeight;
        if (w < 40 || h < 20) return;
        double bottom = _labels ? 20 : 1, top = _labels ? 8 : 1;
        double plotH = h - top - bottom, plotW = w - _left - 1;
        double Y(double v) => top + (1 - (Math.Clamp(v, _min, _max) - _min) / (_max - _min)) * plotH;

        if (_labels)
        {
            for (int i = 0; i <= 2; i++)
            {
                double v = _min + (_max - _min) * i / 2;
                double y = Math.Round(Y(v)) + 0.5;
                Children.Add(new Line { X1 = _left, X2 = w, Y1 = y, Y2 = y, Stroke = Ui.B(Pal.Grid), StrokeThickness = 1 });
                var t = Ui.T($"{v:0}{_unit}", 11, Pal.Text3);
                t.Width = _left - 8;
                t.TextAlignment = TextAlignment.Right;
                SetLeft(t, 0);
                SetTop(t, y - 8);
                Children.Add(t);
            }
            var ago = Ui.T("1 minute ago", 11, Pal.Text3);
            SetLeft(ago, _left);
            SetTop(ago, h - 15);
            Children.Add(ago);
            var now = Ui.T("Now", 11, Pal.Text3);
            now.Width = 40;
            now.TextAlignment = TextAlignment.Right;
            SetLeft(now, w - 40);
            SetTop(now, h - 15);
            Children.Add(now);
        }

        foreach (var (data, color, areaOn) in _series)
        {
            var v = data();
            if (v.Length < 2) continue;
            var line = new Polyline { Stroke = Ui.B(color()), StrokeThickness = 1.5, StrokeLineJoin = PenLineJoin.Round };
            var area = new Polygon { Fill = Ui.B(Pal.A(color(), Pal.Dark ? (byte)0x1E : (byte)0x16)) };
            area.Points.Add(new Point(_left, Y(_min)));
            for (int i = 0; i < v.Length; i++)
            {
                var p = new Point(_left + plotW * i / (v.Length - 1), Y(v[i]));
                line.Points.Add(p);
                area.Points.Add(p);
            }
            area.Points.Add(new Point(_left + plotW, Y(_min)));
            if (areaOn) Children.Add(area);
            Children.Add(line);
            var end = new Ellipse { Width = 7, Height = 7, Fill = Ui.B(color()), Stroke = Ui.B(Pal.Solid), StrokeThickness = 1.5 };
            SetLeft(end, _left + plotW - 4);
            SetTop(end, Y(v[^1]) - 3.5);
            Children.Add(end);
        }
    }
}

/// <summary>A live preview of a run of lights: one small light per LED, inside a dark well.</summary>
public sealed class LedStrip : Canvas
{
    private readonly Func<int> _count;
    private readonly Func<double, double, Glow> _sample;
    private readonly List<SolidColorBrush> _leds = [];
    private double _lastTime;

    public LedStrip(Func<int> count, Func<double, double, Glow> sample, double height = 12)
    {
        _count = count;
        _sample = sample;
        Height = height;
        VerticalAlignment = VerticalAlignment.Center;
        SizeChanged += (_, _) => Rebuild();
    }

    public int Shown => _leds.Count;

    public void Rebuild()
    {
        Children.Clear();
        _leds.Clear();
        double width = ActualWidth;
        int n = _count();
        if (width <= 0 || n <= 0) return;
        double pitch = width / n;
        double gap = pitch >= 5 ? 2 : pitch >= 2.2 ? 1 : 0;
        double w = Math.Max(1, pitch - gap);
        double r = Math.Min(3, w / 2);
        for (int i = 0; i < n; i++)
        {
            var brush = new SolidColorBrush();
            var led = new Rectangle { Width = w, Height = Height, RadiusX = r, RadiusY = r, Fill = brush };
            SetLeft(led, i * pitch);
            Children.Add(led);
            _leds.Add(brush);
        }
        Paint(_lastTime);
    }

    public void Paint(double time)
    {
        _lastTime = time;
        int n = _leds.Count;
        for (int i = 0; i < n; i++)
        {
            var c = Pal.InWell(_sample((double)i / n, time));
            if (_leds[i].Color != c) _leds[i].Color = c;
        }
    }
}

/// <summary>Style and colour for one light, or for all of them. Reused on every lit device.</summary>
public sealed class LightEditor : StackPanel
{
    public LightEditor(Func<LightSettings> target, Action changed, bool compact = false)
    {
        Spacing = 0;
        var s = target();
        var colourLabel = Ui.Label("Colour");
        var swatches = new SwatchPicker(s.Color);
        var secondLabel = Ui.Label("Blends into");
        var second = new SwatchPicker(s.Color2);
        var style = Ui.Combo(State.FxNames, (int)s.Fx, _ => { }, compact ? 200 : 240);
        style.Named("Light style");
        var help = Ui.T(State.FxHelp[(int)s.Fx], 12, Pal.Text2, wrap: true);

        void Show()
        {
            var fx = target().Fx;
            var colour = Light.UsesColour(fx) ? Visibility.Visible : Visibility.Collapsed;
            colourLabel.Visibility = swatches.Visibility = colour;
            secondLabel.Visibility = second.Visibility = fx == Fx.Gradient ? Visibility.Visible : Visibility.Collapsed;
            colourLabel.Text = fx == Fx.Gradient ? "Starts as" : "Colour";
            help.Text = State.FxHelp[(int)fx];
        }

        style.SelectionChanged += (_, _) =>
        {
            if (style.SelectedIndex < 0) return;
            target().Fx = (Fx)style.SelectedIndex;
            if (target().Fx != Fx.Off) State.LightsOn = true;
            Show();
            changed();
        };
        swatches.Picked += c => { target().Color = c; State.LightsOn = true; changed(); };
        second.Picked += c => { target().Color2 = c; State.LightsOn = true; changed(); };

        Children.Add(Ui.Label("Light style").Mar(0, 0, 0, 6));
        Children.Add(style);
        Children.Add(help.Mar(0, 6, 0, 0));
        Children.Add(colourLabel.Mar(0, 16, 0, 6));
        Children.Add(swatches);
        Children.Add(secondLabel.Mar(0, 16, 0, 6));
        Children.Add(second);
        Show();
    }
}
