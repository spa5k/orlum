// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;
using Orlum.App.Controls;
using Orlum.App.Models;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Shapes;

namespace Orlum.App.Views;

/// <summary>
/// The Graphics card page layout (design sample "Graphics card A"): a small picture with temperature, load, memory and
/// fans in big words beside it and one sentence on what that means, then one 10-minute chart (temperature, load or
/// memory) and a tile per fan, next to the side panel. Each fan's speed and rpm are one line. Only what the card
/// reports is shown.
/// </summary>
public sealed partial class DevicePage
{
    private const double GpuWindowSeconds = SensorHistory.RetentionSeconds;
    private const string GpuTemp = "temp.gpu";
    private const string GpuLoad = "load.gpu";
    private const string GpuMemory = "load.gpu_memory";

    private bool IsGpu => _kind == DeviceKinds.Gpu;

    // Built per page build (BuildGpu); cleared by DisposeGpu.
    private bool _gpuBuilt;
    private ReadingChart? _gpuChart;
    private TextBlock? _gpuChartNote;
    private string? _gpuChartId;
    private DispatcherQueueTimer? _gpuTimer;

    private void DisposeGpu()
    {
        _gpuTimer?.Stop();
        _gpuTimer = null;
        _gpuChart = null;
        _gpuChartNote = null;
        _gpuBuilt = false;
    }

    /// <summary>The charts offered, in order: id, tab name, axis (min, max, suffix, grows, step).</summary>
    private static readonly (string Id, string Name, double Min, double Max, string Suffix, double Step)[] GpuCharts =
    [
        (GpuTemp, "Temperature", 30, 60, "°", 10),
        (GpuLoad, "Load", 0, 100, "%", 10),
        (GpuMemory, "Memory", 0, 20, "%", 10),
    ];

    private static List<int> FanNumbers(string deviceId) =>
        App.Properties.GetSpecs(deviceId)
            .Select(s => SensorHistory.TryParseFanIndex(s.Id, ".rpm", out var n) || SensorHistory.TryParseFanIndex(s.Id, ".duty", out n) ? n : -1)
            .Where(n => n >= 0)
            .Distinct()
            .Order()
            .ToList();

    /// <summary>The 3D picture for the card's number of fans: its catalog entry's count, else the fans it reports.</summary>
    private static string GpuShape(CatalogDevice catalog, string deviceId) =>
        (catalog.Fans ?? FanNumbers(deviceId).Count) >= 3 ? "shapes/gpu-3fan" : "shapes/gpu-2fan";

    private static double? Number(string deviceId, string propertyId) => App.Properties.GetEntry(deviceId, propertyId)?.NumberValue;

    // ------------------------------------------------------------------ layout

    private void BuildGpu(DevicePagePlan plan)
    {
        DisposeMouse();
        _gpuBuilt = true;
        var device = _device!;
        Art.ShowCallouts = false;
        HeroSide.Content = BuildGpuFacts(device);

        var left = new StackPanel { Spacing = 12 };
        var charts = GpuCharts.Where(c => App.Properties.GetEntry(device.Id, c.Id) is not null).ToList();
        if (charts.Count > 0)
        {
            var card = BuildGpuChart(device, charts);
            left.Children.Add(card);
            PageLayout.RegisterSection("readings", "Last 10 minutes", card);
        }
        var fans = FanNumbers(device.Id);
        if (fans.Count > 0)
        {
            var section = BuildGpuFans(device, fans);
            left.Children.Add(section);
            PageLayout.RegisterSection("fans", "Fans", section);
        }

        // Readings not shown above (another temperature, power, clocks, …) stay available as rows.
        var shown = new HashSet<string>(GpuCharts.Select(c => c.Id), StringComparer.Ordinal);
        var more = plan.Sections.Where(s => s.Kind is DeviceSectionKind.Sensors or DeviceSectionKind.Fans)
            .SelectMany(s => s.Properties)
            .Where(p => !shown.Contains(p.Id) && !SensorHistory.IsFanRpm(p.Id) && !SensorHistory.IsFanDuty(p.Id))
            .Select(p => App.Properties.GetEntry(device.Id, p.Id))
            .OfType<PropertyEntry>()
            .ToList();
        if (more.Count > 0)
        {
            var rows = Rows("More readings", more);
            left.Children.Add(rows);
            PageLayout.RegisterSection("more-readings", "More readings", rows);
        }
        foreach (var section in plan.Sections.Where(s => s.Kind is not (DeviceSectionKind.Sensors or DeviceSectionKind.Fans or DeviceSectionKind.Battery)))
        {
            if (section.Kind == DeviceSectionKind.Lighting)
            {
                _lighting = new LightingSection(device, Art.ZoneNames);
                left.Children.Add(_lighting.Element);
                PageLayout.RegisterSection("lighting", "Lighting", _lighting.Element);
                continue;
            }
            foreach (var built in PropertySections.Build(section, device.Id, _kind, _sectionBindings))
            {
                left.Children.Add(built.Element);
                PageLayout.RegisterSection(built.Key, built.Title, built.Element);
            }
        }

        Action? moreLighting = device.Zones.Count > 0 ? () => PageLayout.BringSectionIntoView("lighting") : null;
        Sections.Children.Add(SideBySide(left, BuildDeviceSide(device, moreLighting, battery: false)));
        UpdateSidePanel();

        _gpuTimer = DispatcherQueue.CreateTimer();
        _gpuTimer.Interval = TimeSpan.FromSeconds(2);
        _gpuTimer.Tick += (_, _) => RefreshGpuChart();
        _gpuTimer.Start();
        RefreshGpuChart();
    }

    // ------------------------------------------------------------------ beside the picture

    /// <summary>Temperature, load, memory and fans in big words, then what they mean in one sentence.</summary>
    private FrameworkElement BuildGpuFacts(DeviceItem device)
    {
        var id = device.Id;
        var facts = new List<FrameworkElement>();
        var tracked = new List<PropertyEntry>();
        var updates = new List<Action>();

        void AddFact(string label, string propertyId, Func<double, string> note)
        {
            if (App.Properties.GetEntry(id, propertyId) is not { } entry)
            {
                return;
            }
            var (block, value, noteText) = Fact(label);
            updates.Add(() =>
            {
                value.Text = entry.Reading ?? "–";
                noteText.Text = entry.NumberValue is { } v ? note(v) : "";
                AutomationProperties.SetName(block, $"{label.ToLowerInvariant()} {value.Text}{(noteText.Text.Length > 0 ? $", {noteText.Text.ToLowerInvariant()}" : "")}");
            });
            tracked.Add(entry);
            facts.Add(block);
        }
        AddFact("TEMPERATURE", GpuTemp, TempWord);
        AddFact("LOAD", GpuLoad, LoadWord);
        AddFact("MEMORY", GpuMemory, _ => "In use");

        var fans = FanNumbers(id);
        if (fans.Count > 0)
        {
            var (block, value, note) = Fact("FANS");
            updates.Add(() =>
            {
                var (spinning, rpm) = FanState(id, fans);
                value.Text = spinning == 0 ? "Stopped" : string.Create(CultureInfo.CurrentCulture, $"{rpm:N0} rpm");
                note.Text = fans.Count == 1 ? (spinning == 0 ? "The fan" : "Spinning")
                    : spinning == 0 || spinning == fans.Count ? $"All {fans.Count} fans" : $"{spinning} of {fans.Count} fans spinning";
                AutomationProperties.SetName(block, $"Fans {value.Text}, {note.Text.ToLowerInvariant()}");
            });
            foreach (var n in fans)
            {
                tracked.AddRange(new[] { $"fan.{n}.rpm", $"fan.{n}.duty" }.Select(p => App.Properties.GetEntry(id, p)).OfType<PropertyEntry>());
            }
            facts.Add(block);
        }

        var factsGrid = new Grid { ColumnSpacing = 36 };
        for (var i = 0; i < facts.Count; i++)
        {
            factsGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Grid.SetColumn(facts[i], i);
            factsGrid.Children.Add(facts[i]);
        }

        // One sentence: why the numbers are what they are (mostly: why the fans read 0).
        var dot = new Ellipse { Width = 8, Height = 8, VerticalAlignment = VerticalAlignment.Center };
        var sentence = new TextBlock { Style = S("LsBodyTextStyle"), TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center };
        ThemeBrushes.Bind(sentence, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
        var line = new Grid { ColumnSpacing = 10 };
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        line.Children.Add(dot);
        Grid.SetColumn(sentence, 1);
        line.Children.Add(sentence);
        AutomationProperties.SetAccessibilityView(dot, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        updates.Add(() =>
        {
            var temp = Number(id, GpuTemp);
            sentence.Text = GpuSentence(temp, Number(id, GpuLoad), fans.Count > 0 ? FanState(id, fans) : null);
            line.Visibility = sentence.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
            dot.Fill = ThemeBrushes.Resolve(this, temp is >= 85 ? "LsWarnBrush" : "LsGoodBrush");
        });

        void UpdateAll()
        {
            foreach (var u in updates)
            {
                u();
            }
        }
        foreach (var e in tracked.Distinct())
        {
            _sectionBindings.Track(e, UpdateAll);
        }
        UpdateAll();

        var panel = new StackPanel { Spacing = 20, Margin = new Thickness(0, 8, 0, 8) };
        if (facts.Count > 0)
        {
            panel.Children.Add(factsGrid);
        }
        panel.Children.Add(line);
        return panel;
    }

    private static string TempWord(double c) => c switch { < 50 => "Cool", < 75 => "Warm", < 88 => "Hot", _ => "Very hot" };

    private static string LoadWord(double pct) => pct switch { < 10 => "Nearly idle", < 50 => "Light work", < 85 => "Busy", _ => "Working flat out" };

    /// <summary>How many fans spin and their average rpm (from rpm, else from speed when there is no rpm).</summary>
    private static (int Spinning, double Rpm) FanState(string deviceId, List<int> fans)
    {
        var spinning = 0;
        var rpms = new List<double>();
        foreach (var n in fans)
        {
            var rpm = Number(deviceId, $"fan.{n}.rpm");
            var duty = Number(deviceId, $"fan.{n}.duty");
            if (rpm is > 0 || rpm is null && duty is > 0)
            {
                spinning++;
                if (rpm is { } r)
                {
                    rpms.Add(r);
                }
            }
        }
        return (spinning, rpms.Count > 0 ? Math.Round(rpms.Average() / 10) * 10 : 0);
    }

    private static string GpuSentence(double? temp, double? load, (int Spinning, double Rpm)? fans)
    {
        if (temp is null && load is null)
        {
            return "";
        }
        var idle = load is < 10;
        if (fans is { Spinning: 0 })
        {
            return temp is < 60
                ? $"Quiet and cool. The card is {(idle ? "nearly idle" : "lightly used")}, so its fans are stopped."
                : "The fans are stopped. They start by themselves when the card needs cooling.";
        }
        if (fans is { } f)
        {
            var rpm = f.Rpm > 0 ? string.Create(CultureInfo.CurrentCulture, $" at about {f.Rpm:N0} rpm") : "";
            return temp is >= 85 ? $"Running hot. The fans are working{rpm} to cool it." : $"The fans are cooling the card{rpm}.";
        }
        return temp is { } t ? $"{TempWord(t)} and {LoadWord(load ?? 0).ToLowerInvariant()}." : "";
    }

    // ------------------------------------------------------------------ chart

    private Border BuildGpuChart(DeviceItem device, List<(string Id, string Name, double Min, double Max, string Suffix, double Step)> charts)
    {
        var title = new TextBlock { Text = "Last 10 minutes", Style = S("LsBodyStrongTextStyle"), VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetHeadingLevel(title, Microsoft.UI.Xaml.Automation.Peers.AutomationHeadingLevel.Level2);
        var picker = new SegmentedControl();
        foreach (var c in charts)
        {
            picker.Items.Add(c.Name);
        }
        AutomationProperties.SetName(picker, "Show");
        var head = new Grid { ColumnSpacing = 12 };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.Children.Add(title);
        Grid.SetColumn(picker, 1);
        head.Children.Add(picker);

        _gpuChart = new ReadingChart { WindowSeconds = GpuWindowSeconds, Margin = new Thickness(0, 12, 0, 0) };
        _gpuChartNote = new TextBlock { Style = S("LsCaptionTextStyle"), TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 6, 0, 0) };
        ThemeBrushes.Bind(_gpuChartNote, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");

        void Show(int index)
        {
            var c = charts[Math.Clamp(index, 0, charts.Count - 1)];
            _gpuChartId = c.Id;
            _gpuChart!.AccessibleName = $"{c.Name} over the last 10 minutes";
            _gpuChart.ConfigureAxis(c.Min, c.Max, c.Suffix, autoExpandMax: true, autoShrinkMin: true, expandStep: c.Step, hardMax: c.Suffix == "%" ? 100 : 120);
            RefreshGpuChart();
        }
        picker.SelectionChanged += (_, _) =>
        {
            if (picker.SelectedIndex >= 0)
            {
                Show(picker.SelectedIndex);
            }
        };
        var start = Math.Max(0, charts.FindIndex(c => c.Id == _gpuChartId));
        picker.SelectedIndex = start;
        Show(start);

        var panel = new StackPanel();
        panel.Children.Add(head);
        panel.Children.Add(_gpuChart);
        panel.Children.Add(_gpuChartNote);
        var card = Surface(panel, new Thickness(20, 16, 20, 16));
        AutomationProperties.SetName(card, "Last 10 minutes");
        return card;
    }

    private void RefreshGpuChart()
    {
        if (_gpuChart is null || _gpuChartNote is null || _device is null || _gpuChartId is not { } pid)
        {
            return;
        }
        var entry = App.Properties.GetEntry(_device.Id, pid);
        var window = SensorHistory.Shared.GetWindow(_device.Id, pid, liveValue: entry?.NumberValue, windowSeconds: GpuWindowSeconds);
        var name = GpuCharts.First(c => c.Id == pid).Name.ToLowerInvariant();
        string Format(double v) => pid == GpuTemp ? $"{v:0}°C" : $"{v:0.#}%";
        string note;
        if (window.Max is not { } max || window.Current is not { } now)
        {
            note = "Waiting for a reading.";
        }
        else
        {
            // History is kept while Orlum is open; until it has 10 minutes, say how far back it goes.
            var since = window.Points.Count > 0 ? window.Points[0].OffsetSeconds : 0;
            var span = since > 30 ? $"in the last {Math.Max(1, (int)Math.Round((GpuWindowSeconds - since) / 60))} min" : "in the last 10 minutes";
            note = Math.Abs(max - now) < 0.5 ? $"Now {Format(now)}, the highest {span}." : $"Highest {span}: {Format(max)}.";
        }
        _gpuChart.Update(window, $"{name} {(window.Current is { } c ? Format(c) : "unknown")}. {note}");
        _gpuChartNote.Text = note;
    }

    // ------------------------------------------------------------------ fans

    private FrameworkElement BuildGpuFans(DeviceItem device, List<int> fans)
    {
        var header = new SectionHeader { Title = "Fans", Margin = new Thickness(0, 12, 0, 10) };
        var grid = new Grid { ColumnSpacing = 12, RowSpacing = 12 };
        var tiles = new List<FrameworkElement>();
        foreach (var n in fans)
        {
            var rpm = App.Properties.GetEntry(device.Id, $"fan.{n}.rpm");
            var duty = App.Properties.GetEntry(device.Id, $"fan.{n}.duty");
            var dot = new Ellipse { Width = 10, Height = 10, VerticalAlignment = VerticalAlignment.Center };
            AutomationProperties.SetAccessibilityView(dot, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
            var name = new TextBlock { Text = $"Fan {n}", Style = S("LsBodyStrongTextStyle") };
            var state = new TextBlock { Style = S("LsCaptionTextStyle") };
            ThemeBrushes.Bind(state, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
            var texts = new StackPanel();
            texts.Children.Add(name);
            texts.Children.Add(state);
            var row = new Grid { ColumnSpacing = 12 };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.Children.Add(dot);
            Grid.SetColumn(texts, 1);
            row.Children.Add(texts);
            var tile = Surface(row, new Thickness(16, 12, 16, 12));
            void Update()
            {
                var r = rpm?.NumberValue;
                var d = duty?.NumberValue;
                var stopped = r is 0 || r is null && d is 0;
                var rpmText = r is { } rv ? string.Create(CultureInfo.CurrentCulture, $"{rv:N0} rpm") : null;
                var dutyText = d is { } dv ? string.Create(CultureInfo.CurrentCulture, $"{dv:0}%") : null;
                state.Text = stopped ? "Stopped"
                    : string.Join(" · ", new[] { rpmText, dutyText }.Where(t => t is not null));
                if (state.Text.Length == 0)
                {
                    state.Text = "No reading";
                }
                dot.Fill = ThemeBrushes.Resolve(this, stopped ? "LsTextTertiaryBrush" : "LsAccentBrush");
                AutomationProperties.SetName(tile, $"Fan {n}, {state.Text}");
            }
            foreach (var e in new[] { rpm, duty }.OfType<PropertyEntry>())
            {
                _sectionBindings.Track(e, Update);
            }
            Update();
            tiles.Add(tile);
        }
        void Lay(double width)
        {
            var cols = Math.Min(tiles.Count, width >= 560 ? 3 : width >= 360 ? 2 : 1);
            grid.ColumnDefinitions.Clear();
            grid.RowDefinitions.Clear();
            for (var c = 0; c < cols; c++)
            {
                grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            }
            for (var r = 0; r < (tiles.Count + cols - 1) / cols; r++)
            {
                grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            }
            for (var i = 0; i < tiles.Count; i++)
            {
                Grid.SetColumn(tiles[i], i % cols);
                Grid.SetRow(tiles[i], i / cols);
            }
        }
        foreach (var t in tiles)
        {
            grid.Children.Add(t);
        }
        grid.SizeChanged += (_, e) =>
        {
            if (Math.Abs(e.NewSize.Width - e.PreviousSize.Width) > 0.5)
            {
                Lay(e.NewSize.Width);
            }
        };
        Lay(700);
        var panel = new StackPanel();
        panel.Children.Add(header);
        panel.Children.Add(grid);
        AutomationProperties.SetName(panel, "Fans");
        return panel;
    }
}
