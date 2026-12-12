// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Lightsmith.Design.Screens;

/// <summary>System health: a plain-words summary, live temperature and load charts, and each fan's status.</summary>
public sealed class HealthScreen : Screen
{
    private readonly List<HistoryChart> _charts = [];
    private readonly List<Action> _updates = [];
    private readonly List<(RotateTransform Spin, Func<double> Rpm)> _spins = [];
    private readonly Border _summaryBadge;
    private readonly FontIcon _summaryIcon = Ui.Icon("", 20);
    private readonly TextBlock _summaryTitle = Ui.Big("", 20);
    private readonly TextBlock _summaryText = Ui.T("", 13, Pal.Text2, wrap: true);

    public HealthScreen() : base("System health", "A live look at how warm and how busy your PC is.")
    {
        // ---- Summary ----
        _summaryBadge = new Border { Width = 44, Height = 44, CornerRadius = new CornerRadius(22), Child = _summaryIcon, VerticalAlignment = VerticalAlignment.Center };
        var summary = Ui.G("A,*,A", 16, _summaryBadge, Ui.V(2, _summaryTitle, _summaryText).Mid(), Ui.T("Updated every second", 12, Pal.Text3));
        Add(Ui.Card(summary, 20).Mar(0, 24, 0, 0));

        // ---- Temperatures ----
        Add(Ui.Section("Temperatures", "Under 80 °C is comfortable for everyday use."));
        Add(new Split(
            TempCard("Processor", () => State.CpuTemp, State.CpuTempHistory),
            TempCard("Graphics card", () => State.GpuTemp, State.GpuTempHistory), 1, 1, 620));

        // ---- Load ----
        Add(Ui.Section("How busy it is", "Higher means your PC is working harder."));
        var cpuLoad = Ui.T("", 13, Pal.Text2);
        var gpuLoad = Ui.T("", 13, Pal.Text2);
        var legend = Ui.H(20,
            Ui.H(8, LegendLine(Pal.Accent), Ui.T("Processor", 13), cpuLoad),
            Ui.H(8, LegendLine(Pal.Text2), Ui.T("Graphics card", 13), gpuLoad));
        var load = new HistoryChart(0, 100, "%", 132)
            .Add(State.CpuLoadHistory.Values)
            .Add(State.GpuLoadHistory.Values, () => Pal.Text2, area: false);
        _charts.Add(load);
        _updates.Add(() =>
        {
            cpuLoad.Text = $"{State.CpuLoad:0}%";
            gpuLoad.Text = $"{State.GpuLoad:0}%";
        });
        Add(Ui.Card(Ui.V(12, legend, load), 16));

        // ---- Fans ----
        Add(Ui.Section("Fans", $"Fan mode: {State.FanSummary}."));
        var rows = new List<FrameworkElement>();
        foreach (var fan in State.Fans)
        {
            var icon = Art.Fan(32, out var spin);
            _spins.Add((spin, fan.Rpm));
            var text = Ui.V(1, Ui.T(fan.Name), Ui.T(fan.Where, 12, Pal.Text2));
            text.VerticalAlignment = VerticalAlignment.Center;
            var rpm = Ui.T("", 13);
            rpm.TextAlignment = TextAlignment.Right;
            var bar = Ui.Bar(0, 120, Pal.Accent, 4);
            var dot = Ui.Dot(Pal.Good);
            var status = Ui.T("", 13, Pal.Text2);
            var g = Ui.G("A,*,80,120,150", 16, icon, text, rpm, bar.Root, Ui.H(8, dot, status));
            g.Padding = new Thickness(20, 10, 20, 10);
            g.MinHeight = 60;
            rows.Add(g);
            _updates.Add(() =>
            {
                double value = fan.Rpm();
                rpm.Text = value == 0 ? "0 rpm" : $"{value:0} rpm";
                bar.Fill.Width = 120 * Math.Clamp(fan.Percent(), 0, 100) / 100;
                status.Text = value == 0 ? "Resting" : "Working normally";
                dot.Fill = Ui.B(value == 0 ? Pal.Text3 : Pal.Good);
            });
        }
        Add(Ui.Rows([.. rows]));
        var curve = new HyperlinkButton { Content = "Change how fast the fans spin", Padding = new Thickness(8, 4, 8, 4), Margin = new Thickness(8, 8, 0, 0) };
        curve.Click += (_, _) => Window.Navigate("pc", 1);
        Add(curve);

        Tick();
        Every(1000, Tick);
        Frame((_, dt) =>
        {
            foreach (var (spin, rpm) in _spins) spin.Angle = (spin.Angle + rpm() * 0.16 * dt) % 360;
        });
    }

    private static Border LegendLine(Windows.UI.Color c) => new() { Width = 14, Height = 2, CornerRadius = new CornerRadius(1), Background = Ui.B(c), VerticalAlignment = VerticalAlignment.Center };

    private Border TempCard(string name, Func<double> temp, History history)
    {
        var value = Ui.Big();
        var unit = Ui.T("°C", 13, Pal.Text2).Mar(0, 0, 0, 5);
        unit.VerticalAlignment = VerticalAlignment.Bottom;
        var dot = Ui.Dot(Pal.Good);
        var word = Ui.T("", 13, Pal.Text2);
        var chart = new HistoryChart(30, 90, "°", 132).Add(history.Values);
        _charts.Add(chart);
        _updates.Add(() =>
        {
            double t = temp();
            value.Text = $"{t:0}";
            word.Text = t < 60 ? "Cool" : t < 80 ? "Comfortable" : "Running warm";
            dot.Fill = Ui.B(t < 80 ? Pal.Good : Pal.Warn);
        });
        var head = Ui.G("*,A", 12, Ui.V(2, Ui.T(name, 13, Pal.Text2), Ui.H(6, value, unit)), Ui.H(8, dot, word));
        return Ui.Card(Ui.V(10, head, chart), 16);
    }

    private void Tick()
    {
        foreach (var u in _updates) u();
        foreach (var c in _charts) c.Redraw();

        bool warm = State.CpuTemp >= 80 || State.GpuTemp >= 80;
        _summaryTitle.Text = warm ? "Running warm" : "Everything is normal";
        _summaryText.Text = warm
            ? "Your PC is working hard. The fans will speed up to cool it down."
            : $"Temperatures are comfortable and all {State.Fans.Length} fans are working.";
        _summaryIcon.Glyph = warm ? "" : "";
        _summaryIcon.Foreground = Ui.B(warm ? Pal.Warn : Pal.Good);
        _summaryBadge.Background = Ui.B(Pal.A(warm ? Pal.Warn : Pal.Good, 0x24));
    }
}
