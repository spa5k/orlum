// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Diagnostics;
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
using ShapePath = Microsoft.UI.Xaml.Shapes.Path;

namespace Lightsmith.Samples;

/// <summary>The palette. Neutral greys plus one accent; every value has a dark and a light form.</summary>
public static class Pal
{
    public static bool Dark = true;

    private static Color Hex(string argb) => Color.FromArgb(
        Convert.ToByte(argb[..2], 16), Convert.ToByte(argb[2..4], 16), Convert.ToByte(argb[4..6], 16), Convert.ToByte(argb[6..8], 16));

    private static Color Pick(string dark, string light) => Hex(Dark ? dark : light);

    public static Color Text => Pick("FFFFFFFF", "E4000000");
    public static Color Text2 => Pick("C5FFFFFF", "9E000000");
    public static Color Text3 => Pick("8AFFFFFF", "78000000");
    public static Color Card => Pick("0DFFFFFF", "B8FFFFFF");
    public static Color CardStroke => Pick("0CFFFFFF", "10000000");
    public static Color Hairline => Pick("15FFFFFF", "12000000");
    public static Color Track => Pick("38000000", "0F000000");
    public static Color Thumb => Pick("26FFFFFF", "FFFFFFFF");
    public static Color ThumbStroke => Pick("10FFFFFF", "16000000");
    public static Color Accent => Pick("FF62A6F5", "FF1B69C8");
    public static Color Knob => Pick("FF2A2A2C", "FFFFFFFF");

    // Device drawings.
    public static Color ArtTop => Pick("FF58585D", "FFFFFFFF");
    public static Color ArtBottom => Pick("FF3C3C40", "FFE9E9EC");
    public static Color ArtStroke => Pick("FF707076", "FFBDBDC4");
    public static Color ArtDetail => Pick("FF232325", "FFD3D3D8");
    public static Color ArtSoft => Pick("FF48484C", "FFF3F3F5");

    public static SolidColorBrush B(Color c) => new(c);
    public static SolidColorBrush B(Color c, byte alpha) => new(Color.FromArgb(alpha, c.R, c.G, c.B));
}

/// <summary>Runs a per-frame callback while an element is loaded, and stops when it is unloaded.</summary>
public sealed class Ticker
{
    private static readonly Stopwatch Clock = Stopwatch.StartNew();
    private readonly Action<double, double> _tick;
    private bool _on;
    private double _last;

    public static double Now => Clock.Elapsed.TotalSeconds;

    public Ticker(FrameworkElement owner, Action<double, double> tick)
    {
        _tick = tick;
        owner.Loaded += (_, _) => Start();
        owner.Unloaded += (_, _) => Stop();
    }

    private void Start()
    {
        if (_on) return;
        _on = true;
        _last = Now;
        CompositionTarget.Rendering += OnRender;
    }

    private void Stop()
    {
        if (!_on) return;
        _on = false;
        CompositionTarget.Rendering -= OnRender;
    }

    private void OnRender(object? sender, object e)
    {
        double now = Now;
        _tick(now, Math.Min(0.1, now - _last));
        _last = now;
    }
}

/// <summary>An inset rounded group of rows with hairline separators, like a settings list.</summary>
public sealed class Group : Grid
{
    private readonly StackPanel _stack = new();
    private readonly List<(FrameworkElement row, Rectangle line)> _rows = [];

    public Group(params FrameworkElement[] rows)
    {
        CornerRadius = new CornerRadius(10);
        Background = Pal.B(Pal.Card);
        BorderBrush = Pal.B(Pal.CardStroke);
        BorderThickness = new Thickness(1);
        Children.Add(_stack);
        foreach (var r in rows) Add(r);
    }

    public Group Add(FrameworkElement row)
    {
        var line = new Rectangle { Height = 1, Fill = Pal.B(Pal.Hairline), Margin = new Thickness(16, 0, 0, 0) };
        _stack.Children.Add(line);
        _stack.Children.Add(row);
        _rows.Add((row, line));
        row.RegisterPropertyChangedCallback(VisibilityProperty, (_, _) => Refresh());
        Refresh();
        return this;
    }

    public void Clear()
    {
        _stack.Children.Clear();
        _rows.Clear();
    }

    private void Refresh()
    {
        bool first = true;
        foreach (var (row, line) in _rows)
        {
            bool visible = row.Visibility == Visibility.Visible;
            line.Visibility = visible && !first ? Visibility.Visible : Visibility.Collapsed;
            if (visible) first = false;
        }
    }
}

/// <summary>One row of a <see cref="Group"/>: label (and optional note) on the left, control on the right.</summary>
public sealed class SettingRow : Grid
{
    public TextBlock Label { get; }
    public TextBlock Note { get; }

    public SettingRow(string label, FrameworkElement? control = null, string? note = null)
    {
        Padding = new Thickness(16, 8, 16, 8);
        MinHeight = 52;
        ColumnSpacing = 16;
        ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        Label = Ui.Text(label, 14, wrap: true);
        Note = Ui.Text(note ?? "", 12, Pal.Text2, wrap: true);
        Note.Visibility = note is null ? Visibility.Collapsed : Visibility.Visible;
        var left = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Spacing = 1 };
        left.Children.Add(Label);
        left.Children.Add(Note);
        Children.Add(left);

        if (control is not null)
        {
            control.VerticalAlignment = VerticalAlignment.Center;
            control.HorizontalAlignment = HorizontalAlignment.Right;
            SetColumn(control, 1);
            Children.Add(control);
        }
    }

    public void SetNote(string? note)
    {
        Note.Text = note ?? "";
        Note.Visibility = string.IsNullOrEmpty(note) ? Visibility.Collapsed : Visibility.Visible;
    }
}

/// <summary>A segmented control: a quiet track with a thumb that slides to the chosen option.</summary>
public sealed class Segmented : Grid
{
    private readonly List<TextBlock> _labels = [];
    private readonly Border _thumb;
    private readonly TranslateTransform _move = new();
    private readonly double _seg;
    private int _index = -1;

    public event Action<int>? Changed;

    public Segmented(IReadOnlyList<string> items, int selected = 0, double segmentWidth = 0)
    {
        _seg = segmentWidth > 0 ? segmentWidth : Math.Max(64, items.Max(s => s.Length) * 7.2 + 30);
        Height = 32;
        Width = _seg * items.Count + 4;
        CornerRadius = new CornerRadius(8);
        Background = Pal.B(Pal.Track);
        Padding = new Thickness(2);
        HorizontalAlignment = HorizontalAlignment.Left;

        _thumb = new Border
        {
            Width = _seg,
            HorizontalAlignment = HorizontalAlignment.Left,
            CornerRadius = new CornerRadius(6),
            Background = Pal.B(Pal.Thumb),
            BorderBrush = Pal.B(Pal.ThumbStroke),
            BorderThickness = new Thickness(1),
            RenderTransform = _move,
            Opacity = 0,
        };
        Children.Add(_thumb);

        var row = new StackPanel { Orientation = Orientation.Horizontal };
        for (int i = 0; i < items.Count; i++)
        {
            int index = i;
            var text = new TextBlock
            {
                Text = items[i],
                FontSize = 13,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(0, 0, 0, 1),
                Foreground = Pal.B(Pal.Text2),
            };
            var cell = new Grid { Width = _seg, Background = new SolidColorBrush(Colors.Transparent) };
            cell.Children.Add(text);
            cell.Tapped += (_, _) =>
            {
                if (_index == index) return;
                Select(index);
                Changed?.Invoke(index);
            };
            _labels.Add(text);
            row.Children.Add(cell);
        }
        Children.Add(row);
        Select(selected, animate: false);
    }

    public int Index => _index;

    /// <summary>Move the thumb without raising <see cref="Changed"/>. Use -1 for "none".</summary>
    public void Select(int index, bool animate = true)
    {
        if (index == _index) return;
        bool wasHidden = _index < 0;
        _index = index;
        for (int i = 0; i < _labels.Count; i++) _labels[i].Foreground = Pal.B(i == index ? Pal.Text : Pal.Text2);
        _thumb.Opacity = index < 0 ? 0 : 1;
        if (index < 0) return;
        double to = index * _seg;
        if (!animate || wasHidden)
        {
            _move.X = to;
            return;
        }
        var a = new DoubleAnimation { To = to, Duration = TimeSpan.FromMilliseconds(220), EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } };
        Storyboard.SetTarget(a, _move);
        Storyboard.SetTargetProperty(a, "X");
        var sb = new Storyboard();
        sb.Children.Add(a);
        sb.Begin();
    }
}

/// <summary>A thin strip that previews a light. Ask it for a color along its length each frame.</summary>
public sealed class LightStrip : Grid
{
    private const int Stops = 12;
    private readonly GradientStop[] _stops = new GradientStop[Stops];

    public Func<double, double, Color>? Sample;

    public LightStrip(double width = 120, double height = 6)
    {
        Width = width;
        Height = height;
        CornerRadius = new CornerRadius(height / 2);
        VerticalAlignment = VerticalAlignment.Center;
        var brush = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(1, 0) };
        for (int i = 0; i < Stops; i++)
        {
            _stops[i] = new GradientStop { Offset = i / (double)(Stops - 1), Color = Rgb.Unlit };
            brush.GradientStops.Add(_stops[i]);
        }
        Background = brush;
    }

    public void Update(double t)
    {
        if (Sample is null) return;
        for (int i = 0; i < Stops; i++)
        {
            var c = Rgb.Led(Sample(i / (double)(Stops - 1), t));
            if (_stops[i].Color != c) _stops[i].Color = c;
        }
    }
}

/// <summary>A small round color well. Click it for a few swatches and the full picker.</summary>
public sealed class ColorWell : Button
{
    private readonly Ellipse _dot = new() { Width = 22, Height = 22, StrokeThickness = 1 };
    private readonly Func<Color> _get;

    public ColorWell(Func<Color> get, Action<Color> set)
    {
        _get = get;
        _dot.Stroke = Pal.B(Pal.Hairline);
        Content = _dot;
        Padding = new Thickness(4);
        MinWidth = 0;
        MinHeight = 0;
        CornerRadius = new CornerRadius(16);
        Background = new SolidColorBrush(Colors.Transparent);
        BorderBrush = Pal.B(Pal.Hairline);
        ToolTipService.SetToolTip(this, "Choose a color");

        var picker = new ColorPicker
        {
            IsAlphaEnabled = false,
            IsMoreButtonVisible = false,
            IsColorChannelTextInputVisible = false,
            IsHexInputVisible = false,
            IsColorPreviewVisible = false,
            ColorSpectrumShape = ColorSpectrumShape.Box,
        };
        bool sync = false;
        picker.ColorChanged += (_, e) =>
        {
            if (sync) return;
            set(e.NewColor);
            Refresh();
        };
        var swatches = new SwatchRow(26);
        swatches.Picked += c =>
        {
            sync = true;
            picker.Color = c;
            sync = false;
            set(c);
            Refresh();
        };
        var panel = new StackPanel { Spacing = 16 };
        panel.Children.Add(swatches);
        panel.Children.Add(picker);
        var flyout = new Flyout { Content = panel };
        flyout.Opening += (_, _) =>
        {
            sync = true;
            picker.Color = _get();
            sync = false;
        };
        Flyout = flyout;
        Refresh();
    }

    public void Refresh() => _dot.Fill = new SolidColorBrush(_get());
}

/// <summary>A row of round color dots to pick from.</summary>
public sealed class SwatchRow : StackPanel
{
    public static readonly string[] Colors9 = ["FF453A", "FF9F0A", "FFD60A", "32D74B", "64D2FF", "0A84FF", "5E5CE6", "FF375F", "FFFFFF"];
    public event Action<Color>? Picked;

    public SwatchRow(double size = 22, int count = 9)
    {
        Orientation = Orientation.Horizontal;
        Spacing = 8;
        VerticalAlignment = VerticalAlignment.Center;
        foreach (var hex in Colors9.Take(count))
        {
            var c = Rgb.Parse(hex);
            var dot = new Ellipse { Width = size, Height = size, Fill = new SolidColorBrush(c), Stroke = Pal.B(Pal.Hairline), StrokeThickness = 1 };
            var b = new Button
            {
                Content = dot,
                Padding = new Thickness(0),
                MinWidth = 0,
                MinHeight = 0,
                BorderThickness = new Thickness(0),
                CornerRadius = new CornerRadius(size / 2),
                Background = new SolidColorBrush(Colors.Transparent),
            };
            b.Click += (_, _) => Picked?.Invoke(c);
            Children.Add(b);
        }
    }
}

/// <summary>A grid that picks its own number of columns from the space it has.</summary>
public sealed class AutoGrid : Grid
{
    private int _cols = -1, _n = -1;

    public double MinItemWidth { get; set; } = 220;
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
        cols = Math.Min(cols, Math.Max(1, Children.Count));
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

public static class Ui
{
    public static TextBlock Text(string s, double size = 14, Color? color = null, bool semibold = false, bool wrap = false)
    {
        var t = new TextBlock { Text = s, FontSize = size, VerticalAlignment = VerticalAlignment.Center };
        if (semibold) t.FontWeight = FontWeights.SemiBold;
        if (color is { } c) t.Foreground = Pal.B(c);
        if (wrap) t.TextWrapping = TextWrapping.Wrap;
        else t.TextTrimming = TextTrimming.CharacterEllipsis;
        return t;
    }

    /// <summary>The one large title of a page, with an optional control on the right.</summary>
    public static Grid Title(string title, string? subtitle, out TextBlock sub, FrameworkElement? aside = null)
    {
        var g = new Grid { Margin = new Thickness(0, 0, 0, 20), ColumnSpacing = 16 };
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var left = new StackPanel { Spacing = 2 };
        left.Children.Add(new TextBlock
        {
            Text = title,
            FontSize = 28,
            FontWeight = FontWeights.SemiBold,
            FontFamily = new FontFamily("Segoe UI Variable Display"),
        });
        sub = Text(subtitle ?? "", 14, Pal.Text2);
        if (subtitle is null) sub.Visibility = Visibility.Collapsed;
        left.Children.Add(sub);
        g.Children.Add(left);
        if (aside is not null)
        {
            aside.VerticalAlignment = VerticalAlignment.Bottom;
            aside.Margin = new Thickness(0, 0, 0, 2);
            Grid.SetColumn(aside, 1);
            g.Children.Add(aside);
        }
        return g;
    }

    /// <summary>A section heading above a group, with optional quiet text on the right.</summary>
    public static Grid Section(string title, out TextBlock heading, string? aside = null)
    {
        var g = new Grid { Margin = new Thickness(4, 24, 4, 10) };
        heading = Text(title, 14, semibold: true);
        g.Children.Add(heading);
        if (aside is not null)
        {
            var a = Text(aside, 12, Pal.Text2);
            a.HorizontalAlignment = HorizontalAlignment.Right;
            g.Children.Add(a);
        }
        return g;
    }

    public static Grid Section(string title, string? aside = null) => Section(title, out _, aside);

    public static TextBlock Footnote(string s)
    {
        var t = Text(s, 12, Pal.Text3, wrap: true);
        t.Margin = new Thickness(16, 8, 16, 0);
        return t;
    }

    public static FontIcon Icon(string glyph, double size = 16, Color? color = null)
    {
        var i = new FontIcon { Glyph = glyph, FontSize = size };
        if (color is { } c) i.Foreground = Pal.B(c);
        return i;
    }

    public static Geometry Geo(string data) => (Geometry)XamlBindingHelper.ConvertValue(typeof(Geometry), data);

    public static ToggleSwitch Switch(bool on, Action<bool> changed)
    {
        var s = new ToggleSwitch { IsOn = on, MinWidth = 0, OnContent = null, OffContent = null, Margin = new Thickness(0, 0, -10, 0) };
        s.Toggled += (_, _) => changed(s.IsOn);
        return s;
    }

    public static Slider Slider(double min, double max, double value, Action<double> changed, double width = 220, double step = 1)
    {
        var s = new Slider { Minimum = min, Maximum = max, StepFrequency = step, Value = value, Width = width, IsThumbToolTipEnabled = false };
        s.ValueChanged += (_, e) => changed(e.NewValue);
        return s;
    }

    /// <summary>A slider with its current value written quietly to the left of it.</summary>
    public static StackPanel WithValue(Slider slider, Func<double, string> format, out TextBlock value)
    {
        var text = Text(format(slider.Value), 13, Pal.Text2);
        text.MinWidth = 64;
        text.TextAlignment = TextAlignment.Right;
        slider.ValueChanged += (_, e) => text.Text = format(e.NewValue);
        value = text;
        var sp = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 16 };
        sp.Children.Add(text);
        sp.Children.Add(slider);
        return sp;
    }

    public static ComboBox Combo(IEnumerable<string> items, int selected, Action<int> changed, double minWidth = 168)
    {
        var c = new ComboBox { MinWidth = minWidth };
        foreach (var i in items) c.Items.Add(i);
        c.SelectedIndex = selected;
        c.SelectionChanged += (_, _) => { if (c.SelectedIndex >= 0) changed(c.SelectedIndex); };
        return c;
    }

    /// <summary>A whole row that can be clicked. The content keeps the usual row layout.</summary>
    public static Button RowButton(FrameworkElement content, Action click)
    {
        var b = new Button
        {
            Content = content,
            Padding = new Thickness(0),
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            Background = new SolidColorBrush(Colors.Transparent),
            BorderThickness = new Thickness(0),
            CornerRadius = new CornerRadius(0),
        };
        b.Click += (_, _) => click();
        return b;
    }

    public static FontIcon Chevron() => Icon("", 12, Pal.Text3);

    /// <summary>Small battery drawing in the text color, with the percentage beside it.</summary>
    public static StackPanel Battery(double pct, double textSize = 13)
    {
        var g = new Grid { Width = 26, Height = 12, VerticalAlignment = VerticalAlignment.Center };
        g.Children.Add(new Border
        {
            Width = 23,
            HorizontalAlignment = HorizontalAlignment.Left,
            CornerRadius = new CornerRadius(3.5),
            BorderThickness = new Thickness(1),
            BorderBrush = Pal.B(Pal.Text3),
            Child = new Border
            {
                HorizontalAlignment = HorizontalAlignment.Left,
                Margin = new Thickness(1.5),
                CornerRadius = new CornerRadius(1.5),
                Width = Math.Max(2, 18 * pct / 100),
                Background = Pal.B(Pal.Text2),
            },
        });
        g.Children.Add(new Border
        {
            Width = 2,
            Height = 5,
            HorizontalAlignment = HorizontalAlignment.Right,
            CornerRadius = new CornerRadius(0, 1, 1, 0),
            Background = Pal.B(Pal.Text3),
        });
        var sp = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, VerticalAlignment = VerticalAlignment.Center };
        sp.Children.Add(g);
        sp.Children.Add(Text($"{pct:0}%", textSize, Pal.Text2));
        return sp;
    }

    /// <summary>The centred caption under a device picture: model name, then a quiet status line.</summary>
    public static StackPanel HeroCaption(string model, double? battery, string status)
    {
        var sp = new StackPanel { Spacing = 4, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 16, 0, 4) };
        var name = Text(model, 16, semibold: true);
        name.HorizontalAlignment = HorizontalAlignment.Center;
        sp.Children.Add(name);
        var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, HorizontalAlignment = HorizontalAlignment.Center };
        if (battery is { } pct)
        {
            line.Children.Add(Battery(pct));
            line.Children.Add(Text("·", 13, Pal.Text3));
        }
        line.Children.Add(Text(status, 13, Pal.Text2));
        sp.Children.Add(line);
        return sp;
    }

    /// <summary>Apply the <c>--scroll</c> argument once the page has been laid out (for screenshots).</summary>
    public static void StartScroll(ScrollViewer scroller)
    {
        if (App.StartScroll <= 0) return;
        double y = App.StartScroll;
        App.StartScroll = 0;
        scroller.DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () => scroller.ChangeView(null, y, null, true));
    }
}

/// <summary>The keyboard layout as data, shared by the Home thumbnail and the keyboard page.</summary>
public static class KeyLayout
{
    public const double Cols = 22.5;
    public const double Rows = 6.25;

    // "id[=label][:width[:height]]", "_n" is a gap of n key widths.
    private static readonly (double y, string keys)[] Data =
    [
        (0, "Esc _1 F1 F2 F3 F4 _.5 F5 F6 F7 F8 _.5 F9 F10 F11 F12 _.25 PrtSc ScrLk Pause"),
        (1.25, "` 1 2 3 4 5 6 7 8 9 0 - = Back=Backspace:2 _.25 Ins Home PgUp _.25 Num N/=/ N*=* N-=-"),
        (2.25, "Tab:1.5 Q W E R T Y U I O P [ ] \\:1.5 _.25 Del End PgDn _.25 N7=7 N8=8 N9=9 N+=+:1:2"),
        (3.25, "Caps:1.75 A S D F G H J K L ; ' Enter:2.25 _3.5 N4=4 N5=5 N6=6"),
        (4.25, "LShift=Shift:2.25 Z X C V B N M , . / RShift=Shift:2.75 _1.25 Up=↑ _1.25 N1=1 N2=2 N3=3 NEnter=Enter:1:2"),
        (5.25, "LCtrl=Ctrl:1.25 Win:1.25 LAlt=Alt:1.25 Space=:6.25 RAlt=Alt:1.25 Fn:1.25 Menu:1.25 RCtrl=Ctrl:1.25 _.25 Left=← Down=↓ Right=→ _.25 N0=0:2 N.=."),
    ];

    public static IEnumerable<(string id, string label, double x, double y, double w, double h)> Keys()
    {
        foreach (var (y, row) in Data)
        {
            double x = 0;
            foreach (var token in row.Split(' '))
            {
                if (token.Length > 1 && token[0] == '_' && double.TryParse(token[1..], NumberStyles.Float, CultureInfo.InvariantCulture, out double gap))
                {
                    x += gap;
                    continue;
                }
                var parts = token.Split(':');
                string head = parts[0], id = head, label = head;
                int eq = head.IndexOf('=', 1);
                if (eq > 0) { id = head[..eq]; label = head[(eq + 1)..]; }
                double w = parts.Length > 1 ? double.Parse(parts[1], CultureInfo.InvariantCulture) : 1;
                double h = parts.Length > 2 ? double.Parse(parts[2], CultureInfo.InvariantCulture) : 1;
                yield return (id, label, x, y, w, h);
                x += w;
            }
        }
    }
}

/// <summary>Device drawings: soft-shaded vector art in neutral greys. Each returns a canvas of a fixed size.</summary>
public static class Art
{
    private static Brush Body()
    {
        var b = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
        b.GradientStops.Add(new GradientStop { Color = Pal.ArtTop, Offset = 0 });
        b.GradientStops.Add(new GradientStop { Color = Pal.ArtBottom, Offset = 1 });
        return b;
    }

    private static Brush Stroke => Pal.B(Pal.ArtStroke);
    private static Brush Detail => Pal.B(Pal.ArtDetail);
    private static Brush Soft => Pal.B(Pal.ArtSoft);

    private static T Put<T>(Canvas c, T e, double x = 0, double y = 0) where T : UIElement
    {
        Canvas.SetLeft(e, x);
        Canvas.SetTop(e, y);
        c.Children.Add(e);
        return e;
    }

    private static Rectangle Rect(double w, double h, double r, Brush? fill, Brush? stroke = null) =>
        new() { Width = w, Height = h, RadiusX = r, RadiusY = r, Fill = fill, Stroke = stroke, StrokeThickness = stroke is null ? 0 : 1 };

    private static ShapePath Path(string data, Brush? fill, Brush? stroke = null, double thickness = 1) =>
        new()
        {
            Data = Ui.Geo(data),
            Fill = fill,
            Stroke = stroke,
            StrokeThickness = thickness,
            StrokeStartLineCap = PenLineCap.Round,
            StrokeEndLineCap = PenLineCap.Round,
            StrokeLineJoin = PenLineJoin.Round,
        };

    /// <summary>Wrap a drawing so it scales to the given height.</summary>
    public static Viewbox Fit(Canvas art, double height) =>
        new() { Child = art, Height = height, Stretch = Stretch.Uniform, HorizontalAlignment = HorizontalAlignment.Center };

    /// <summary>
    /// Mouse seen from above, 180 x 300. Parts: left, right, wheel, speed button, front side, back side.
    /// The small ring near the palm is the only lit part; give it a brush to show the light.
    /// </summary>
    public static Canvas Mouse(out Shape[] parts, Brush? light = null)
    {
        var c = new Canvas { Width = 180, Height = 300 };
        parts = new Shape[6];
        var clear = new SolidColorBrush(Colors.Transparent);

        parts[4] = Put(c, Rect(16, 40, 5, Soft, Stroke), 7, 118);
        parts[5] = Put(c, Rect(16, 40, 5, Soft, Stroke), 7, 162);

        const string outline = "M90,6 C138,6 164,40 164,96 L164,200 C164,256 134,294 90,294 C46,294 16,256 16,200 L16,96 C16,40 42,6 90,6 Z";
        Put(c, Path(outline, Body(), Stroke));

        parts[0] = Put(c, Path("M89,7 C44,9 17,42 17,96 L17,131 C42,140 68,142 89,141 Z", clear));
        parts[1] = Put(c, Path("M91,7 C136,9 163,42 163,96 L163,131 C138,140 112,142 91,141 Z", clear));
        Put(c, Path("M16.5,131 C42,140 68,142 90,141 C112,142 138,140 163.5,131", null, Stroke)).IsHitTestVisible = false;
        Put(c, Path("M90,6.5 L90,141", null, Stroke)).IsHitTestVisible = false;

        Put(c, Rect(24, 66, 12, Detail), 78, 42);
        parts[2] = Put(c, Rect(14, 42, 7, Soft, Stroke), 83, 49);
        for (int i = 0; i < 3; i++) Put(c, Rect(8, 1, 0, Stroke), 86, 60 + i * 10).IsHitTestVisible = false;
        parts[3] = Put(c, Rect(16, 18, 5, Soft, Stroke), 82, 114);

        Put(c, new Ellipse { Width = 20, Height = 20, Stroke = light ?? Stroke, StrokeThickness = 2 }, 80, 228).IsHitTestVisible = false;
        return c;
    }

    /// <summary>Small keyboard, 300 x 96.</summary>
    public static Canvas Keyboard()
    {
        var c = new Canvas { Width = 300, Height = 96 };
        Put(c, Rect(300, 96, 9, Pal.B(Pal.ArtBottom), Stroke));
        const double u = 12.4, ox = 10.5, oy = 9.5;
        var cap = Pal.B(Pal.ArtTop);
        var edge = Pal.B(Pal.ArtStroke, Pal.Dark ? (byte)0 : (byte)150);
        foreach (var k in KeyLayout.Keys())
        {
            Put(c, Rect(k.w * u - 1.6, k.h * u - 1.6, 2, cap, edge), ox + k.x * u, oy + k.y * u).StrokeThickness = 0.5;
        }
        return c;
    }

    /// <summary>Headset seen from the front, 220 x 220.</summary>
    public static Canvas Headset()
    {
        var c = new Canvas { Width = 220, Height = 220 };
        const string band = "M38,118 C38,10 182,10 182,118";
        Put(c, Path(band, null, Stroke, 14));
        Put(c, Path(band, null, Soft, 12));
        Put(c, Path("M36,186 C36,212 62,214 82,208", null, Stroke, 3));
        Put(c, Rect(14, 9, 4.5, Pal.B(Pal.ArtStroke)), 78, 203);
        Put(c, Rect(14, 70, 7, Detail), 52, 111);
        Put(c, Rect(14, 70, 7, Detail), 154, 111);
        Put(c, Rect(40, 86, 18, Body(), Stroke), 16, 103);
        Put(c, Rect(40, 86, 18, Body(), Stroke), 164, 103);
        return c;
    }

    /// <summary>Desk microphone, 160 x 220.</summary>
    public static Canvas Microphone()
    {
        var c = new Canvas { Width = 160, Height = 220 };
        Put(c, Path("M36,62 L36,104 C36,146 124,146 124,104 L124,62", null, Stroke, 4));
        Put(c, Rect(6, 56, 0, Pal.B(Pal.ArtStroke)), 77, 136);
        Put(c, new Ellipse { Width = 92, Height = 18, Fill = Body(), Stroke = Stroke, StrokeThickness = 1 }, 34, 186);
        Put(c, Rect(58, 114, 29, Body(), Stroke), 51, 12);
        for (int i = 0; i < 5; i++) Put(c, Rect(34, 1, 0, Stroke), 63, 32 + i * 9);
        Put(c, Rect(58, 1, 0, Stroke), 51, 84);
        Put(c, new Ellipse { Width = 6, Height = 6, Fill = Detail }, 77, 100);
        return c;
    }

    /// <summary>PC tower with a glass side, 160 x 220.</summary>
    public static Canvas Tower()
    {
        var c = new Canvas { Width = 160, Height = 220 };
        Put(c, Rect(20, 5, 2, Pal.B(Pal.ArtStroke)), 38, 208);
        Put(c, Rect(20, 5, 2, Pal.B(Pal.ArtStroke)), 102, 208);
        Put(c, Rect(116, 200, 10, Body(), Stroke), 22, 10);
        Put(c, Rect(92, 148, 5, Detail), 34, 22);
        for (int i = 0; i < 3; i++)
        {
            Put(c, new Ellipse { Width = 34, Height = 34, Stroke = Stroke, StrokeThickness = 1, Fill = Soft }, 82, 30 + i * 46);
            Put(c, new Ellipse { Width = 8, Height = 8, Fill = Detail }, 95, 43 + i * 46);
        }
        Put(c, Rect(34, 10, 2, Soft, Stroke), 42, 98);
        Put(c, Rect(34, 30, 2, Soft, Stroke), 42, 40);
        Put(c, new Ellipse { Width = 6, Height = 6, Fill = Stroke }, 77, 186);
        return c;
    }

    /// <summary>Graphics card, 240 x 120.</summary>
    public static Canvas GraphicsCard()
    {
        var c = new Canvas { Width = 240, Height = 120 };
        Put(c, Rect(7, 88, 2, Pal.B(Pal.ArtStroke)), 12, 16);
        Put(c, Rect(72, 8, 1, Pal.B(Pal.ArtStroke)), 56, 95);
        Put(c, Rect(206, 74, 10, Body(), Stroke), 22, 22);
        for (int i = 0; i < 3; i++)
        {
            Put(c, new Ellipse { Width = 50, Height = 50, Fill = Detail }, 37 + i * 63, 34);
            Put(c, new Ellipse { Width = 14, Height = 14, Fill = Soft, Stroke = Stroke, StrokeThickness = 1 }, 55 + i * 63, 52);
        }
        return c;
    }
}
