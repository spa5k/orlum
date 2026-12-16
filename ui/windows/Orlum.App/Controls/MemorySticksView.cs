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
/// Memory sticks standing side by side, as seen through a case's side window, each with its light bar in its live
/// colours and its name under it. With more than one stick each is a button that picks that stick (<see cref="StickInvoked"/>);
/// the picked one is ringed in the accent colour.
/// </summary>
public sealed partial class MemorySticksView : UserControl
{
    private const double StickWidth = 54;
    private const double StickHeight = 200;
    private const double BarWidth = 16;
    private const double BarInset = 14;

    private static readonly Color Body = Color.FromArgb(255, 0x24, 0x26, 0x2c);
    private static readonly Color BodyEdge = Color.FromArgb(255, 0x3a, 0x3d, 0x45);
    private static readonly Color Off = Color.FromArgb(255, 0x3a, 0x3c, 0x42);

    private readonly StackPanel _row = new() { Orientation = Orientation.Horizontal, Spacing = 20, HorizontalAlignment = HorizontalAlignment.Center };
    private readonly List<Stick> _sticks = [];
    private int _selected = -1;

    public MemorySticksView()
    {
        IsTabStop = false;
        Content = _row;
    }

    /// <summary>A stick was clicked (its index).</summary>
    public event EventHandler<int>? StickInvoked;

    /// <summary>The ringed stick, or -1 for none (all sticks together).</summary>
    public int Selected
    {
        get => _selected;
        set
        {
            _selected = value;
            for (var i = 0; i < _sticks.Count; i++)
            {
                _sticks[i].SetSelected(i == value, this);
            }
        }
    }

    /// <summary>
    /// Draw <paramref name="names"/>.Count sticks; <paramref name="notes"/> is a line under a stick's name (null for
    /// none), and <paramref name="pickable"/> says which sticks are buttons.
    /// </summary>
    public void SetSticks(IReadOnlyList<string> names, IReadOnlyList<string?> notes, IReadOnlyList<bool> pickable)
    {
        _row.Children.Clear();
        _sticks.Clear();
        for (var i = 0; i < names.Count; i++)
        {
            var stick = new Stick(names[i], notes[i], pickable[i]);
            var index = i;
            if (stick.Button is { } button)
            {
                button.Click += (_, _) => StickInvoked?.Invoke(this, index);
            }
            stick.Element.VerticalAlignment = VerticalAlignment.Top;
            _sticks.Add(stick);
            _row.Children.Add(stick.Element);
        }
        Selected = _selected;
    }

    /// <summary>Show one frame of a stick: one colour per light, first light at the top (black is an unlit light).</summary>
    public void SetColors(int stick, IReadOnlyList<Color> colors)
    {
        if (stick >= 0 && stick < _sticks.Count)
        {
            _sticks[stick].SetColors(colors);
        }
    }

    /// <summary>What a stick shows, for screen readers ("Rainbow wave").</summary>
    public void SetDescription(int stick, string text)
    {
        if (stick >= 0 && stick < _sticks.Count)
        {
            _sticks[stick].SetDescription(text);
        }
    }

    private sealed class Stick
    {
        private readonly LinearGradientBrush _bar = new() { StartPoint = new Windows.Foundation.Point(0.5, 0), EndPoint = new Windows.Foundation.Point(0.5, 1) };
        private readonly LinearGradientBrush _glow = new() { StartPoint = new Windows.Foundation.Point(0.5, 0), EndPoint = new Windows.Foundation.Point(0.5, 1) };
        private string _status = "";
        private bool _chosen;
        private readonly Border _ring;
        private readonly TextBlock _name;
        private readonly FrameworkElement _image;
        private readonly string _title;

        public Stick(string name, string? note, bool pickable)
        {
            _title = name;
            // The light on the heat spreader: two soft layers around the bar.
            var wide = new Rectangle { Fill = _glow, Opacity = 0.14, RadiusX = 12, RadiusY = 12, Width = StickWidth - 10, Height = StickHeight - 2 * BarInset + 10 };
            var glow = new Rectangle { Fill = _glow, Opacity = 0.22, RadiusX = 8, RadiusY = 8, Width = BarWidth + 12, Height = StickHeight - 2 * BarInset + 6 };
            var body = new Rectangle
            {
                Width = StickWidth,
                Height = StickHeight,
                RadiusX = 6,
                RadiusY = 6,
                Fill = new SolidColorBrush(Body),
                Stroke = new SolidColorBrush(BodyEdge),
                StrokeThickness = 1,
            };
            var bar = new Rectangle { Fill = _bar, Width = BarWidth, Height = StickHeight - 2 * BarInset, RadiusX = 4, RadiusY = 4 };
            var drawing = new Grid { Width = StickWidth + 24, Height = StickHeight + 24 };
            foreach (var part in new FrameworkElement[] { body, wide, glow, bar })
            {
                part.HorizontalAlignment = HorizontalAlignment.Center;
                part.VerticalAlignment = VerticalAlignment.Center;
                drawing.Children.Add(part);
            }
            SetColors([]);

            _name = new TextBlock { Text = name, HorizontalAlignment = HorizontalAlignment.Center, Style = UiFactory.S(Res.TextStyle.Body) };
            var words = new StackPanel { Spacing = 0, HorizontalAlignment = HorizontalAlignment.Center };
            words.Children.Add(_name);
            if (note is not null)
            {
                var n = UiFactory.Caption(note);
                n.HorizontalAlignment = HorizontalAlignment.Center;
                words.Children.Add(n);
            }
            var content = new StackPanel { Spacing = 4 };
            content.Children.Add(drawing);
            content.Children.Add(words);

            _ring = new Border { BorderThickness = new Thickness(2), CornerRadius = new CornerRadius(8), Padding = new Thickness(4, 0, 4, 6), Child = content };
            _ring.BorderBrush = new SolidColorBrush(Colors.Transparent);
            if (pickable)
            {
                Button = new Button
                {
                    Content = _ring,
                    Padding = new Thickness(0),
                    Background = new SolidColorBrush(Colors.Transparent),
                    BorderThickness = new Thickness(0),
                };
                AutomationProperties.SetName(Button, name);
                AutomationProperties.SetHelpText(Button, note is null ? $"Change {name} on its own" : note);
                ToolTipService.SetToolTip(Button, $"Change {name} on its own");
                Element = Button;
                _image = Button;
            }
            else
            {
                AutomationProperties.SetName(_ring, name);
                Element = _ring;
                _image = _ring;
            }
        }

        public Button? Button { get; }

        public FrameworkElement Element { get; }

        public void SetSelected(bool selected, FrameworkElement theme)
        {
            _ring.BorderBrush = selected ? ThemeBrushes.Resolve(theme, Res.Brush.Accent) : new SolidColorBrush(Colors.Transparent);
            _name.FontWeight = selected ? Microsoft.UI.Text.FontWeights.SemiBold : Microsoft.UI.Text.FontWeights.Normal;
            _chosen = selected;
            Announce();
        }

        public void SetDescription(string text)
        {
            _status = text;
            Announce();
        }

        private void Announce()
        {
            AutomationProperties.SetItemStatus(_image, _chosen ? $"Chosen. {_status}" : _status);
            if (Button is null)
            {
                AutomationProperties.SetName(_ring, $"{_title}: {_status}");
            }
        }

        public void SetColors(IReadOnlyList<Color> colors)
        {
            var stops = _bar.GradientStops;
            var glow = _glow.GradientStops;
            var n = Math.Max(1, colors.Count);
            if (stops.Count != n)
            {
                stops.Clear();
                glow.Clear();
                for (var i = 0; i < n; i++)
                {
                    var offset = n == 1 ? 0.5 : (double)i / (n - 1);
                    stops.Add(new GradientStop { Offset = offset });
                    glow.Add(new GradientStop { Offset = offset });
                }
            }
            for (var i = 0; i < n; i++)
            {
                var c = colors.Count == 0 ? Off : colors[i];
                var lit = c.R + c.G + c.B >= 24;
                stops[i].Color = lit ? c : Off;
                glow[i].Color = lit ? c : Colors.Transparent;
            }
        }
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new GroupPeer(this);

    private sealed partial class GroupPeer(MemorySticksView owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Group;

        protected override string GetClassNameCore() => nameof(MemorySticksView);
    }
}
