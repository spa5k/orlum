// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;

namespace Lightsmith.Design.Screens;

/// <summary>Mouse: a labelled picture next to a "what it does" list; pointer speed; battery and sleep.</summary>
public sealed class MouseScreen : Screen
{
    private readonly Shape[] _zones;
    private readonly Brush?[] _zoneFill = new Brush?[6];
    private readonly Border[] _rows = new Border[6];
    private readonly Border[] _tags = new Border[6];
    private readonly TextBlock[] _tagText = new TextBlock[6];
    private readonly Line[] _leaders = new Line[6];
    private readonly ComboBox[] _combos = new ComboBox[6];
    private readonly TextBlock _hint = Ui.T("", 12, Pal.Warn, wrap: true);
    private int _hover = -1;

    public MouseScreen() : base("Mouse", null)
    {
        // ---- Picture and buttons ----
        var picture = BuildPicture(out _zones);
        var caption = Hero(picture, "SC900 Pro", BatteryStatus(State.MouseBattery, "About 46 hours left"), Ui.Connected("Connected · Wireless"));
        caption.Margin = new Thickness(0, 4, 0, 8);

        var reset = new HyperlinkButton { Content = "Reset all buttons", Padding = new Thickness(8, 4, 8, 4) };
        reset.Click += (_, _) =>
        {
            for (int i = 0; i < 6; i++) _combos[i].SelectedIndex = State.MouseDefaults[i];
        };
        var head = Ui.G("*,A", 12,
            Ui.V(2, Ui.T("Buttons", 16, semi: true), Ui.T("Pick a button on the picture, then choose what it does.", 12, Pal.Text2, wrap: true)),
            reset);
        var list = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
        list.Children.Add(head.Mar(12, 0, 0, 12));
        for (int i = 0; i < 6; i++) list.Children.Add(ButtonRow(i));
        list.Children.Add(_hint.Mar(12, 8, 12, 0));

        Add(Ui.Card(new Split(caption, list, 1, 1.05, 660, 24), 20).Mar(0, 20, 0, 0));
        Paint();

        // ---- Pointer ----
        Add(Ui.Section("Pointer"));
        RowView? speedRow = null;
        string SpeedText() => $"{SpeedName(State.DpiIndex)} · {State.DpiSteps[State.DpiIndex]} DPI";
        var speed = Ui.Slide(0, State.DpiSteps.Length - 1, State.DpiIndex, v =>
        {
            State.DpiIndex = (int)v;
            speedRow!.SetDesc(SpeedText());
        }, 220);
        speed.TickFrequency = 1;
        speed.TickPlacement = Microsoft.UI.Xaml.Controls.Primitives.TickPlacement.Outside;
        speed.Named("Pointer speed");
        var speedControl = Ui.H(12, Ui.T("Slow", 12, Pal.Text3), speed, Ui.T("Fast", 12, Pal.Text3));
        speedRow = new RowView("Pointer speed", SpeedText(), speedControl, "");
        Add(Ui.Rows(
            speedRow,
            new RowView("Smoothness", "Smoother movement uses a little more battery.",
                Ui.Combo(["Battery saver · 125 Hz", "Standard · 1000 Hz", "Smoothest · 4000 Hz"], State.PollIndex, i => State.PollIndex = i), "")));

        // ---- Battery and sleep ----
        Add(Ui.Section("Battery and sleep"));
        Add(Ui.Rows(
            new RowView("Go to sleep when not used", "The mouse wakes up as soon as you move it.",
                Ui.Combo(["After 1 minute", "After 5 minutes", "After 10 minutes", "After 30 minutes"], State.MouseSleepIndex, i => State.MouseSleepIndex = i), ""),
            new RowView("Tell me when the battery is low", "Shows a notification at 15%.",
                Ui.Toggle(State.MouseLowBatteryWarning, v => State.MouseLowBatteryWarning = v), "")));
    }

    private static string SpeedName(int i) => i switch { 0 or 1 => "Slow", 2 or 3 or 4 => "Medium", 5 or 6 => "Fast", _ => "Very fast" };

    /// <summary>The mouse with a hairline from each button to its plain-text name.</summary>
    private Viewbox BuildPicture(out Shape[] zones)
    {
        const double ox = 148, oy = 8, k = 0.8;
        var stage = new Canvas { Width = 440, Height = 256 };
        var mouse = Art.Mouse(out zones);
        mouse.RenderTransform = new ScaleTransform { ScaleX = k, ScaleY = k };
        Canvas.SetLeft(mouse, ox);
        Canvas.SetTop(mouse, oy);
        stage.Children.Add(mouse);
        for (int i = 0; i < 6; i++) _zoneFill[i] = zones[i].Fill;

        (int Index, bool Left, double X, double Y)[] spots =
        [
            (0, true, 52, 40), (4, true, 15, 138), (5, true, 15, 182),
            (1, false, 128, 40), (2, false, 90, 72), (3, false, 90, 123),
        ];
        foreach (var (index, left, x, y) in spots)
        {
            double ax = ox + x * k, ay = oy + y * k;
            double edge = left ? 136 : 304;
            _leaders[index] = new Line { X1 = edge, Y1 = ay, X2 = ax, Y2 = ay, Stroke = Ui.B(Pal.Text3), StrokeThickness = 1, IsHitTestVisible = false };
            stage.Children.Add(_leaders[index]);
            var dot = new Ellipse { Width = 5, Height = 5, Fill = Ui.B(Pal.Text2), IsHitTestVisible = false };
            Canvas.SetLeft(dot, ax - 2.5);
            Canvas.SetTop(dot, ay - 2.5);
            stage.Children.Add(dot);

            _tagText[index] = Ui.T(State.MouseButtons[index], 13, Pal.Text2);
            _tagText[index].HorizontalAlignment = left ? HorizontalAlignment.Right : HorizontalAlignment.Left;
            _tags[index] = new Border
            {
                Width = 128, Height = 26, CornerRadius = new CornerRadius(5), Padding = new Thickness(6, 0, 6, 1),
                Background = Ui.B(Colors.Transparent), Child = _tagText[index],
            };
            Canvas.SetLeft(_tags[index], left ? edge - 4 - 128 : edge + 4);
            Canvas.SetTop(_tags[index], ay - 13);
            stage.Children.Add(_tags[index]);

            int idx = index;
            foreach (UIElement el in new UIElement[] { zones[index], _tags[index] })
            {
                el.Tapped += (_, _) => Select(idx);
                el.PointerEntered += (_, _) => { _hover = idx; Paint(); };
                el.PointerExited += (_, _) => { _hover = -1; Paint(); };
            }
        }
        return new Viewbox { Child = stage, Stretch = Stretch.Uniform, StretchDirection = StretchDirection.DownOnly, MaxWidth = 440 };
    }

    private Border ButtonRow(int i)
    {
        var combo = Ui.Combo(State.MouseActions, State.MouseAssign[i], v => { State.MouseAssign[i] = v; Select(i); }, 210);
        combo.GotFocus += (_, _) => Select(i);
        combo.Named($"{State.MouseButtons[i]} does");
        _combos[i] = combo;
        var row = new Border
        {
            Child = Ui.G("*,A", 12, Ui.T(State.MouseButtons[i]), combo),
            Padding = new Thickness(12, 6, 6, 6),
            CornerRadius = new CornerRadius(6),
            Background = Ui.B(Colors.Transparent),
        };
        row.Tapped += (_, _) => Select(i);
        row.PointerEntered += (_, _) => { _hover = i; Paint(); };
        row.PointerExited += (_, _) => { _hover = -1; Paint(); };
        _rows[i] = row;
        return row;
    }

    private void Select(int i)
    {
        State.MouseSelected = i;
        Paint();
    }

    private void Paint()
    {
        for (int i = 0; i < 6; i++)
        {
            bool sel = i == State.MouseSelected, hot = i == _hover;
            _zones[i].Fill = sel ? Ui.B(Pal.A(Pal.Accent, 0xD8)) : hot ? Ui.B(Pal.A(Pal.Accent, 0x48)) : _zoneFill[i];
            _rows[i].Background = Ui.B(sel ? Pal.AccentSoft : hot ? Pal.Hover : Colors.Transparent);
            _tags[i].Background = Ui.B(sel ? Pal.AccentSoft : hot ? Pal.Hover : Colors.Transparent);
            _tagText[i].Foreground = Ui.B(sel ? Pal.Text : Pal.Text2);
            _tagText[i].FontWeight = sel ? FontWeights.SemiBold : FontWeights.Normal;
            _leaders[i].Stroke = Ui.B(sel ? Pal.Accent : Pal.Text3);
        }
        bool canClick = State.MouseAssign.Contains(0);
        _hint.Text = canClick ? "" : "No button is set to Click. Set one so you can still use your mouse.";
        _hint.Visibility = canClick ? Visibility.Collapsed : Visibility.Visible;
    }
}
