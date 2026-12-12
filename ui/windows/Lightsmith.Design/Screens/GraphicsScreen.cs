// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Lightsmith.Design.Screens;

/// <summary>Graphics card: live temperature, fan speed and load with a minute of history, and its lighting.</summary>
public sealed class GraphicsScreen : Screen
{
    private readonly ArtBoard _card;
    private readonly List<HistoryChart> _charts = [];
    private readonly TextBlock _temp = Ui.Big(), _fan = Ui.Big(), _load = Ui.Big();
    private readonly TextBlock _tempNote = Ui.T("", 12, Pal.Text2), _fanNote = Ui.T("", 12, Pal.Text2), _loadNote = Ui.T("", 12, Pal.Text2);
    private readonly TextBlock _summary = Ui.T("", 13, Pal.Text2);
    private readonly StackPanel _lightHost = new();

    public GraphicsScreen() : base("Graphics card", null)
    {
        _card = Art.GraphicsCard(lit: true, rpm: () => State.GpuFanRpm);
        Add(Hero(Art.Fit(_card, 150), "Gigabyte GeForce RTX 5070 Ti", Ui.Connected("Inside this PC"), _summary));

        // ---- Right now ----
        var grid = new AutoGrid { MinItemWidth = 200, MaxColumns = 3 };
        grid.Children.Add(StatCard("Temperature", _temp, "°C", _tempNote, new HistoryChart(30, 90, "°", 104).Add(State.GpuTempHistory.Values)));
        grid.Children.Add(StatCard("Fan speed", _fan, "rpm", _fanNote, new HistoryChart(0, 2200, "", 104).Add(State.GpuFanHistory.Values)));
        grid.Children.Add(StatCard("How busy it is", _load, "%", _loadNote, new HistoryChart(0, 100, "%", 104).Add(State.GpuLoadHistory.Values)));
        Add(grid.Mar(0, 20, 0, 0));

        // ---- Lighting ----
        Add(Ui.Section("Lighting", "The light bar along the top edge of the card."));
        Add(_lightHost);
        BuildLighting();
        State.Changed += BuildLighting;

        // ---- Fans ----
        Add(Ui.Section("Fans"));
        Add(Ui.Rows(
            new RowView("Let the fans rest when the card is cool", "Below 50 °C the fans stop, so the card is silent.",
                Ui.Toggle(State.GpuFanStop, v => { State.GpuFanStop = v; Tick(); }), "")));

        Tick();
        Every(1000, Tick);
        Frame(_card.Paint);
    }

    public override void Dispose()
    {
        State.Changed -= BuildLighting;
        base.Dispose();
    }

    private void BuildLighting()
    {
        var editor = new LightEditor(() => State.LightFor(State.Gpu), () => State.CurrentScene = null);
        var left = Ui.Card(Ui.V(16, SyncNote(), editor));
        var right = Ui.Rows(
            new RowView("Lights on this card", null, Ui.Toggle(State.Gpu.On, v => State.Gpu.On = v)),
            new RowView("Brightness", null,
                Ui.SlideWithValue(5, 100, State.Brightness, v => $"{v:0}%", v => { State.Brightness = v; State.LightsOn = true; State.CurrentScene = null; }, 104)));
        right.VerticalAlignment = VerticalAlignment.Top;
        _lightHost.Children.Clear();
        _lightHost.Children.Add(new Split(left, right, 1.2, 1, 640));
    }

    private Border StatCard(string label, TextBlock value, string unit, TextBlock note, HistoryChart chart)
    {
        _charts.Add(chart);
        var u = Ui.T(unit, 13, Pal.Text2).Mar(0, 0, 0, 5);
        u.VerticalAlignment = VerticalAlignment.Bottom;
        return Ui.Card(Ui.V(2, Ui.T(label, 13, Pal.Text2), Ui.H(6, value, u), note, chart.Mar(0, 10, 0, 0)), 16);
    }

    private void Tick()
    {
        double temp = State.GpuTemp, load = State.GpuLoad;
        int rpm = State.GpuFanRpm;
        _temp.Text = $"{temp:0}";
        _fan.Text = rpm == 0 ? "0" : $"{rpm}";
        _load.Text = $"{load:0}";
        _tempNote.Text = temp < 60 ? "Cool" : temp < 80 ? "Comfortable" : "Running warm";
        _fanNote.Text = rpm == 0 ? "Resting, the card is cool" : rpm < 1300 ? "Quiet" : "Working hard";
        _loadNote.Text = load < 20 ? "Mostly idle" : load < 70 ? "Busy" : "Working hard";
        _summary.Text = temp < 80 ? "Everything is normal" : "Running warm";
        foreach (var c in _charts) c.Redraw();
    }
}
