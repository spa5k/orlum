// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using Microsoft.UI.Xaml.Shapes;

namespace Orlum.App.Views;

/// <summary>
/// System health page (task 4.6): shows one card per available temperature (<c>temp.*</c>), load (<c>load.*</c>)
/// and fan (<c>fan.&lt;n&gt;.rpm</c> / <c>fan.&lt;n&gt;.duty</c>) reading from connected <c>system</c> and
/// <c>gpu</c> devices, each with a 60-second in-memory <see cref="ReadingChart"/> and plain-text alternative.
/// Holds a live <c>property.changed</c> subscription lease strictly while the page is visible
/// (<see cref="OnActiveChanged"/>). Never shows fake data when readings are absent.
/// </summary>
public sealed partial class SystemHealthPage : ShellPage
{
    private const double WarmTemperatureCelsius = 80.0;
    private const double ComfortableTemperatureCelsius = 60.0;

    private enum ReadingKind { Temperature, Load, FanRpm, FanDuty }

    private sealed record ReadingDescriptor(
        string DeviceId,
        string DeviceName,
        string DeviceKind,
        string PrimaryPropertyId,
        string? SecondaryPropertyId,
        string Title,
        string? Subtitle,
        ReadingKind Kind,
        PropertySpec PrimarySpec);

    private sealed class HealthRow
    {
        public required ReadingDescriptor Descriptor { get; init; }
        public required Button Root { get; init; }
        public required TextBlock Value { get; init; }
        public required Polyline Line { get; init; }
    }

    private const double ChartSeconds = SensorHistory.RetentionSeconds;
    private const double SparkWidth = 70;
    private const double SparkHeight = 22;

    private readonly DispatcherQueueTimer _tickTimer;
    private readonly List<HealthRow> _rows = [];
    private readonly List<Action> _factUpdates = [];
    private string? _selected;
    private ReadingChart? _chart;
    private TextBlock? _chartTitle;
    private TextBlock? _chartNote;
    private readonly HashSet<DeviceItem> _watchedDevices = [];
    private IDisposable? _liveLease;
    private string? _signature;

    // The sentence under the big numbers (rebuilt only when readings appear or disappear).
    private Ellipse? _summaryDot;
    private TextBlock? _summaryText;

    public SystemHealthPage()
    {
        InitializeComponent();
        _tickTimer = DispatcherQueue.CreateTimer();
        _tickTimer.Interval = TimeSpan.FromSeconds(2);
        _tickTimer.IsRepeating = true;
        _tickTimer.Tick += (_, _) => UpdateReadings();
        ActualThemeChanged += (_, _) =>
        {
            if (_selected is not null)
            {
                Select(_selected);
            }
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
            // Availability changes can add or remove a card; Rebuild is a no-op when the card set is unchanged.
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

    // ------------------------------------------------------------------ discovering readings

    private static List<DeviceItem> HealthDevices() =>
        App.Store.Devices
            .Where(d => d.Kind is DeviceKinds.System or DeviceKinds.Gpu)
            .OrderBy(d => d.Kind == DeviceKinds.System ? 0 : 1)
            .ToList();

    private List<ReadingDescriptor> CollectReadings(IReadOnlyList<DeviceItem> devices)
    {
        var raw = new List<(string DeviceId, string DeviceName, string DeviceKind, string PrimaryId, string? SecondaryId, string BaseTitle, ReadingKind Kind, PropertySpec Spec)>();
        if (!App.Capabilities.HasProperties)
        {
            return [];
        }

        foreach (var dev in devices)
        {
            if (dev.Status != DeviceStatus.Ok)
            {
                continue;
            }
            var entries = App.Properties.GetDeviceEntries(dev.Id);

            // Temperatures (temp.*)
            foreach (var e in entries)
            {
                if (!e.Id.StartsWith("temp.", StringComparison.Ordinal) || IsMissing(e))
                {
                    continue;
                }
                raw.Add((dev.Id, dev.Name, dev.Kind, e.Id, null, ReadingTitle(e.Spec, ReadingKind.Temperature), ReadingKind.Temperature, e.Spec));
            }

            // Loads (load.*)
            foreach (var e in entries)
            {
                if (!e.Id.StartsWith("load.", StringComparison.Ordinal) || IsMissing(e))
                {
                    continue;
                }
                raw.Add((dev.Id, dev.Name, dev.Kind, e.Id, null, ReadingTitle(e.Spec, ReadingKind.Load), ReadingKind.Load, e.Spec));
            }

            // Fans (fan.<n>.rpm and fan.<n>.duty grouped per fan index on this device)
            var fanOrder = new List<int>();
            var fanRpm = new Dictionary<int, PropertyEntry>();
            var fanDuty = new Dictionary<int, PropertyEntry>();
            foreach (var e in entries)
            {
                if (SensorHistory.TryParseFanIndex(e.Id, ".rpm", out var idx))
                {
                    if (!fanOrder.Contains(idx))
                    {
                        fanOrder.Add(idx);
                    }
                    fanRpm[idx] = e;
                }
                else if (SensorHistory.TryParseFanIndex(e.Id, ".duty", out idx))
                {
                    if (!fanOrder.Contains(idx))
                    {
                        fanOrder.Add(idx);
                    }
                    fanDuty[idx] = e;
                }
            }
            foreach (var idx in fanOrder)
            {
                var hasRpm = fanRpm.TryGetValue(idx, out var rpmEntry) && !IsMissing(rpmEntry);
                var hasDuty = fanDuty.TryGetValue(idx, out var dutyEntry) && !IsMissing(dutyEntry);
                if (hasRpm)
                {
                    var title = ReadingTitle(rpmEntry!.Spec, ReadingKind.FanRpm);
                    raw.Add((dev.Id, dev.Name, dev.Kind, rpmEntry.Id, hasDuty ? dutyEntry!.Id : null, title, ReadingKind.FanRpm, rpmEntry.Spec));
                }
                else if (hasDuty)
                {
                    var title = ReadingTitle(dutyEntry!.Spec, ReadingKind.FanDuty);
                    raw.Add((dev.Id, dev.Name, dev.Kind, dutyEntry.Id, null, title, ReadingKind.FanDuty, dutyEntry.Spec));
                }
            }
        }

        // Disambiguate duplicate base titles (e.g. virtual System + real host both exposing Processor load)
        // and clarify GPU fans whose label doesn't mention the graphics card.
        var titleCounts = raw
            .GroupBy(r => r.BaseTitle, StringComparer.OrdinalIgnoreCase)
            .ToDictionary(g => g.Key, g => g.Count(), StringComparer.OrdinalIgnoreCase);

        var result = new List<ReadingDescriptor>(raw.Count);
        foreach (var r in raw)
        {
            string? subtitle = null;
            if (titleCounts[r.BaseTitle] > 1)
            {
                subtitle = r.DeviceName;
            }
            else if (r.DeviceKind == DeviceKinds.Gpu
                && r.Kind is ReadingKind.FanRpm or ReadingKind.FanDuty
                && !r.BaseTitle.Contains("graphic", StringComparison.OrdinalIgnoreCase)
                && !r.BaseTitle.Contains("gpu", StringComparison.OrdinalIgnoreCase))
            {
                subtitle = r.DeviceName;
            }

            result.Add(new ReadingDescriptor(
                r.DeviceId,
                r.DeviceName,
                r.DeviceKind,
                r.PrimaryId,
                r.SecondaryId,
                r.BaseTitle,
                subtitle,
                r.Kind,
                r.Spec));
        }
        return result;
    }

    private static bool IsMissing(PropertyEntry entry) => entry.IsUnavailable && !entry.HasValue;

    private static string ReadingTitle(PropertySpec spec, ReadingKind kind)
    {
        if (!string.IsNullOrWhiteSpace(spec.Label))
        {
            return spec.Label;
        }
        return spec.Id switch
        {
            "temp.cpu" => "Processor temperature",
            "temp.gpu" => "Graphics temperature",
            "load.cpu" => "Processor load",
            "load.memory" => "Memory load",
            "load.gpu" => "Graphics load",
            "load.gpu_memory" => "Graphics memory use",
            _ when kind is ReadingKind.FanRpm or ReadingKind.FanDuty => "Fan",
            _ => spec.Id,
        };
    }

    // ------------------------------------------------------------------ building the page

    private void Rebuild(bool force = false)
    {
        var devices = HealthDevices();
        SyncWatchedDevices(devices);
        var readings = CollectReadings(devices);
        var nonOk = devices.Where(d => d.Status != DeviceStatus.Ok).ToList();

        var signature = string.Join("|",
            App.Capabilities.HasProperties,
            string.Join(",", nonOk.Select(d => $"{d.Id}:{d.Status}:{d.Hint}")),
            string.Join(",", readings.Select(r => $"{r.DeviceId}:{r.PrimaryPropertyId}:{r.SecondaryPropertyId}:{r.Title}:{r.Subtitle}")));
        if (!force && signature == _signature)
        {
            return;
        }
        _signature = signature;

        Sections.Children.Clear();
        PageLayout.ClearSections();
        _rows.Clear();
        _factUpdates.Clear();
        _summaryDot = null;
        _summaryText = null;
        _chart = null;

        if (!App.Capabilities.HasProperties)
        {
            Sections.Children.Add(BuildExplanationCard(
                "Live readings aren't available",
                "The running Orlum service is an older version that doesn't report temperatures, loads or fan speeds yet."));
            return;
        }

        if (readings.Count == 0)
        {
            if (nonOk.Count > 0)
            {
                var stack = new StackPanel { Spacing = 12 };
                foreach (var dev in nonOk)
                {
                    var pres = DeviceSectionPlanner.StatusPresentation(dev.Status, dev.Hint);
                    var titled = pres with { Title = $"{dev.Name}: {pres.Title}" };
                    stack.Children.Add(DeviceNotice.Create(titled, DevicePageMode.StatusHint, dev.Status));
                }
                Sections.Children.Add(stack);
            }
            else
            {
                Sections.Children.Add(BuildExplanationCard(
                    "No system readings to show",
                    "Orlum didn't find any temperature, load or fan sensors on this PC right now. "
                    + "Only real sensor readings appear here. If sensors are turned off in your Orlum configuration, "
                    + "enable them under [sensors] and restart the service to see live readings."));
            }
            return;
        }

        // The main numbers in big words and one sentence, then one 10-minute chart of the reading chosen in the list
        // beside it (every reading, with a small trend line and its value now).
        Sections.Children.Add(BuildFacts(readings));
        var chart = BuildChartCard();
        var list = BuildList(readings);
        var layout = UiFactory.SideBySide(chart, list);
        Sections.Children.Add(layout);
        PageLayout.RegisterSection("readings", "Last 10 minutes", chart);
        PageLayout.RegisterSection("temperatures", "Temperatures", list);
        PageLayout.RegisterSection("load", "How busy it is", list);
        PageLayout.RegisterSection("fans", "Fans", list);
        if (_selected is null || !_rows.Any(r => Key(r.Descriptor) == _selected))
        {
            _selected = Key(readings[0]);
        }
        Select(_selected);
    }

    private static string Key(ReadingDescriptor d) => $"{d.DeviceId}|{d.PrimaryPropertyId}";

    private ReadingDescriptor? Find(IEnumerable<ReadingDescriptor> readings, string propertyId, string? preferKind = null) =>
        readings.Where(r => r.PrimaryPropertyId == propertyId).OrderBy(r => r.DeviceKind == preferKind ? 0 : 1).FirstOrDefault();

    private static double? Value(ReadingDescriptor? d) => d is null ? null : App.Properties.GetEntry(d.DeviceId, d.PrimaryPropertyId)?.NumberValue;

    /// <summary>Processor, graphics, memory and fans in big words (each only when the PC reports it), then one sentence.</summary>
    private FrameworkElement BuildFacts(List<ReadingDescriptor> readings)
    {
        _factUpdates.Clear();
        var facts = new List<FrameworkElement>();
        var cpuTemp = Find(readings, "temp.cpu", DeviceKinds.System);
        var cpuLoad = Find(readings, "load.cpu", DeviceKinds.System);
        var gpuTemp = Find(readings, "temp.gpu", DeviceKinds.Gpu);
        var gpuLoad = Find(readings, "load.gpu", DeviceKinds.Gpu);
        var memory = Find(readings, "load.memory", DeviceKinds.System);
        var fans = readings.Where(r => r.Kind is ReadingKind.FanRpm or ReadingKind.FanDuty).ToList();

        void Add(string label, Func<(string Value, string Note)> read)
        {
            var (block, value, note) = UiFactory.Fact(label);
            _factUpdates.Add(() =>
            {
                (value.Text, note.Text) = read();
                AutomationProperties.SetName(block, $"{label.ToLowerInvariant()} {value.Text}, {note.Text.ToLowerInvariant()}");
            });
            facts.Add(block);
        }
        static string Pct(double? v) => v is { } x ? $"{Math.Round(x):0}%" : "–";
        static string Deg(double? v) => v is { } x ? $"{Math.Round(x):0}°C" : "–";
        if (cpuTemp is not null || cpuLoad is not null)
        {
            Add("PROCESSOR", () => cpuTemp is not null
                ? (Deg(Value(cpuTemp)), Value(cpuLoad) is { } l ? $"{Math.Round(l):0}% busy" : TempWord(Value(cpuTemp)))
                : (Pct(Value(cpuLoad)), LoadWord(Value(cpuLoad))));
        }
        if (gpuTemp is not null || gpuLoad is not null)
        {
            Add("GRAPHICS", () => gpuTemp is not null
                ? (Deg(Value(gpuTemp)), gpuLoad is not null ? LoadWord(Value(gpuLoad)) : TempWord(Value(gpuTemp)))
                : (Pct(Value(gpuLoad)), LoadWord(Value(gpuLoad))));
        }
        if (memory is not null)
        {
            Add("MEMORY", () => (Pct(Value(memory)), "In use"));
        }
        if (fans.Count > 0)
        {
            Add("FANS", () =>
            {
                var spinning = fans.Count(f => Value(f) is > 0.5);
                return spinning == 0
                    ? ("Resting", fans.Count == 1 ? "The fan" : $"All {fans.Count} fans")
                    : spinning == fans.Count ? (fans.Count == 1 ? "Spinning" : $"All {fans.Count}", "Spinning") : ($"{spinning} of {fans.Count}", "Spinning");
            });
        }

        var grid = new Grid { ColumnSpacing = 40 };
        for (var i = 0; i < facts.Count; i++)
        {
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Grid.SetColumn(facts[i], i);
            grid.Children.Add(facts[i]);
        }
        _summaryDot = new Ellipse { Width = 8, Height = 8, VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetAccessibilityView(_summaryDot, AccessibilityView.Raw);
        _summaryText = new TextBlock { Style = UiFactory.S(Res.TextStyle.Body), TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center };
        ThemeBrushes.Bind(_summaryText, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10 };
        line.Children.Add(_summaryDot);
        line.Children.Add(_summaryText);

        var panel = new StackPanel { Spacing = 18 };
        panel.Children.Add(new ScrollViewer
        {
            Content = grid,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Auto,
            VerticalScrollBarVisibility = ScrollBarVisibility.Disabled,
            HorizontalScrollMode = ScrollMode.Auto,
            VerticalScrollMode = ScrollMode.Disabled,
        });
        panel.Children.Add(line);
        var card = UiFactory.Surface(panel, new Thickness(28, 22, 28, 22));
        AutomationProperties.SetName(card, "System health summary");
        return card;
    }

    private static string TempWord(double? c) => c switch { null => "", < 50 => "Cool", < 75 => "Warm", < 88 => "Hot", _ => "Very hot" };

    private static string LoadWord(double? pct) => pct switch { null => "", < 10 => "Nearly idle", < 50 => "Light work", < 85 => "Busy", _ => "Working flat out" };

    private Border BuildChartCard()
    {
        _chartTitle = new TextBlock { Style = UiFactory.S(Res.TextStyle.BodyStrong), TextTrimming = TextTrimming.CharacterEllipsis };
        AutomationProperties.SetHeadingLevel(_chartTitle, AutomationHeadingLevel.Level2);
        var span = new TextBlock { Text = "Last 10 minutes", Style = UiFactory.S(Res.TextStyle.Caption), VerticalAlignment = VerticalAlignment.Center };
        ThemeBrushes.Bind(span, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        var head = new Grid();
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.Children.Add(_chartTitle);
        Grid.SetColumn(span, 1);
        head.Children.Add(span);
        _chart = new ReadingChart { WindowSeconds = ChartSeconds, Margin = new Thickness(0, 12, 0, 0) };
        _chartNote = new TextBlock { Style = UiFactory.S(Res.TextStyle.Caption), TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 6, 0, 0) };
        ThemeBrushes.Bind(_chartNote, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        AutomationProperties.SetAccessibilityView(_chartNote, AccessibilityView.Raw);
        var panel = new StackPanel();
        panel.Children.Add(head);
        panel.Children.Add(_chart);
        panel.Children.Add(_chartNote);
        var card = UiFactory.Surface(panel, new Thickness(20, 16, 20, 16));
        AutomationProperties.SetName(card, "Last 10 minutes");
        return card;
    }

    /// <summary>Every reading: its name, a small trend line and its value now. Choosing one shows it in the chart.</summary>
    private Border BuildList(List<ReadingDescriptor> readings)
    {
        _rows.Clear();
        var list = new StackPanel { Spacing = 2 };
        foreach (var desc in readings)
        {
            var name = new TextBlock
            {
                Text = ShortTitle(desc),
                Style = UiFactory.S(Res.TextStyle.Caption),
                TextTrimming = TextTrimming.CharacterEllipsis,
                VerticalAlignment = VerticalAlignment.Center,
            };
            var line = new Polyline { StrokeThickness = 1.6, StrokeLineJoin = PenLineJoin.Round, Width = SparkWidth, Height = SparkHeight, VerticalAlignment = VerticalAlignment.Center };
            ThemeBrushes.Bind(line, Shape.StrokeProperty, Res.Brush.AccentText);
            AutomationProperties.SetAccessibilityView(line, AccessibilityView.Raw);
            var value = new TextBlock { Style = UiFactory.S(Res.TextStyle.BodyStrong), MinWidth = 52, TextAlignment = TextAlignment.Right, VerticalAlignment = VerticalAlignment.Center };
            var grid = new Grid { ColumnSpacing = 10 };
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            grid.Children.Add(name);
            Grid.SetColumn(line, 1);
            grid.Children.Add(line);
            Grid.SetColumn(value, 2);
            grid.Children.Add(value);
            var button = new Button
            {
                Content = grid,
                HorizontalAlignment = HorizontalAlignment.Stretch,
                HorizontalContentAlignment = HorizontalAlignment.Stretch,
                Padding = new Thickness(12, 9, 12, 9),
                BorderThickness = new Thickness(0),
                Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
                CornerRadius = new CornerRadius(6),
            };
            var key = Key(desc);
            button.Click += (_, _) => Select(key);
            AutomationProperties.SetName(button, ShortTitle(desc));
            list.Children.Add(button);
            _rows.Add(new HealthRow { Descriptor = desc, Root = button, Value = value, Line = line });
        }
        var card = UiFactory.Surface(list, new Thickness(6));
        AutomationProperties.SetName(card, "All readings");
        return card;
    }

    /// <summary>The reading's name in a few words: a graphics card's "Fan 1" is "Graphics fan 1", not its full product name.</summary>
    private static string ShortTitle(ReadingDescriptor d) =>
        string.IsNullOrWhiteSpace(d.Subtitle) ? d.Title
        : d.DeviceKind == DeviceKinds.Gpu && d.Title.StartsWith("Fan", StringComparison.Ordinal) ? $"Graphics f{d.Title[1..]}"
        : $"{d.Title} ({d.Subtitle})";

    private void Select(string key)
    {
        _selected = key;
        foreach (var row in _rows)
        {
            var on = Key(row.Descriptor) == key;
            row.Root.Background = on ? ThemeBrushes.Resolve(this, Res.Brush.Inset) : new SolidColorBrush(Microsoft.UI.Colors.Transparent);
            AutomationProperties.SetItemStatus(row.Root, on ? "Shown in the chart" : "");
        }
        if (_rows.FirstOrDefault(r => Key(r.Descriptor) == key) is { } chosen && _chart is not null && _chartTitle is not null)
        {
            _chartTitle.Text = ShortTitle(chosen.Descriptor);
            _chart.AccessibleName = $"{ShortTitle(chosen.Descriptor)} over the last 10 minutes";
            ConfigureChartAxis(_chart, chosen.Descriptor);
        }
        UpdateReadings();
    }

    private Card BuildExplanationCard(string title, string message)
    {
        var res = Application.Current.Resources;
        var panel = new StackPanel { Spacing = 8 };

        var head = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
        var icon = new FontIcon
        {
            Glyph = Glyphs.Info,
            FontSize = 20,
            Foreground = ThemeBrushes.Resolve(this, Res.Brush.AccentText),
            VerticalAlignment = VerticalAlignment.Center,
        };
        icon.ActualThemeChanged += (_, _) => icon.Foreground = ThemeBrushes.Resolve(icon, Res.Brush.AccentText);
        AutomationProperties.SetAccessibilityView(icon, AccessibilityView.Raw);
        head.Children.Add(icon);

        var titleText = new TextBlock
        {
            Text = title,
            Style = (Style)res[Res.TextStyle.SectionTitle],
            TextWrapping = TextWrapping.Wrap,
            VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetHeadingLevel(titleText, AutomationHeadingLevel.Level2);
        head.Children.Add(titleText);
        panel.Children.Add(head);

        panel.Children.Add(new TextBlock
        {
            Text = message,
            Style = (Style)res[Res.TextStyle.Body],
            TextWrapping = TextWrapping.Wrap,
        });

        var card = new Card { Content = panel };
        AutomationProperties.SetName(card, title);
        return card;
    }

    private static void ConfigureChartAxis(ReadingChart chart, ReadingDescriptor desc)
    {
        switch (desc.Kind)
        {
            case ReadingKind.Temperature:
                chart.ConfigureAxis(
                    minBound: 30,
                    maxBound: 90,
                    axisSuffix: "°",
                    autoExpandMax: true,
                    autoShrinkMin: true,
                    expandStep: 10,
                    hardMax: Math.Max(120, desc.PrimarySpec.Max ?? 125));
                break;
            case ReadingKind.Load:
            case ReadingKind.FanDuty:
                chart.ConfigureAxis(
                    minBound: 0,
                    maxBound: 100,
                    axisSuffix: "%");
                break;
            case ReadingKind.FanRpm:
                chart.ConfigureAxis(
                    minBound: 0,
                    maxBound: 2000,
                    axisSuffix: "",
                    autoExpandMax: true,
                    autoShrinkMin: false,
                    expandStep: 500,
                    hardMax: Math.Max(5000, desc.PrimarySpec.Max ?? 10000));
                break;
        }
    }

    // ------------------------------------------------------------------ live updates (in-place, focus-preserving)

    private void UpdateReadings()
    {
        if (_rows.Count == 0)
        {
            return;
        }
        var now = SensorHistory.NowSeconds;
        foreach (var u in _factUpdates)
        {
            u();
        }
        foreach (var row in _rows)
        {
            var desc = row.Descriptor;
            var live = App.Properties.GetEntry(desc.DeviceId, desc.PrimaryPropertyId)?.NumberValue;
            var window = SensorHistory.Shared.GetWindow(desc.DeviceId, desc.PrimaryPropertyId, now, live, ChartSeconds);
            row.Value.Text = window.Current is { } cur ? FormatValue(cur, desc.Kind) : "–";
            DrawSpark(row.Line, window, desc.Kind);
            if (Key(desc) == _selected && _chart is not null && _chartNote is not null)
            {
                _chart.Update(window, BuildSpokenSummary(desc, window, null));
                _chartNote.Text = window.Max is { } max && window.Current is { } c
                    ? Math.Abs(max - c) < 0.5 ? $"Now {FormatValue(c, desc.Kind)}, the highest in {Span(window)}." : $"Highest in {Span(window)}: {FormatValue(max, desc.Kind)}."
                    : "Waiting for a reading.";
            }
        }
        UpdateSummary();
    }

    /// <summary>How far back the history goes (it starts when Orlum opens).</summary>
    private static string Span(SensorWindow window)
    {
        var since = window.Points.Count > 0 ? window.Points[0].OffsetSeconds : 0;
        return since > 30 ? $"the last {Math.Max(1, (int)Math.Round((ChartSeconds - since) / 60))} min" : "the last 10 minutes";
    }

    private static string FormatValue(double v, ReadingKind kind) => kind switch
    {
        ReadingKind.Temperature => $"{Math.Round(v):0}°C",
        ReadingKind.FanRpm => $"{Math.Round(v).ToString("N0", CultureInfo.CurrentCulture)} rpm",
        _ => $"{Math.Round(v):0}%",
    };

    /// <summary>
    /// The small trend line: across the history there is (at least a minute), scaled to the values seen so small changes
    /// show (with a floor on the range so a steady reading stays a flat line).
    /// </summary>
    private static void DrawSpark(Polyline line, SensorWindow window, ReadingKind kind)
    {
        var pts = window.Points.ToList();
        var points = new PointCollection();
        if (pts.Count > 0)
        {
            var first = Math.Min(pts.Min(p => p.OffsetSeconds), ChartSeconds - 60.0);
            var lo = pts.Min(p => p.Value);
            var hi = pts.Max(p => p.Value);
            var floor = kind switch { ReadingKind.Temperature => 10.0, ReadingKind.FanRpm => 400.0, _ => 20.0 };
            if (hi - lo < floor)
            {
                var mid = (hi + lo) / 2;
                lo = mid - floor / 2;
                hi = mid + floor / 2;
            }
            foreach (var p in pts)
            {
                var x = (p.OffsetSeconds - first) / (ChartSeconds - first) * (SparkWidth - 2) + 1;
                var y = SparkHeight - 2 - (p.Value - lo) / (hi - lo) * (SparkHeight - 4);
                points.Add(new Windows.Foundation.Point(x, y));
            }
        }
        line.Points = points;
    }

    /// <summary>One sentence: hot or working hard when something is, else that all is calm.</summary>
    private void UpdateSummary()
    {
        if (_summaryText is null || _summaryDot is null)
        {
            return;
        }
        var hot = _rows.Where(r => r.Descriptor.Kind == ReadingKind.Temperature && Value(r.Descriptor) >= WarmTemperatureCelsius).ToList();
        var busy = _rows.Where(r => r.Descriptor.Kind == ReadingKind.Load && Value(r.Descriptor) >= 85).ToList();
        var warm = _rows.Any(r => r.Descriptor.Kind == ReadingKind.Temperature && Value(r.Descriptor) >= ComfortableTemperatureCelsius);
        var working = _rows.Any(r => r.Descriptor.Kind == ReadingKind.Load && Value(r.Descriptor) >= 50);
        _summaryText.Text = hot.Count > 0
            ? $"Running warm: {string.Join(", ", hot.Select(r => $"{r.Descriptor.Title.ToLowerInvariant()} is {FormatValue(Value(r.Descriptor)!.Value, ReadingKind.Temperature)}"))}."
            : busy.Count > 0
                ? $"Working hard: {string.Join(", ", busy.Select(r => $"{r.Descriptor.Title.ToLowerInvariant()} is {FormatValue(Value(r.Descriptor)!.Value, ReadingKind.Load)}"))}."
                : warm || working ? "Everything is normal. Your PC is doing some work." : "Cool and quiet. Nothing is working hard right now.";
        _summaryDot.Fill = ThemeBrushes.Resolve(this, hot.Count > 0 ? Res.Brush.Warn : Res.Brush.Good);
    }

    // ------------------------------------------------------------------ formatting & plain-text alternatives

    private static string SpokenUnit(ReadingKind kind) => kind switch
    {
        ReadingKind.Temperature => "degrees Celsius",
        ReadingKind.Load or ReadingKind.FanDuty => "percent",
        ReadingKind.FanRpm => "rpm",
        _ => "",
    };

    private static string FormatSpokenNumber(double value) =>
        Math.Round(value).ToString("0", CultureInfo.InvariantCulture);

    /// <summary>
    /// Build a plain-language spoken summary for screen readers, e.g.
    /// "Processor load, 23 percent now, between 12 and 40 percent in the last 10 minutes".
    /// </summary>
    private static string BuildSpokenSummary(ReadingDescriptor desc, SensorWindow window, double? secondaryDuty)
    {
        var name = string.IsNullOrWhiteSpace(desc.Subtitle) ? desc.Title : $"{desc.Title} ({desc.Subtitle})";
        if (window.Current is not { } cur)
        {
            return $"{name}, waiting for reading";
        }
        var unit = SpokenUnit(desc.Kind);
        var curText = FormatSpokenNumber(cur);
        var dutyNote = desc.Kind == ReadingKind.FanRpm && secondaryDuty is { } duty
            ? $" ({FormatSpokenNumber(duty)} percent)"
            : "";

        if (window.Min is not { } min || window.Max is not { } max || window.Points.Count < 2)
        {
            return $"{name}, {curText} {unit}{dutyNote} now";
        }

        var minText = FormatSpokenNumber(min);
        var maxText = FormatSpokenNumber(max);
        if (minText == maxText)
        {
            return $"{name}, {curText} {unit}{dutyNote} now, steady at {minText} {unit} in the last 10 minutes";
        }
        return $"{name}, {curText} {unit}{dutyNote} now, between {minText} and {maxText} {unit} in the last 10 minutes";
    }
}
