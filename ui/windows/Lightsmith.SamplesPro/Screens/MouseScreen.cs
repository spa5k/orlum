// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Shapes;

namespace Lightsmith.SamplesPro.Screens;

/// <summary>Mouse: pick a button on the drawing and choose what it does; pointer speed; battery and sleep.</summary>
public sealed class MouseScreen : Screen
{
    private readonly Shape[] _zones = new Shape[6];
    private readonly Border[] _rows = new Border[6];
    private readonly ComboBox[] _combos = new ComboBox[6];
    private readonly TextBlock _hint = Ui.T("", 12, Pal.Text2, wrap: true);
    private int _hover = -1;

    public MouseScreen() : base("Mouse", "SC900 Pro")
    {
        HeaderRight(Ui.H(24, Connected("Connected · Wireless"), Ui.Battery(State.MouseBattery)));

        // ---- Buttons ----
        var reset = new HyperlinkButton { Content = "Reset all buttons", Padding = new Thickness(8, 4, 8, 4) };
        reset.Click += (_, _) =>
        {
            for (int i = 0; i < 6; i++) _combos[i].SelectedIndex = State.MouseDefaults[i];
        };
        Add(Ui.Section("Buttons", "Click a button on the mouse, then choose what it does.", reset));

        var list = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
        for (int i = 0; i < 6; i++) list.Children.Add(ButtonRow(i));
        list.Children.Add(_hint.Mar(12, 8, 12, 0));

        var drawing = new Viewbox { Child = Drawing(), Height = 280, Margin = new Thickness(24, 4, 24, 4), VerticalAlignment = VerticalAlignment.Center };
        var grid = Ui.G("260,*", 16, drawing, list);
        Add(Ui.Card(grid, 16));
        Paint();

        // ---- Pointer ----
        Add(Ui.Section("Pointer"));
        RowView? speedRow = null;
        string SpeedText() => $"{SpeedName(State.DpiIndex)} · {State.DpiSteps[State.DpiIndex]} DPI";
        var speed = Ui.Slide(0, State.DpiSteps.Length - 1, State.DpiIndex, v =>
        {
            State.DpiIndex = (int)v;
            speedRow!.SetDesc(SpeedText());
        }, 240);
        speed.TickFrequency = 1;
        speed.TickPlacement = Microsoft.UI.Xaml.Controls.Primitives.TickPlacement.Outside;
        var speedControl = Ui.H(12, Ui.T("Slow", 12, Pal.Text3), speed, Ui.T("Fast", 12, Pal.Text3));
        speedRow = new RowView("Pointer speed", SpeedText(), speedControl, "");
        Add(Ui.Rows(
            speedRow,
            new RowView("Smoothness", "Smoother movement uses a little more battery.",
                Ui.Combo(["Battery saver · 125 Hz", "Standard · 1000 Hz", "Smoothest · 4000 Hz"], State.PollIndex, i => State.PollIndex = i), "")));

        // ---- Battery and sleep ----
        Add(Ui.Section("Battery and sleep"));
        var bar = Ui.Bar(State.MouseBattery / 100.0, 160, Pal.Text2);
        Add(Ui.Rows(
            new RowView("Battery", "About 46 hours left", Ui.H(12, bar.Root, Ui.T($"{State.MouseBattery}%", 14)), ""),
            new RowView("Go to sleep when not used", "The mouse wakes up as soon as you move it.",
                Ui.Combo(["After 1 minute", "After 5 minutes", "After 10 minutes", "After 30 minutes"], State.MouseSleepIndex, i => State.MouseSleepIndex = i), ""),
            new RowView("Tell me when the battery is low", "Shows a notification at 15%.",
                Ui.Toggle(State.MouseLowBatteryWarning, v => State.MouseLowBatteryWarning = v), "")));
    }

    private static string SpeedName(int i) => i switch { 0 or 1 => "Slow", 2 or 3 or 4 => "Medium", 5 or 6 => "Fast", _ => "Very fast" };

    private Border ButtonRow(int i)
    {
        var combo = Ui.Combo(State.MouseActions, State.MouseAssign[i], v => { State.MouseAssign[i] = v; Select(i); }, 210);
        combo.GotFocus += (_, _) => Select(i);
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
            bool sel = i == State.MouseSelected;
            _zones[i].Fill = Ui.B(sel ? Pal.Accent : i == _hover ? Pal.IllHover : Pal.IllPart);
            _zones[i].Stroke = Ui.B(sel ? Pal.Accent : Pal.IllStroke);
            _rows[i].Background = Ui.B(sel ? Pal.AccentSoft : i == _hover ? Pal.Hover : Colors.Transparent);
        }
        bool canClick = State.MouseAssign.Contains(0);
        _hint.Text = canClick ? "" : "No button is set to Click. Set one so you can still use your mouse.";
        _hint.Foreground = Ui.B(Pal.Warn);
        _hint.Visibility = canClick ? Visibility.Collapsed : Visibility.Visible;
    }

    /// <summary>Top-down drawing of the mouse. Each button is a clickable part.</summary>
    private Canvas Drawing()
    {
        var c = new Canvas { Width = 220, Height = 346 };

        // Side buttons sit behind the body and peek out on the left.
        _zones[4] = Ui.Rect(1, 138, 26, 46, 7, Pal.IllPart, Pal.IllStroke);
        _zones[5] = Ui.Rect(0, 190, 26, 46, 7, Pal.IllPart, Pal.IllStroke);
        c.Children.Add(_zones[4]);
        c.Children.Add(_zones[5]);

        c.Children.Add(Ui.Shape("M110,8 C162,8 198,40 202,112 L206,232 C208,302 162,338 110,338 C58,338 12,302 14,232 L18,112 C22,40 58,8 110,8 Z", Pal.Ill, Pal.IllStroke));

        _zones[0] = Ui.Shape("M106,14 C64,17 31,46 27,112 L25,152 L106,152 Z", Pal.IllPart, Pal.IllStroke);
        _zones[1] = Ui.Shape("M114,14 C156,17 189,46 193,112 L195,152 L114,152 Z", Pal.IllPart, Pal.IllStroke);
        c.Children.Add(_zones[0]);
        c.Children.Add(_zones[1]);

        // A plate behind the wheel so it reads as one part.
        c.Children.Add(Ui.Rect(96, 40, 28, 100, 14, Pal.Ill));
        _zones[2] = Ui.Rect(100, 46, 20, 50, 10, Pal.IllPart, Pal.IllStroke);
        _zones[3] = Ui.Rect(102, 108, 16, 24, 6, Pal.IllPart, Pal.IllStroke);
        c.Children.Add(_zones[2]);
        c.Children.Add(_zones[3]);

        for (int i = 0; i < 6; i++)
        {
            int idx = i;
            _zones[i].Tapped += (_, _) => Select(idx);
            _zones[i].PointerEntered += (_, _) => { _hover = idx; Paint(); };
            _zones[i].PointerExited += (_, _) => { _hover = -1; Paint(); };
        }

        // A soft line where the palm rest begins.
        c.Children.Add(Ui.Shape("M40,236 C70,252 150,252 180,236", null, Pal.IllStroke, 1));
        return c;
    }
}
