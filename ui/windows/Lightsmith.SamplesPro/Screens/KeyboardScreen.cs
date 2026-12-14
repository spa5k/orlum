// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.System;
using Windows.UI;

namespace Lightsmith.SamplesPro.Screens;

/// <summary>Keyboard: select keys on the drawing, colour them, pick a light style, and change what a key does.</summary>
public sealed class KeyboardScreen : Screen
{
    private const double Unit = 44, Gap = 4;

    private sealed class Key
    {
        public string Id = "", Label = "";
        public double X, Y, W;
        public VirtualKey Vk;
        public Border Cap = null!;
        public SolidColorBrush Fill = null!, Bar = null!;
        public TranslateTransform Move = null!;
        public Border Mark = null!;
        public bool Down;
        public double Flash;
    }

    private static readonly string[] Remaps =
    [
        "Its normal job", "Play or pause", "Next song", "Previous song", "Volume up", "Volume down", "Mute sound",
        "Open calculator", "Take a screenshot", "Copy", "Paste", "Nothing (switch this key off)",
    ];

    private readonly List<Key> _keys = [];
    private readonly Canvas _canvas = new() { Width = 18.5 * Unit - Gap, Height = 6.5 * Unit - Gap, Background = new SolidColorBrush(Colors.Transparent) };
    private readonly StackPanel _selPanel = new() { Spacing = 12 };
    private readonly TextBlock _colourLabel = Ui.Label("");
    private readonly SwatchPicker _swatches;
    private readonly Slider _speed;
    private readonly DispatcherTimer _anim;
    private bool _dragging;
    private double _time;

    public KeyboardScreen() : base("Keyboard", "Sample keyboard")
    {
        HeaderRight(Connected("Connected · USB"));
        BuildKeys();

        // ---- The keyboard ----
        var deck = new Border
        {
            Child = new Viewbox { Child = _canvas, Stretch = Stretch.Uniform, MaxHeight = 272 },
            Background = Ui.B(Pal.Dark ? Color.FromArgb(0x40, 0, 0, 0) : Color.FromArgb(0x0C, 0, 0, 0)),
            CornerRadius = new CornerRadius(10),
            Padding = new Thickness(12),
        };
        var quick = Ui.H(8, Ui.T("Select", 13, Pal.Text2).Mar(0, 0, 4, 0));
        foreach (var (name, pick) in new (string, Func<Key, bool>)[]
        {
            ("All keys", _ => true),
            ("Letters", k => k.Label.Length == 1 && char.IsLetter(k.Label[0])),
            ("W A S D", k => k.Label is "W" or "A" or "S" or "D"),
            ("Arrows", k => k.Label is "↑" or "↓" or "←" or "→"),
            ("None", _ => false),
        })
        {
            var b = new Button { Content = name, Padding = new Thickness(10, 4, 10, 5), FontSize = 13 };
            b.Click += (_, _) =>
            {
                State.KeySelection.Clear();
                foreach (var k in _keys.Where(pick)) State.KeySelection.Add(k.Id);
                SelectionChanged();
            };
            quick.Children.Add(b);
        }
        var hint = Ui.T("Click or drag to select. Ctrl adds more.", 12, Pal.Text3).Right();
        var tools = Ui.G("A,*", 16, quick, hint);
        tools.Margin = new Thickness(4, 12, 4, 0);
        Add(Ui.Card(Ui.V(0, deck, tools), 12).Mar(0, 24, 0, 0));

        // ---- Lighting (left) and the selected key (right) ----
        var style = new Segmented(["Solid", "Breathing", "Wave", "On press"], State.KeyStyle, stretch: true);
        _swatches = new SwatchPicker(State.LightColor);
        _swatches.Picked += ApplyColour;
        _speed = Ui.Slide(5, 100, State.KeySpeed, v => State.KeySpeed = v, 180);
        _speed.IsEnabled = State.KeyStyle != 0;
        style.Changed += i =>
        {
            State.KeyStyle = i;
            _speed.IsEnabled = i != 0;
            PaintAll();
        };
        var brightness = Ui.SlideWithValue(5, 100, State.Brightness, v => $"{v:0}%", v => { State.Brightness = v; State.LightsOn = true; PaintAll(); }, 180);

        var lighting = Ui.V(0,
            Ui.T("Lighting", 16, semi: true),
            Ui.Label("Light style").Mar(0, 16, 0, 8),
            style,
            _colourLabel.Mar(0, 16, 0, 6),
            _swatches,
            Ui.G("*,A", 12, Ui.T("Brightness"), brightness).Mar(0, 16, 0, 0),
            Ui.G("*,A", 12, Ui.T("Speed"), _speed).Mar(0, 4, 0, 0));

        var selected = Ui.V(16, Ui.T("Selected keys", 16, semi: true), _selPanel);
        Add(new Split(Ui.Card(lighting), Ui.Card(selected), 1.25, 1, 640).Mar(0, 16, 0, 0));

        _canvas.PointerPressed += OnPressed;
        _canvas.PointerMoved += OnMoved;
        _canvas.PointerReleased += (_, e) => { _dragging = false; _canvas.ReleasePointerCapture(e.Pointer); };
        _canvas.PointerCaptureLost += (_, _) => _dragging = false;

        if (App.Demo && State.KeySelection.Count == 0)
        {
            foreach (var id in new[] { "W", "A", "S", "D" })
            {
                State.KeySelection.Add(id);
                State.KeyColors[id] = SwatchPicker.Swatches[5].Color;
            }
            State.KeyRemaps["F9"] = 1;
        }

        SelectionChanged();
        _anim = Every(33, Animate);
    }

    // ---- Layout -----------------------------------------------------------------------------

    private void BuildKeys()
    {
        static VirtualKey Vk(int code) => (VirtualKey)code;

        void Row(double y, double x, params (string Label, double W, VirtualKey Vk)[] keys)
        {
            foreach (var (label, w, vk) in keys)
            {
                if (label.Length > 0) AddKey(label, x, y, w, vk);
                x += w;
            }
        }

        (string, double, VirtualKey) K(string label, double w = 1, int vk = 0)
        {
            VirtualKey key = vk != 0 ? Vk(vk)
                : label.Length == 1 && char.IsLetter(label[0]) ? VirtualKey.A + (label[0] - 'A')
                : label.Length == 1 && char.IsDigit(label[0]) ? VirtualKey.Number0 + (label[0] - '0')
                : VirtualKey.None;
            return (label, w, key);
        }
        (string, double, VirtualKey) Space(double w) => ("", w, VirtualKey.None);

        Row(0, 0, K("Esc", 1, 27), Space(1), K("F1", 1, 112), K("F2", 1, 113), K("F3", 1, 114), K("F4", 1, 115), Space(0.5),
            K("F5", 1, 116), K("F6", 1, 117), K("F7", 1, 118), K("F8", 1, 119), Space(0.5),
            K("F9", 1, 120), K("F10", 1, 121), K("F11", 1, 122), K("F12", 1, 123), Space(0.5),
            K("PrtSc", 1, 44), K("ScrLk", 1, 145), K("Pause", 1, 19));
        Row(1.5, 0, K("`", 1, 192), K("1"), K("2"), K("3"), K("4"), K("5"), K("6"), K("7"), K("8"), K("9"), K("0"), K("-", 1, 189), K("=", 1, 187), K("Back", 2, 8), Space(0.5),
            K("Ins", 1, 45), K("Home", 1, 36), K("PgUp", 1, 33));
        Row(2.5, 0, K("Tab", 1.5, 9), K("Q"), K("W"), K("E"), K("R"), K("T"), K("Y"), K("U"), K("I"), K("O"), K("P"), K("[", 1, 219), K("]", 1, 221), K("\\", 1.5, 220), Space(0.5),
            K("Del", 1, 46), K("End", 1, 35), K("PgDn", 1, 34));
        Row(3.5, 0, K("Caps", 1.75, 20), K("A"), K("S"), K("D"), K("F"), K("G"), K("H"), K("J"), K("K"), K("L"), K(";", 1, 186), K("'", 1, 222), K("Enter", 2.25, 13));
        Row(4.5, 0, K("Shift", 2.25, 16), K("Z"), K("X"), K("C"), K("V"), K("B"), K("N"), K("M"), K(",", 1, 188), K(".", 1, 190), K("/", 1, 191), K("Shift", 2.75, 161), Space(1.5),
            K("↑", 1, 38));
        Row(5.5, 0, K("Ctrl", 1.25, 17), K("Win", 1.25, 91), K("Alt", 1.25, 18), K("Space", 6.25, 32), K("Alt", 1.25, 165), K("Fn", 1.25), K("Menu", 1.25, 93), K("Ctrl", 1.25, 163), Space(0.5),
            K("←", 1, 37), K("↓", 1, 40), K("→", 1, 39));
    }

    private void AddKey(string label, double x, double y, double w, VirtualKey vk)
    {
        string id = label;
        while (_keys.Any(k => k.Id == id)) id += "2";

        var key = new Key { Id = id, Label = label, X = x * Unit, Y = y * Unit, W = w * Unit - Gap, Vk = vk };
        key.Fill = new SolidColorBrush();
        key.Bar = new SolidColorBrush();
        key.Move = new TranslateTransform();

        var text = Ui.T(label == "Space" ? "" : label, label.Length > 1 ? 10.5 : 12.5, Pal.Text);
        text.HorizontalAlignment = HorizontalAlignment.Center;
        text.Margin = new Thickness(0, 0, 0, 5);
        var bar = new Border
        {
            Height = Pal.Dark ? 4 : 5, CornerRadius = new CornerRadius(2.5), Background = key.Bar, VerticalAlignment = VerticalAlignment.Bottom,
            Margin = new Thickness(6, 0, 6, 4), BorderBrush = Ui.B(Pal.LedStroke), BorderThickness = new Thickness(Pal.Dark ? 0 : 1),
        };
        // A small dot marks keys whose job was changed.
        key.Mark = new Border
        {
            Width = 5, Height = 5, CornerRadius = new CornerRadius(2.5), Background = Ui.B(Pal.Accent),
            HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 4, 4, 0),
        };
        var inner = new Grid();
        inner.Children.Add(text);
        inner.Children.Add(bar);
        inner.Children.Add(key.Mark);

        key.Cap = new Border
        {
            Width = key.W, Height = Unit - Gap, CornerRadius = new CornerRadius(6), Background = key.Fill, Child = inner,
            RenderTransform = key.Move, IsHitTestVisible = false,
        };
        Canvas.SetLeft(key.Cap, key.X);
        Canvas.SetTop(key.Cap, key.Y);
        _canvas.Children.Add(key.Cap);
        _keys.Add(key);
    }

    // ---- Painting ---------------------------------------------------------------------------

    private Color ColourOf(Key k) => State.KeyColors.TryGetValue(k.Id, out var c) ? c : State.LightColor;

    private void Paint(Key k)
    {
        double strength = 0;
        if (State.LightsOn)
        {
            double speed = 0.6 + State.KeySpeed / 100 * 4;
            double f = State.KeyStyle switch
            {
                1 => 0.25 + 0.75 * (0.5 + 0.5 * Math.Sin(_time * speed)),
                2 => 0.25 + 0.75 * (0.5 + 0.5 * Math.Sin(k.X / 90 - _time * speed * 1.3)),
                3 => 0.12 + 0.88 * k.Flash,
                _ => 1,
            };
            strength = f * (0.3 + 0.7 * State.Brightness / 100);
        }

        var colour = ColourOf(k);
        var cap = Pal.Dark ? Color.FromArgb(255, 0x3D, 0x3D, 0x3D) : Color.FromArgb(255, 0xFD, 0xFD, 0xFD);
        var fill = Pal.Mix(cap, colour, (Pal.Dark ? 0.22 : 0.30) * strength);
        if (k.Down) fill = Pal.Mix(fill, Pal.Dark ? Colors.White : Colors.Black, 0.14);
        k.Fill.Color = fill;
        k.Bar.Color = Pal.Lit(colour, strength);
        k.Move.Y = k.Down ? 1.5 : 0;

        bool sel = State.KeySelection.Contains(k.Id);
        k.Cap.BorderThickness = new Thickness(sel ? 2 : 1);
        k.Cap.BorderBrush = Ui.B(sel ? Pal.Accent : Pal.Dark ? Color.FromArgb(0x1F, 255, 255, 255) : Color.FromArgb(0x2E, 0, 0, 0));
        k.Mark.Visibility = State.KeyRemaps.TryGetValue(k.Id, out int r) && r != 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    private void PaintAll()
    {
        foreach (var k in _keys) Paint(k);
    }

    private void Animate()
    {
        bool moving = State.KeyStyle is 1 or 2 || _keys.Any(k => k.Flash > 0);
        if (!moving) return;
        _time += 0.033;
        foreach (var k in _keys)
        {
            if (k.Flash > 0) k.Flash = Math.Max(0, k.Flash - 0.04);
            Paint(k);
        }
    }

    // ---- Selecting --------------------------------------------------------------------------

    private Key? KeyAt(Windows.Foundation.Point p) =>
        _keys.FirstOrDefault(k => p.X >= k.X && p.X <= k.X + k.W && p.Y >= k.Y && p.Y <= k.Y + Unit - Gap);

    private void OnPressed(object sender, PointerRoutedEventArgs e)
    {
        var key = KeyAt(e.GetCurrentPoint(_canvas).Position);
        bool ctrl = InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Control).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);
        if (key == null)
        {
            if (!ctrl) State.KeySelection.Clear();
        }
        else if (ctrl)
        {
            if (!State.KeySelection.Remove(key.Id)) State.KeySelection.Add(key.Id);
        }
        else
        {
            State.KeySelection.Clear();
            State.KeySelection.Add(key.Id);
            _dragging = true;
            _canvas.CapturePointer(e.Pointer);
        }
        SelectionChanged();
    }

    private void OnMoved(object sender, PointerRoutedEventArgs e)
    {
        if (!_dragging) return;
        var key = KeyAt(e.GetCurrentPoint(_canvas).Position);
        if (key != null && State.KeySelection.Add(key.Id)) SelectionChanged();
    }

    private void ApplyColour(Color c)
    {
        State.LightsOn = true;
        if (State.KeySelection.Count == 0)
        {
            State.LightColor = c;
            State.KeyColors.Clear();
        }
        else
        {
            foreach (var id in State.KeySelection) State.KeyColors[id] = c;
        }
        PaintAll();
    }

    private void SelectionChanged()
    {
        PaintAll();
        var sel = _keys.Where(k => State.KeySelection.Contains(k.Id)).ToList();
        _colourLabel.Text = sel.Count switch
        {
            0 => "Colour for all keys",
            1 => $"Colour for the {Name(sel[0])} key",
            _ => $"Colour for the {sel.Count} selected keys",
        };
        _swatches.Mark(sel.Count == 0 ? State.LightColor : sel.Select(ColourOf).Distinct().Count() == 1 ? ColourOf(sel[0]) : Colors.Transparent);

        _selPanel.Children.Clear();
        if (sel.Count == 0)
        {
            _selPanel.Children.Add(Ui.T("No key selected. Colours and styles apply to the whole keyboard.", 13, Pal.Text2, wrap: true));
            _selPanel.Children.Add(Ui.T("Select one key to change what it does.", 13, Pal.Text2, wrap: true));
            return;
        }

        var capText = Ui.T(sel.Count == 1 ? sel[0].Label : sel.Count.ToString(), sel.Count == 1 && sel[0].Label.Length > 2 ? 12 : 16, semi: true);
        capText.HorizontalAlignment = HorizontalAlignment.Center;
        var cap = new Border
        {
            Width = 48, Height = 48, CornerRadius = new CornerRadius(8), Child = capText,
            Background = Ui.B(Pal.Inset), BorderBrush = Ui.B(Pal.Accent), BorderThickness = new Thickness(2),
        };
        string title = sel.Count == 1 ? $"{Name(sel[0])} key" : $"{sel.Count} keys";
        string sub = sel.Count == 1 ? "Pick a colour on the left, or change its job below." : "Pick a colour on the left to paint them together.";
        var head = Ui.V(2, Ui.T(title, 14, semi: true), Ui.T(sub, 12, Pal.Text2, wrap: true));
        head.VerticalAlignment = VerticalAlignment.Center;
        _selPanel.Children.Add(Ui.G("A,*", 14, cap, head));

        if (sel.Count == 1)
        {
            var key = sel[0];
            State.KeyRemaps.TryGetValue(key.Id, out int current);
            var combo = Ui.Combo(Remaps, current, i =>
            {
                if (i == 0) State.KeyRemaps.Remove(key.Id); else State.KeyRemaps[key.Id] = i;
                Paint(key);
            }, double.NaN);
            combo.HorizontalAlignment = HorizontalAlignment.Stretch;
            _selPanel.Children.Add(Ui.V(6, Ui.Label("When I press this key, do"), combo));
        }

        var resetColour = new Button { Content = sel.Count == 1 ? "Reset this key" : "Reset these keys" };
        resetColour.Click += (_, _) =>
        {
            foreach (var k in sel)
            {
                State.KeyColors.Remove(k.Id);
                State.KeyRemaps.Remove(k.Id);
            }
            SelectionChanged();
        };
        _selPanel.Children.Add(resetColour);
    }

    private static string Name(Key k) => k.Label switch
    {
        "Back" => "Backspace",
        "Caps" => "Caps Lock",
        "PrtSc" => "Print Screen",
        "ScrLk" => "Scroll Lock",
        "Ins" => "Insert",
        "Del" => "Delete",
        "PgUp" => "Page Up",
        "PgDn" => "Page Down",
        "↑" => "Up arrow",
        "↓" => "Down arrow",
        "←" => "Left arrow",
        "→" => "Right arrow",
        _ => k.Label,
    };

    // ---- Typing on the real keyboard shows on the drawing -------------------------------------

    public override void OnKey(VirtualKey vk, bool down)
    {
        foreach (var k in _keys)
        {
            bool match = k.Vk == vk
                || (vk == VirtualKey.LeftShift && k.Id == "Shift") || (vk == VirtualKey.RightShift && k.Id == "Shift2")
                || (vk == VirtualKey.LeftControl && k.Id == "Ctrl") || (vk == VirtualKey.RightControl && k.Id == "Ctrl2")
                || (vk == VirtualKey.LeftMenu && k.Id == "Alt") || (vk == VirtualKey.RightMenu && k.Id == "Alt2")
                || (vk == VirtualKey.RightWindows && k.Id == "Win");
            if (!match) continue;
            k.Down = down;
            if (down) k.Flash = 1;
            Paint(k);
        }
    }
}
