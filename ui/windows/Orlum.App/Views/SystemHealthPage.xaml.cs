// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using CommunityToolkit.WinUI.Controls;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

namespace Orlum.App.Views;

/// <summary>
/// System: how the PC is doing, as calm as System › About in Windows. One line that says it in words ("Cool and
/// quiet"), then one card per part (processor, graphics card, memory, and all fans together) with its value now and a
/// small meter. Each card opens to a chart of the last minutes. A part shows only the readings the PC reports, and a
/// part with none is absent. Holds a live <c>property.changed</c> lease only while the page is visible.
/// </summary>
public sealed partial class SystemHealthPage : ShellPage
{
    private const double ChartSeconds = SensorHistory.RetentionSeconds;

    private enum ReadingKind { Temperature, Load, FanRpm }

    /// <summary>One plotted reading: a property, or the average of several (all fans).</summary>
    private sealed record Series(string Name, ReadingKind Kind, IReadOnlyList<(string DeviceId, string PropertyId)> Sources);

    /// <summary>One card: a part of the PC, what it shows now and the readings its chart offers.</summary>
    private sealed class Part
    {
        public required string Key { get; init; }

        public required string Title { get; init; }

        public required string Glyph { get; init; }

        public required IReadOnlyList<Series> Charts { get; init; }

        /// <summary>The value, the meter (percent, or null for none) and the line under the title.</summary>
        public required Func<(string Value, double? Meter, string Detail)> Read { get; init; }

        public DeviceItem? Device { get; init; }

        public SettingsExpanderRow? Row { get; set; }

        public ReadingMeter? Meter { get; set; }

        public int Shown { get; set; }

        public ReadingChart? Chart { get; set; }

        public TextBlock? Span { get; set; }

        public TextBlock? Note { get; set; }
    }

    private readonly DispatcherQueueTimer _tickTimer;
    private readonly List<Part> _parts = [];
    private readonly HashSet<string> _open = new(StringComparer.Ordinal);
    private readonly Dictionary<string, int> _chosen = new(StringComparer.Ordinal);
    private readonly HashSet<DeviceItem> _watchedDevices = [];
    private IDisposable? _liveLease;
    private string? _signature;

    private FontIcon? _verdictIcon;
    private TextBlock? _verdictTitle;
    private TextBlock? _verdictDetail;
    private ReadingMood? _verdictMood;

    public SystemHealthPage()
    {
        InitializeComponent();
        _tickTimer = DispatcherQueue.CreateTimer();
        _tickTimer.Interval = TimeSpan.FromSeconds(2);
        _tickTimer.IsRepeating = true;
        _tickTimer.Tick += (_, _) => UpdateReadings();
        ActualThemeChanged += (_, _) =>
        {
            _verdictMood = null;
            UpdateReadings();
        };
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Store.Refreshed += OnStoreRefreshed;
        App.Properties.DescriptorsChanged += OnDescriptorsChanged;
        App.Properties.ValuesChanged += OnValuesChanged;
        App.Capabilities.Changed += OnCapabilitiesChanged;
        Rebuild(force: true);
        UpdateReadings();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        _tickTimer.Stop();
        ReleaseLiveLease();
        App.Store.Devices.CollectionChanged -= OnDevicesChanged;
        App.Store.Refreshed -= OnStoreRefreshed;
        App.Properties.DescriptorsChanged -= OnDescriptorsChanged;
        App.Properties.ValuesChanged -= OnValuesChanged;
        App.Capabilities.Changed -= OnCapabilitiesChanged;
        DetachWatchedDevices();
    }

    protected override void OnActiveChanged(bool active)
    {
        base.OnActiveChanged(active);
        if (active)
        {
            EnsureLiveLease();
            if (App.Capabilities.HasProperties)
            {
                SensorHistory.Shared.SeedFromStore();
                RefreshHealthDevicesAsync().SafeFireAndForget("RefreshHealthDevices");
            }
            _tickTimer.Start();
            Rebuild();
            UpdateReadings();
        }
        else
        {
            _tickTimer.Stop();
            ReleaseLiveLease();
        }
    }

    private void EnsureLiveLease()
    {
        if (IsActive && App.Capabilities.HasProperties && _liveLease is null)
        {
            _liveLease = App.Properties.AcquireLiveSubscription();
        }
    }

    private void ReleaseLiveLease()
    {
        _liveLease?.Dispose();
        _liveLease = null;
    }

    private async Task RefreshHealthDevicesAsync()
    {
        if (!App.Capabilities.HasProperties)
        {
            return;
        }
        var ct = NavigationToken;
        var targets = HealthDevices().Where(d => d.Status == DeviceStatus.Ok).Select(d => d.Id).ToList();
        foreach (var id in targets)
        {
            await App.Properties.RefreshDeviceAsync(id, ct: ct);
            if (ct.IsCancellationRequested)
            {
                return; // the page was left
            }
        }
        SensorHistory.Shared.SeedFromStore();
        Rebuild();
        UpdateReadings();
    }

    /// <summary>Going to a part (search, or "Readings over time" on the graphics card page) also opens its chart.</summary>
    public override bool NavigateToSection(string section)
    {
        if (_parts.FirstOrDefault(p => p.Key == section) is { Row: { } row })
        {
            row.IsExpanded = true;
        }
        return base.NavigateToSection(section);
    }

    // ------------------------------------------------------------------ store & property events

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e)
    {
        Rebuild();
        UpdateReadings();
    }

    private void OnStoreRefreshed(object? sender, EventArgs e)
    {
        if (IsActive && App.Capabilities.HasProperties)
        {
            SensorHistory.Shared.SeedFromStore();
        }
        Rebuild();
        UpdateReadings();
    }

    private void OnDescriptorsChanged(object? sender, string deviceId)
    {
        if (App.Store.FindDevice(deviceId) is { Kind: DeviceKinds.System or DeviceKinds.Gpu })
        {
            Rebuild();
            UpdateReadings();
        }
    }

    private void OnCapabilitiesChanged(object? sender, EventArgs e)
    {
        if (App.Capabilities.HasProperties)
        {
            EnsureLiveLease();
            SensorHistory.Shared.SeedFromStore();
            if (IsActive)
            {
                RefreshHealthDevicesAsync().SafeFireAndForget("RefreshHealthDevices");
            }
        }
        else
        {
            ReleaseLiveLease();
        }
        Rebuild(force: true);
        UpdateReadings();
    }

    private void OnValuesChanged(object? sender, PropertyValuesChangedEventArgs e)
    {
        if (App.Store.FindDevice(e.DeviceId) is not { Kind: DeviceKinds.System or DeviceKinds.Gpu })
        {
            return;
        }
        if (e.PropertyIds.Any(SensorHistory.IsHealthReading))
        {
            // A reading that appears or goes away changes the cards; Rebuild does nothing when they stay the same.
            Rebuild();
            UpdateReadings();
        }
    }

    private void OnWatchedDeviceChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(DeviceItem.Summary))
        {
            Rebuild();
            UpdateReadings();
        }
    }

    private void SyncWatchedDevices(IReadOnlyList<DeviceItem> devices)
    {
        var current = devices.ToHashSet();
        foreach (var gone in _watchedDevices.Where(d => !current.Contains(d)).ToList())
        {
            gone.PropertyChanged -= OnWatchedDeviceChanged;
            _watchedDevices.Remove(gone);
        }
        foreach (var added in current.Where(d => _watchedDevices.Add(d)))
        {
            added.PropertyChanged += OnWatchedDeviceChanged;
        }
    }

    private void DetachWatchedDevices()
    {
        foreach (var d in _watchedDevices)
        {
            d.PropertyChanged -= OnWatchedDeviceChanged;
        }
        _watchedDevices.Clear();
    }

    // ------------------------------------------------------------------ the parts of the PC

    private static List<DeviceItem> HealthDevices() =>
        App.Store.Devices
            .Where(d => d.Kind is DeviceKinds.System or DeviceKinds.Gpu)
            .OrderBy(d => d.Kind == DeviceKinds.System ? 0 : 1)
            .ToList();

    private static bool Has(DeviceItem d, string propertyId) =>
        App.Properties.GetEntry(d.Id, propertyId) is { } e && !(e.IsUnavailable && !e.HasValue);

    private static double? Number(string deviceId, string propertyId) => App.Properties.GetEntry(deviceId, propertyId)?.NumberValue;

    /// <summary>The first device (in <paramref name="order"/> of kinds) that reports <paramref name="propertyId"/>.</summary>
    private static DeviceItem? Source(List<DeviceItem> devices, string propertyId, params string[] order) =>
        devices.Where(d => Has(d, propertyId)).OrderBy(d => Array.IndexOf(order, d.Kind) is var i && i < 0 ? 99 : i).FirstOrDefault();

    private static List<Part> CollectParts(List<DeviceItem> devices)
    {
        var parts = new List<Part>();
        if (!App.Capabilities.HasProperties)
        {
            return parts;
        }

        // Processor: its load, and its temperature when the PC reports one.
        var cpuLoad = Source(devices, "load.cpu", DeviceKinds.System);
        var cpuTemp = Source(devices, "temp.cpu", DeviceKinds.System);
        if (cpuLoad is not null || cpuTemp is not null)
        {
            parts.Add(LoadPart("processor", "Processor", Glyphs.Board, cpuLoad, "load.cpu", cpuTemp, "temp.cpu", ReadingWords.Load));
        }

        // Graphics card: the card's own readings first, else what the PC says about it.
        var gpuLoad = Source(devices, "load.gpu", DeviceKinds.Gpu, DeviceKinds.System);
        var gpuTemp = Source(devices, "temp.gpu", DeviceKinds.Gpu, DeviceKinds.System);
        if (gpuLoad is not null || gpuTemp is not null)
        {
            var card = devices.FirstOrDefault(d => d.Kind == DeviceKinds.Gpu && d.Status == DeviceStatus.Ok);
            var part = LoadPart("graphics", "Graphics card", NavigationModel.KindGlyph(DeviceKinds.Gpu), gpuLoad, "load.gpu", gpuTemp, "temp.gpu", ReadingWords.Load, card);
            parts.Add(part);
        }

        var memory = Source(devices, "load.memory", DeviceKinds.System);
        if (memory is not null)
        {
            var id = memory.Id;
            parts.Add(new Part
            {
                Key = "memory",
                Title = "Memory",
                Glyph = NavigationModel.KindGlyph(DeviceKinds.Dram),
                Charts = [new Series("In use", ReadingKind.Load, [(id, "load.memory")])],
                Read = () => Number(id, "load.memory") is { } v ? (ReadingWords.Percent(v), v, ReadingWords.MemoryUse(v)) : ("–", null, "Waiting for a reading"),
            });
        }

        // Every fan the PC and the graphics card report, together.
        var fans = new List<(string DeviceId, int Number)>();
        foreach (var d in devices.Where(d => d.Status == DeviceStatus.Ok))
        {
            var numbers = App.Properties.GetSpecs(d.Id)
                .Select(s => SensorHistory.TryParseFanIndex(s.Id, ".rpm", out var n) || SensorHistory.TryParseFanIndex(s.Id, ".duty", out n) ? n : -1)
                .Where(n => n >= 0 && (Has(d, $"fan.{n}.rpm") || Has(d, $"fan.{n}.duty")))
                .Distinct()
                .Order();
            fans.AddRange(numbers.Select(n => (d.Id, n)));
        }
        if (fans.Count > 0)
        {
            var rpmSources = fans.Where(f => App.Properties.GetEntry(f.DeviceId, $"fan.{f.Number}.rpm") is not null)
                .Select(f => (f.DeviceId, $"fan.{f.Number}.rpm")).ToList();
            var dutySources = fans.Select(f => (f.DeviceId, $"fan.{f.Number}.duty")).ToList();
            parts.Add(new Part
            {
                Key = "fans",
                Title = "Fans",
                Glyph = FanGlyph,
                Charts = [rpmSources.Count > 0 ? new Series("Speed", ReadingKind.FanRpm, rpmSources) : new Series("Power", ReadingKind.Load, dutySources)],
                Read = () =>
                {
                    var readings = fans.Select(f => (Number(f.DeviceId, $"fan.{f.Number}.rpm"), Number(f.DeviceId, $"fan.{f.Number}.duty"))).ToList();
                    var (value, detail) = ReadingWords.Fans(readings, CultureInfo.CurrentCulture);
                    var duties = readings.Where(r => r.Item2 is not null).Select(r => r.Item2!.Value).ToList();
                    return (value, duties.Count > 0 ? duties.Average() : null, detail);
                },
            });
        }
        return parts;
    }

    /// <summary>Segoe Fluent Icons "Speed high": the closest it has to a fan.</summary>
    private const string FanGlyph = "";

    /// <summary>A part with a load and maybe a temperature: the load as value and meter, the temperature in the words.</summary>
    private static Part LoadPart(string key, string title, string glyph, DeviceItem? loadDevice, string loadId,
        DeviceItem? tempDevice, string tempId, Func<double, string> loadWord, DeviceItem? device = null)
    {
        var charts = new List<Series>();
        if (loadDevice is not null)
        {
            charts.Add(new Series("Load", ReadingKind.Load, [(loadDevice.Id, loadId)]));
        }
        if (tempDevice is not null)
        {
            charts.Add(new Series("Temperature", ReadingKind.Temperature, [(tempDevice.Id, tempId)]));
        }
        return new Part
        {
            Key = key,
            Title = title,
            Glyph = glyph,
            Charts = charts,
            Device = device,
            Read = () =>
            {
                var load = loadDevice is null ? null : Number(loadDevice.Id, loadId);
                var temp = tempDevice is null ? null : Number(tempDevice.Id, tempId);
                if (load is { } l)
                {
                    return (ReadingWords.Percent(l), l, temp is { } t ? $"{loadWord(l)}, {ReadingWords.Celsius(t)}" : loadWord(l));
                }
                if (temp is { } c)
                {
                    return (ReadingWords.Celsius(c), c, ReadingWords.Temperature(c));
                }
                return ("–", null, "Waiting for a reading");
            },
        };
    }

    // ------------------------------------------------------------------ building the page

    private void Rebuild(bool force = false)
    {
        var devices = HealthDevices();
        SyncWatchedDevices(devices);
        var parts = CollectParts(devices);
        var nonOk = devices.Where(d => d.Status != DeviceStatus.Ok).ToList();

        var signature = string.Join("|",
            App.Capabilities.HasProperties,
            string.Join(",", nonOk.Select(d => $"{d.Id}:{d.Status}:{d.Hint}")),
            string.Join(",", parts.Select(p => $"{p.Key}:{p.Device?.Id}:{string.Join("+", p.Charts.Select(c => $"{c.Name}={string.Join("/", c.Sources)}"))}")));
        if (!force && signature == _signature)
        {
            return;
        }
        _signature = signature;

        Sections.Children.Clear();
        PageLayout.ClearSections();
        _parts.Clear();
        _verdictIcon = null;
        _verdictTitle = null;
        _verdictDetail = null;
        _verdictMood = null;

        if (!App.Capabilities.HasProperties)
        {
            Sections.Children.Add(Notice(
                "Live readings aren't available",
                "The Orlum service on this PC is an older version that doesn't report temperatures, loads or fan speeds."));
            return;
        }

        if (parts.Count == 0)
        {
            if (nonOk.Count > 0)
            {
                var stack = new StackPanel { Spacing = 4 };
                foreach (var dev in nonOk)
                {
                    var pres = DeviceSectionPlanner.StatusPresentation(dev.Status, dev.Hint);
                    stack.Children.Add(DeviceNotice.Create(pres with { Title = $"{dev.Name}: {pres.Title}" }, DevicePageMode.StatusHint, dev.Status));
                }
                Sections.Children.Add(stack);
            }
            else
            {
                Sections.Children.Add(Notice(
                    "Nothing to show yet",
                    "This PC hasn't reported how busy or warm it is. Readings appear here as soon as it does."));
            }
            return;
        }

        Sections.Children.Add(BuildVerdict());
        var group = new SettingsGroup { Margin = new Thickness(0, 16, 0, 0) };
        AutomationProperties.SetName(group, "Parts of this PC");
        foreach (var part in parts)
        {
            group.Items.Add(BuildPart(part));
            PageLayout.RegisterSection(part.Key, part.Title, part.Row!);
            _parts.Add(part);
        }
        Sections.Children.Add(group);
    }

    /// <summary>The line at the top: an icon and how the PC is doing in a few words, with one sentence under it.</summary>
    private Border BuildVerdict()
    {
        _verdictIcon = new FontIcon { FontSize = 32, VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetAccessibilityView(_verdictIcon, AccessibilityView.Raw);
        _verdictTitle = new TextBlock { FontSize = 20, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, TextWrapping = TextWrapping.Wrap };
        AutomationProperties.SetHeadingLevel(_verdictTitle, AutomationHeadingLevel.Level2);
        _verdictDetail = UiFactory.Caption();
        _verdictDetail.Style = UiFactory.S(Res.TextStyle.Body);
        _verdictDetail.TextWrapping = TextWrapping.Wrap;
        ThemeBrushes.Bind(_verdictDetail, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        var words = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
        words.Children.Add(_verdictTitle);
        words.Children.Add(_verdictDetail);
        var grid = new Grid { ColumnSpacing = 20 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.Children.Add(_verdictIcon);
        Grid.SetColumn(words, 1);
        grid.Children.Add(words);
        var card = UiFactory.Surface(grid, new Thickness(24, 20, 24, 20));
        AutomationProperties.SetName(card, "How this PC is doing");
        return card;
    }

    private SettingsExpanderRow BuildPart(Part part)
    {
        var meter = new ReadingMeter();
        var row = new SettingsExpanderRow { Header = part.Title, Glyph = part.Glyph, Content = meter.Element };
        part.Row = row;
        part.Meter = meter;
        var items = new List<object>();
        if (part.Charts.Count > 0)
        {
            // Rows of an expander must be cards: the chart is the content of one, under no title, across its width.
            items.Add(new SettingsRow
            {
                Content = BuildChart(part),
                ContentAlignment = ContentAlignment.Vertical,
                HorizontalContentAlignment = HorizontalAlignment.Stretch,
            });
        }
        if (part.Device is { } device)
        {
            items.Add(SettingsRow.Link("Graphics card settings", null, null, () => App.Shell.OpenDevice(device)));
        }
        row.Items = items;
        row.IsExpanded = _open.Contains(part.Key);
        row.RegisterPropertyChangedCallback(SettingsExpander.IsExpandedProperty, (_, _) =>
        {
            if (row.IsExpanded)
            {
                _open.Add(part.Key);
                UpdateChart(part);
            }
            else
            {
                _open.Remove(part.Key);
            }
        });
        return row;
    }

    /// <summary>The chart inside a part's card: the time it covers, a choice when there is more than one reading, the line and a note.</summary>
    private Grid BuildChart(Part part)
    {
        part.Span = new TextBlock { Style = UiFactory.S(Res.TextStyle.BodyStrong), VerticalAlignment = VerticalAlignment.Center };
        var head = new Grid { ColumnSpacing = 12, MinHeight = 32 };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.Children.Add(part.Span);
        part.Shown = Math.Clamp(_chosen.GetValueOrDefault(part.Key), 0, part.Charts.Count - 1);
        if (part.Charts.Count > 1)
        {
            var picker = new SegmentedControl();
            foreach (var c in part.Charts)
            {
                picker.Items.Add(c.Name);
            }
            AutomationProperties.SetName(picker, $"{part.Title} chart");
            picker.SelectedIndex = part.Shown;
            picker.SelectionChanged += (_, _) =>
            {
                if (picker.SelectedIndex >= 0)
                {
                    part.Shown = picker.SelectedIndex;
                    _chosen[part.Key] = part.Shown;
                    ConfigureAxis(part);
                    UpdateChart(part);
                }
            };
            Grid.SetColumn(picker, 1);
            head.Children.Add(picker);
        }
        part.Chart = new ReadingChart { WindowSeconds = ChartSeconds, FitToHistory = true, Margin = new Thickness(0, 12, 0, 0) };
        part.Note = UiFactory.Caption();
        part.Note.TextWrapping = TextWrapping.Wrap;
        part.Note.Margin = new Thickness(0, 8, 0, 0);
        ConfigureAxis(part);

        var panel = new Grid { Padding = new Thickness(0, 4, 0, 8), HorizontalAlignment = HorizontalAlignment.Stretch };
        panel.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        panel.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        panel.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        panel.Children.Add(head);
        Grid.SetRow(part.Chart, 1);
        panel.Children.Add(part.Chart);
        Grid.SetRow(part.Note, 2);
        panel.Children.Add(part.Note);
        return panel;
    }

    private static void ConfigureAxis(Part part)
    {
        if (part.Chart is not { } chart)
        {
            return;
        }
        var series = part.Charts[part.Shown];
        chart.AccessibleName = series.Kind == ReadingKind.FanRpm ? "Fan speed chart" : $"{part.Title} {series.Name.ToLowerInvariant()} chart";
        switch (series.Kind)
        {
            case ReadingKind.Temperature:
                chart.ConfigureAxis(30, 90, "°", autoExpandMax: true, autoShrinkMin: true, expandStep: 10, hardMax: 125);
                break;
            case ReadingKind.Load:
                chart.ConfigureAxis(0, 100, "%");
                break;
            case ReadingKind.FanRpm:
                chart.ConfigureAxis(0, 2000, "", autoExpandMax: true, expandStep: 500, hardMax: 10000);
                break;
        }
    }

    private static Card Notice(string title, string message)
    {
        var panel = new StackPanel { Spacing = 4 };
        var head = new TextBlock { Text = title, Style = UiFactory.S(Res.TextStyle.BodyStrong), TextWrapping = TextWrapping.Wrap };
        AutomationProperties.SetHeadingLevel(head, AutomationHeadingLevel.Level2);
        panel.Children.Add(head);
        var body = UiFactory.Caption(message);
        body.TextWrapping = TextWrapping.Wrap;
        panel.Children.Add(body);
        var card = new Card { Content = panel };
        AutomationProperties.SetName(card, title);
        return card;
    }

    // ------------------------------------------------------------------ live updates (in place: nothing moves, nothing is announced)

    private void UpdateReadings()
    {
        if (_parts.Count == 0)
        {
            return;
        }
        foreach (var part in _parts)
        {
            var (value, meter, detail) = part.Read();
            part.Meter!.Set(value, meter);
            if (part.Row!.Description as string != detail)
            {
                part.Row.Description = detail;
            }
            if (part.Row.IsExpanded)
            {
                UpdateChart(part);
            }
        }
        UpdateVerdict();
    }

    private void UpdateVerdict()
    {
        if (_verdictTitle is null || _verdictDetail is null || _verdictIcon is null)
        {
            return;
        }
        var temps = new List<PartReading>();
        var loads = new List<PartReading>();
        var fans = 0;
        var spinning = 0;
        foreach (var part in _parts)
        {
            if (part.Key == "fans")
            {
                var sources = part.Charts[0].Sources;
                fans = sources.Count;
                spinning = sources.Count(s => Number(s.DeviceId, s.PropertyId) is > 0);
                continue;
            }
            foreach (var series in part.Charts)
            {
                if (Current(series) is { } v)
                {
                    (series.Kind == ReadingKind.Temperature ? temps : loads).Add(new PartReading(part.Title.ToLowerInvariant(), v));
                }
            }
        }
        // Memory being full is not "working hard".
        loads.RemoveAll(l => l.Part == "memory");
        var verdict = ReadingWords.Verdict(temps, loads, fans, spinning);
        if (_verdictTitle.Text != verdict.Title)
        {
            _verdictTitle.Text = verdict.Title;
        }
        if (_verdictDetail.Text != verdict.Detail)
        {
            _verdictDetail.Text = verdict.Detail;
        }
        if (_verdictMood != verdict.Mood)
        {
            _verdictMood = verdict.Mood;
            _verdictIcon.Glyph = verdict.Mood == ReadingMood.Hot ? Glyphs.Warning : Glyphs.System;
            _verdictIcon.Foreground = ThemeBrushes.Resolve(this, verdict.Mood == ReadingMood.Hot ? Res.Brush.Warn : Res.Brush.AccentText);
        }
    }

    private static double? Current(Series series)
    {
        var values = series.Sources.Select(s => Number(s.DeviceId, s.PropertyId)).OfType<double>().ToList();
        return values.Count > 0 ? values.Average() : null;
    }

    private static SensorWindow Window(Series series, double now)
    {
        var windows = series.Sources
            .Select(s => SensorHistory.Shared.GetWindow(s.DeviceId, s.PropertyId, now, Number(s.DeviceId, s.PropertyId), ChartSeconds))
            .ToList();
        return windows.Count == 1 ? windows[0] : Average(windows);
    }

    /// <summary>The average of several readings over time (each holds its value until its next point).</summary>
    private static SensorWindow Average(List<SensorWindow> windows)
    {
        var offsets = windows.SelectMany(w => w.Points.Select(p => p.OffsetSeconds)).Distinct().Order().ToList();
        var points = new List<SensorPoint>();
        foreach (var o in offsets)
        {
            var values = new List<double>();
            foreach (var w in windows)
            {
                SensorPoint? last = null;
                foreach (var p in w.Points)
                {
                    if (p.OffsetSeconds > o + 1e-6)
                    {
                        break;
                    }
                    last = p;
                }
                if (last is { } l)
                {
                    values.Add(l.Value);
                }
            }
            if (values.Count > 0)
            {
                points.Add(new SensorPoint(o, values.Average()));
            }
        }
        var currents = windows.Select(w => w.Current).OfType<double>().ToList();
        return points.Count == 0
            ? new SensorWindow([], null, null, null)
            : new SensorWindow(points, currents.Count > 0 ? currents.Average() : points[^1].Value, points.Min(p => p.Value), points.Max(p => p.Value));
    }

    private static string Format(double v, ReadingKind kind) => kind switch
    {
        ReadingKind.Temperature => ReadingWords.Celsius(v),
        ReadingKind.FanRpm => ReadingWords.Rpm(v, CultureInfo.CurrentCulture),
        _ => ReadingWords.Percent(v),
    };

    private static string Spoken(double v, ReadingKind kind) =>
        Math.Round(v).ToString("0", CultureInfo.CurrentCulture) + kind switch
        {
            ReadingKind.Temperature => " degrees",
            ReadingKind.FanRpm => " rpm",
            _ => " percent",
        };

    /// <summary>Draw the chart of an open card, with the time it covers, a note and the text alternative.</summary>
    private static void UpdateChart(Part part)
    {
        if (part.Chart is not { } chart || part.Span is null || part.Note is null)
        {
            return;
        }
        var series = part.Charts[part.Shown];
        var window = Window(series, SensorHistory.NowSeconds);
        var name = series.Kind == ReadingKind.FanRpm ? "Average fan speed" : $"{part.Title} {series.Name.ToLowerInvariant()}";
        string summary;
        string note;
        if (window.Current is not { } now || window.Min is not { } min || window.Max is not { } max)
        {
            summary = $"{name}: waiting for a reading.";
            note = "Waiting for a reading.";
            chart.Update(window, summary);
        }
        else
        {
            var shown = ReadingWords.ChartSpan(window.Points[0].OffsetSeconds, ChartSeconds);
            var span = ReadingWords.SpanTitle(shown).ToLowerInvariant();
            var steady = Math.Round(min) == Math.Round(max);
            var low = series.Kind == ReadingKind.FanRpm ? Math.Round(min).ToString("N0", CultureInfo.CurrentCulture) : Format(min, series.Kind);
            var range = steady ? $"steady at {Format(now, series.Kind)}" : $"between {low} and {Format(max, series.Kind)}";
            note = (series.Kind == ReadingKind.FanRpm ? $"Average speed {range}" : $"{char.ToUpperInvariant(range[0])}{range[1..]}")
                + $" in the {span}." + (shown < ChartSeconds - 1 ? " Readings start when Orlum opens." : "");
            var spokenRange = steady ? $"steady in the {span}" : $"between {Spoken(min, series.Kind)} and {Spoken(max, series.Kind)} in the {span}";
            summary = $"{name}, {Spoken(now, series.Kind)} now, {spokenRange}.";
            chart.Update(window, summary);
        }
        var title = ReadingWords.SpanTitle(chart.ShownSeconds);
        if (part.Span.Text != title)
        {
            part.Span.Text = title;
        }
        if (part.Note.Text != note)
        {
            part.Note.Text = note;
        }
    }
}
