// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using Lightsmith.App.Controls;
using Lightsmith.App.Services;
using Lightsmith.Client;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;

namespace Lightsmith.App.Views;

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
    private const double TwoColumnBreakWidth = 640.0;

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

    private sealed class ReadingCardState
    {
        public required ReadingDescriptor Descriptor { get; init; }
        public required Card Root { get; init; }
        public required TextBlock ValueText { get; init; }
        public required TextBlock UnitText { get; init; }
        public required StatusPill StatusPill { get; init; }
        public required StatusPill? SecondaryPill { get; init; }
        public required ReadingChart Chart { get; init; }
        public required TextBlock RangeText { get; init; }
    }

    private readonly DispatcherQueueTimer _tickTimer;
    private readonly List<ReadingCardState> _cards = [];
    private readonly HashSet<DeviceItem> _watchedDevices = [];
    private IDisposable? _liveLease;
    private string? _signature;

    // Summary card references (rebuilt only when readings appear/disappear).
    private Border? _summaryBadge;
    private FontIcon? _summaryIcon;
    private TextBlock? _summaryTitle;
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
            if (_summaryBadge is not null)
            {
                _summaryBadge.Background = ThemeBrushes.Resolve(this, "LsInsetBrush");
            }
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
                _ = RefreshHealthDevicesAsync();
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
        var targets = HealthDevices().Where(d => d.Status == DeviceStatus.Ok).Select(d => d.Id).ToList();
        foreach (var id in targets)
        {
            await App.Properties.RefreshDeviceAsync(id);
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
                _ = RefreshHealthDevicesAsync();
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
        _cards.Clear();
        _summaryBadge = null;
        _summaryIcon = null;
        _summaryTitle = null;
        _summaryText = null;

        if (!App.Capabilities.HasProperties)
        {
            Sections.Children.Add(BuildExplanationCard(
                "Live readings aren't available",
                "The running Lightsmith service is an older version that doesn't report temperatures, loads or fan speeds yet."));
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
                    "Lightsmith didn't find any temperature, load or fan sensors on this PC right now. "
                    + "Only real sensor readings appear here. If sensors are turned off in your Lightsmith configuration, "
                    + "enable them under [sensors] and restart the service to see live readings."));
            }
            return;
        }

        // Top summary card.
        Sections.Children.Add(BuildSummaryCard());

        // Temperatures section (only when at least one temperature exists).
        var temps = readings.Where(r => r.Kind == ReadingKind.Temperature).ToList();
        if (temps.Count > 0)
        {
            AddSection("temperatures", "Temperatures", "Under 80 °C is comfortable for everyday use.", temps);
        }

        // Load section (only when at least one load reading exists).
        var loads = readings.Where(r => r.Kind == ReadingKind.Load).ToList();
        if (loads.Count > 0)
        {
            AddSection("load", "How busy it is", "Higher means your PC is working harder.", loads);
        }

        // Fans section (only when at least one fan reading exists).
        var fans = readings.Where(r => r.Kind is ReadingKind.FanRpm or ReadingKind.FanDuty).ToList();
        if (fans.Count > 0)
        {
            AddSection("fans", "Fans", "Live speed readings from your fans.", fans);
        }
    }

    private Card BuildSummaryCard()
    {
        var res = Application.Current.Resources;
        _summaryIcon = new FontIcon
        {
            Glyph = Glyphs.Check,
            FontSize = 20,
            Foreground = ThemeBrushes.Resolve(this, "LsGoodBrush"),
            VerticalAlignment = VerticalAlignment.Center,
            HorizontalAlignment = HorizontalAlignment.Center,
        };
        AutomationProperties.SetAccessibilityView(_summaryIcon, AccessibilityView.Raw);

        _summaryBadge = new Border
        {
            Width = 44,
            Height = 44,
            CornerRadius = new CornerRadius(22),
            Background = ThemeBrushes.Resolve(this, "LsInsetBrush"),
            Child = _summaryIcon,
            VerticalAlignment = VerticalAlignment.Center,
        };

        _summaryTitle = new TextBlock
        {
            Text = "Everything is normal",
            Style = (Style)res["LsSectionTitleTextStyle"],
            TextWrapping = TextWrapping.Wrap,
        };
        _summaryText = new TextBlock
        {
            Text = "",
            Style = (Style)res["LsCaptionTextStyle"],
            TextWrapping = TextWrapping.Wrap,
        };
        var words = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
        words.Children.Add(_summaryTitle);
        words.Children.Add(_summaryText);

        var cadence = new TextBlock
        {
            Text = "Updated every few seconds",
            Style = (Style)res["LsSmallTextStyle"],
            VerticalAlignment = VerticalAlignment.Center,
            TextWrapping = TextWrapping.Wrap,
        };

        var layout = new Grid { ColumnSpacing = 16, RowSpacing = 8 };
        layout.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        layout.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        layout.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

        layout.Children.Add(_summaryBadge);
        Grid.SetColumn(words, 1);
        layout.Children.Add(words);
        Grid.SetColumn(cadence, 2);
        layout.Children.Add(cadence);

        layout.SizeChanged += (_, e) =>
        {
            var stack = e.NewSize.Width < 560;
            Grid.SetRow(cadence, stack ? 1 : 0);
            Grid.SetColumn(cadence, stack ? 1 : 2);
            cadence.HorizontalAlignment = stack ? HorizontalAlignment.Left : HorizontalAlignment.Right;
        };

        var card = new Card { Content = layout };
        AutomationProperties.SetName(card, "System health summary");
        return card;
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
            Foreground = ThemeBrushes.Resolve(this, "LsAccentTextBrush"),
            VerticalAlignment = VerticalAlignment.Center,
        };
        icon.ActualThemeChanged += (_, _) => icon.Foreground = ThemeBrushes.Resolve(icon, "LsAccentTextBrush");
        AutomationProperties.SetAccessibilityView(icon, AccessibilityView.Raw);
        head.Children.Add(icon);

        var titleText = new TextBlock
        {
            Text = title,
            Style = (Style)res["LsSectionTitleTextStyle"],
            TextWrapping = TextWrapping.Wrap,
            VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetHeadingLevel(titleText, AutomationHeadingLevel.Level2);
        head.Children.Add(titleText);
        panel.Children.Add(head);

        panel.Children.Add(new TextBlock
        {
            Text = message,
            Style = (Style)res["LsBodyTextStyle"],
            TextWrapping = TextWrapping.Wrap,
        });

        var card = new Card { Content = panel };
        AutomationProperties.SetName(card, title);
        return card;
    }

    private void AddSection(string key, string title, string caption, List<ReadingDescriptor> items)
    {
        var section = new StackPanel();
        section.Children.Add(new SectionHeader { Title = title, Caption = caption });

        var grid = new Grid { ColumnSpacing = 12, RowSpacing = 12 };
        var cards = new List<Card>(items.Count);
        foreach (var desc in items)
        {
            var state = BuildReadingCard(desc);
            _cards.Add(state);
            cards.Add(state.Root);
            grid.Children.Add(state.Root);
        }

        var currentCols = -1;
        void LayoutCards(double width)
        {
            var cols = cards.Count <= 1 || width < TwoColumnBreakWidth ? 1 : 2;
            if (cols == currentCols)
            {
                return;
            }
            currentCols = cols;
            grid.ColumnDefinitions.Clear();
            grid.RowDefinitions.Clear();
            for (var c = 0; c < cols; c++)
            {
                grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            }
            var rows = (int)Math.Ceiling(cards.Count / (double)cols);
            for (var r = 0; r < rows; r++)
            {
                grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            }
            for (var i = 0; i < cards.Count; i++)
            {
                Grid.SetRow(cards[i], i / cols);
                Grid.SetColumn(cards[i], i % cols);
            }
        }

        LayoutCards(TwoColumnBreakWidth);
        grid.SizeChanged += (_, e) => LayoutCards(e.NewSize.Width);

        section.Children.Add(grid);
        Sections.Children.Add(section);
        PageLayout.RegisterSection(key, title, section);
    }

    private static ReadingCardState BuildReadingCard(ReadingDescriptor desc)
    {
        var res = Application.Current.Resources;

        var titleText = new TextBlock
        {
            Text = desc.Title,
            Style = (Style)res["LsLabelTextStyle"],
            TextWrapping = TextWrapping.Wrap,
        };
        var titleBlock = new StackPanel { Spacing = 2 };
        titleBlock.Children.Add(titleText);
        if (!string.IsNullOrWhiteSpace(desc.Subtitle))
        {
            titleBlock.Children.Add(new TextBlock
            {
                Text = desc.Subtitle,
                Style = (Style)res["LsSmallTextStyle"],
                TextWrapping = TextWrapping.Wrap,
            });
        }

        var valueText = new TextBlock
        {
            Text = "—",
            Style = (Style)res["LsBigNumberTextStyle"],
            VerticalAlignment = VerticalAlignment.Bottom,
        };
        var unitText = new TextBlock
        {
            Text = ShortUnit(desc.Kind),
            Style = (Style)res["LsLabelTextStyle"],
            VerticalAlignment = VerticalAlignment.Bottom,
            Margin = new Thickness(0, 0, 0, 5),
        };
        var numberRow = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
        numberRow.Children.Add(valueText);
        numberRow.Children.Add(unitText);
        titleBlock.Children.Add(numberRow);

        var statusPill = new StatusPill { Text = "Waiting", Kind = StatusKind.Neutral, VerticalAlignment = VerticalAlignment.Top };
        StatusPill? secondaryPill = null;
        var pills = new StackPanel { Spacing = 4, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top };
        pills.Children.Add(statusPill);
        if (desc.SecondaryPropertyId is not null)
        {
            secondaryPill = new StatusPill
            {
                Text = "",
                Kind = StatusKind.Neutral,
                ShowDot = false,
                Visibility = Visibility.Collapsed,
                HorizontalAlignment = HorizontalAlignment.Right,
            };
            pills.Children.Add(secondaryPill);
        }

        var head = new Grid { ColumnSpacing = 12, RowSpacing = 6 };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        head.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        head.Children.Add(titleBlock);
        Grid.SetColumn(pills, 1);
        head.Children.Add(pills);
        head.SizeChanged += (_, e) =>
        {
            var narrow = e.NewSize.Width < 300;
            Grid.SetRow(pills, narrow ? 1 : 0);
            Grid.SetColumn(pills, narrow ? 0 : 1);
            pills.HorizontalAlignment = narrow ? HorizontalAlignment.Left : HorizontalAlignment.Right;
        };

        var chart = new ReadingChart
        {
            AccessibleName = string.IsNullOrWhiteSpace(desc.Subtitle)
                ? $"{desc.Title} chart"
                : $"{desc.Title} ({desc.Subtitle}) chart",
        };
        ConfigureChartAxis(chart, desc);

        var rangeText = new TextBlock
        {
            Text = "Waiting for reading…",
            Style = (Style)res["LsSmallTextStyle"],
            TextWrapping = TextWrapping.Wrap,
        };
        // Screen readers already get the full reading and range from ReadingChart's Value pattern.
        AutomationProperties.SetAccessibilityView(rangeText, AccessibilityView.Raw);

        var body = new StackPanel { Spacing = 8 };
        body.Children.Add(head);
        body.Children.Add(chart);
        body.Children.Add(rangeText);

        var card = new Card
        {
            Content = body,
            Padding = new Thickness(16),
        };
        AutomationProperties.SetName(card, string.IsNullOrWhiteSpace(desc.Subtitle) ? desc.Title : $"{desc.Title}, {desc.Subtitle}");

        return new ReadingCardState
        {
            Descriptor = desc,
            Root = card,
            ValueText = valueText,
            UnitText = unitText,
            StatusPill = statusPill,
            SecondaryPill = secondaryPill,
            Chart = chart,
            RangeText = rangeText,
        };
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
        if (_cards.Count == 0)
        {
            return;
        }
        var now = SensorHistory.NowSeconds;
        var warmTemps = new List<(string Name, double Temp)>();
        int tempCount = 0, loadCount = 0, fanCount = 0, restingFans = 0;

        foreach (var card in _cards)
        {
            var desc = card.Descriptor;
            var primary = App.Properties.GetEntry(desc.DeviceId, desc.PrimaryPropertyId);
            var secondary = desc.SecondaryPropertyId is { } secId
                ? App.Properties.GetEntry(desc.DeviceId, secId)
                : null;

            var window = SensorHistory.Shared.GetWindow(desc.DeviceId, desc.PrimaryPropertyId, now, primary?.NumberValue);
            var secondaryDuty = secondary?.NumberValue;

            if (window.Current is { } cur)
            {
                card.ValueText.Text = FormatBigNumber(cur, desc.Kind);
                card.UnitText.Visibility = Visibility.Visible;
                var (pillText, pillKind) = StatusFor(cur, desc.Kind);
                card.StatusPill.Text = pillText;
                card.StatusPill.Kind = pillKind;

                if (card.SecondaryPill is not null)
                {
                    if (secondaryDuty is { } duty)
                    {
                        card.SecondaryPill.Text = $"{Math.Round(duty).ToString("0", CultureInfo.InvariantCulture)}% speed";
                        card.SecondaryPill.Visibility = Visibility.Visible;
                    }
                    else
                    {
                        card.SecondaryPill.Visibility = Visibility.Collapsed;
                    }
                }

                card.RangeText.Text = FormatVisibleRange(window, desc.Kind);
                var spokenSummary = BuildSpokenSummary(desc, window, secondaryDuty);
                card.Chart.Update(window, spokenSummary);

                switch (desc.Kind)
                {
                    case ReadingKind.Temperature:
                        tempCount++;
                        if (cur >= WarmTemperatureCelsius)
                        {
                            warmTemps.Add((desc.Title, cur));
                        }
                        break;
                    case ReadingKind.Load:
                        loadCount++;
                        break;
                    case ReadingKind.FanRpm:
                    case ReadingKind.FanDuty:
                        fanCount++;
                        if (cur <= 0.5)
                        {
                            restingFans++;
                        }
                        break;
                }
            }
            else
            {
                card.ValueText.Text = "—";
                card.UnitText.Visibility = Visibility.Collapsed;
                card.StatusPill.Text = "Waiting";
                card.StatusPill.Kind = StatusKind.Neutral;
                if (card.SecondaryPill is not null)
                {
                    card.SecondaryPill.Visibility = Visibility.Collapsed;
                }
                card.RangeText.Text = "Waiting for reading…";
                card.Chart.Update(window, $"{desc.Title}, waiting for reading");
            }
        }

        UpdateSummary(warmTemps, tempCount, loadCount, fanCount, restingFans);
    }

    private void UpdateSummary(
        List<(string Name, double Temp)> warmTemps,
        int tempCount,
        int loadCount,
        int fanCount,
        int restingFans)
    {
        if (_summaryTitle is null || _summaryText is null || _summaryIcon is null)
        {
            return;
        }
        if (warmTemps.Count > 0)
        {
            _summaryTitle.Text = "Running warm";
            var details = string.Join(", ", warmTemps.Select(w => $"{w.Name} is {Math.Round(w.Temp):0} °C"));
            _summaryText.Text = $"{details}. Your PC is working hard right now.";
            _summaryIcon.Glyph = Glyphs.Warning;
            _summaryIcon.Foreground = ThemeBrushes.Resolve(this, "LsWarnBrush");
            return;
        }

        _summaryTitle.Text = "Everything is normal";
        _summaryIcon.Glyph = Glyphs.Check;
        _summaryIcon.Foreground = ThemeBrushes.Resolve(this, "LsGoodBrush");

        var parts = new List<string>();
        if (tempCount > 0)
        {
            parts.Add(tempCount == 1 ? "Temperature is comfortable" : "Temperatures are comfortable");
        }
        if (fanCount > 0)
        {
            if (restingFans == fanCount)
            {
                parts.Add(fanCount == 1 ? "the fan is resting" : $"all {fanCount} fans are resting");
            }
            else if (restingFans > 0)
            {
                var active = fanCount - restingFans;
                parts.Add($"{active} of {fanCount} fans spinning");
            }
            else
            {
                parts.Add(fanCount == 1 ? "the fan is working normally" : $"all {fanCount} fans are working normally");
            }
        }
        if (parts.Count > 0)
        {
            var joined = string.Join(" and ", parts);
            _summaryText.Text = char.ToUpperInvariant(joined[0]) + joined[1..] + ".";
        }
        else if (loadCount > 0)
        {
            _summaryText.Text = loadCount == 1
                ? "Showing 1 live load reading from this PC."
                : $"Showing {loadCount} live load readings from this PC.";
        }
        else
        {
            _summaryText.Text = "Waiting for the first readings from your PC.";
        }
    }

    // ------------------------------------------------------------------ formatting & plain-text alternatives

    private static string ShortUnit(ReadingKind kind) => kind switch
    {
        ReadingKind.Temperature => "°C",
        ReadingKind.Load or ReadingKind.FanDuty => "%",
        ReadingKind.FanRpm => "rpm",
        _ => "",
    };

    private static string SpokenUnit(ReadingKind kind) => kind switch
    {
        ReadingKind.Temperature => "degrees Celsius",
        ReadingKind.Load or ReadingKind.FanDuty => "percent",
        ReadingKind.FanRpm => "rpm",
        _ => "",
    };

    private static string FormatBigNumber(double value, ReadingKind kind) => kind switch
    {
        ReadingKind.FanRpm => Math.Round(value).ToString("N0", CultureInfo.CurrentCulture),
        _ => Math.Round(value).ToString("0", CultureInfo.InvariantCulture),
    };

    private static string FormatSpokenNumber(double value) =>
        Math.Round(value).ToString("0", CultureInfo.InvariantCulture);

    private static (string Text, StatusKind Kind) StatusFor(double value, ReadingKind kind) => kind switch
    {
        ReadingKind.Temperature when value < ComfortableTemperatureCelsius => ("Cool", StatusKind.Good),
        ReadingKind.Temperature when value < WarmTemperatureCelsius => ("Comfortable", StatusKind.Good),
        ReadingKind.Temperature => ("Running warm", StatusKind.Warning),
        ReadingKind.Load when value < 50 => ("Light", StatusKind.Good),
        ReadingKind.Load when value < 85 => ("Busy", StatusKind.Neutral),
        ReadingKind.Load => ("Heavy", StatusKind.Warning),
        ReadingKind.FanRpm or ReadingKind.FanDuty when value <= 0.5 => ("Resting", StatusKind.Neutral),
        _ => ("Working normally", StatusKind.Good),
    };

    private static string FormatVisibleRange(SensorWindow window, ReadingKind kind)
    {
        if (window.Min is not { } min || window.Max is not { } max)
        {
            return "Waiting for reading…";
        }
        var unit = ShortUnit(kind);
        var sep = kind == ReadingKind.FanRpm ? " " : "";
        var rMin = Math.Round(min);
        var rMax = Math.Round(max);
        if (Math.Abs(rMax - rMin) < 0.5)
        {
            return $"Last minute: steady at {FormatBigNumber(rMin, kind)}{sep}{unit}";
        }
        return $"Last minute: {FormatBigNumber(rMin, kind)} to {FormatBigNumber(rMax, kind)}{sep}{unit}";
    }

    /// <summary>
    /// Build a plain-language spoken summary for screen readers, e.g.
    /// "Processor load, 23 percent now, between 12 and 40 percent in the last minute".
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
            return $"{name}, {curText} {unit}{dutyNote} now, steady at {minText} {unit} in the last minute";
        }
        return $"{name}, {curText} {unit}{dutyNote} now, between {minText} and {maxText} {unit} in the last minute";
    }
}
