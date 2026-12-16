// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;
using Orlum.App.Controls;
using Orlum.App.Models;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Automation.Peers;

namespace Orlum.App.Views.DevicePanels;

/// <summary>
/// The graphics card page: the card's picture with its temperature and load now, then its fans in one card (that
/// opens to each fan's speed), its memory, any other reading it reports and, only when it has lights, the lighting.
/// How readings change over time is on System: a card here links to it. Numbers keep their width and are not
/// announced as they change.
/// </summary>
internal sealed class GpuPanel : DevicePanel
{
    private const string GpuTemp = "temp.gpu";
    private const string GpuLoad = "load.gpu";
    private const string GpuMemory = "load.gpu_memory";

    /// <summary>Segoe Fluent Icons "Speed high": the closest it has to a fan.</summary>
    private const string FanGlyph = "";

    private readonly PreviewFrame _frame = new();
    private DeviceArt? _picture;

    public GpuPanel(DevicePanelContext context)
        : base(context)
    {
    }

    /// <summary>The picture is drawn beside the readings, so the header has none.</summary>
    public override bool ShowsHeaderPicture => false;

    /// <summary>The 3D picture for the card's number of fans: its catalog entry's count, else the fans it reports.</summary>
    public override string? CatalogShape(CatalogDevice catalog) =>
        (catalog.Fans ?? FanNumbers(Device.Id).Count) >= 3 ? "shapes/gpu-3fan" : "shapes/gpu-2fan";

    private static List<int> FanNumbers(string deviceId) =>
        App.Properties.GetSpecs(deviceId)
            .Select(s => SensorHistory.TryParseFanIndex(s.Id, ".rpm", out var n) || SensorHistory.TryParseFanIndex(s.Id, ".duty", out n) ? n : -1)
            .Where(n => n >= 0)
            .Distinct()
            .Order()
            .ToList();

    private static PropertyEntry? Entry(string deviceId, string propertyId) => App.Properties.GetEntry(deviceId, propertyId);

    protected override bool Build(DevicePagePlan plan)
    {
        var device = Device;
        Context.Stage.Content = BuildHero(device);

        var group = new SettingsGroup { Margin = new Thickness(0, 16, 0, 0) };
        AutomationProperties.SetName(group, "Readings");
        var fans = FanNumbers(device.Id);
        if (fans.Count > 0)
        {
            var row = BuildFans(device, fans);
            group.Items.Add(row);
            Context.Register("fans", "Fans", row);
        }
        if (Entry(device.Id, GpuMemory) is { } memory)
        {
            var row = BuildMemory(memory);
            group.Items.Add(row);
            Context.Register("memory", "Video memory", row);
        }

        // Any other reading the card reports (power, clocks, …) as a row of its own.
        var shown = new HashSet<string>(StringComparer.Ordinal) { GpuTemp, GpuLoad, GpuMemory };
        foreach (var entry in plan.Sections.Where(s => s.Kind is DeviceSectionKind.Sensors or DeviceSectionKind.Fans)
            .SelectMany(s => s.Properties)
            .Where(p => !shown.Contains(p.Id) && !SensorHistory.IsFanRpm(p.Id) && !SensorHistory.IsFanDuty(p.Id))
            .Select(p => Entry(device.Id, p.Id))
            .OfType<PropertyEntry>())
        {
            group.Items.Add(PropertySections.Row(entry, Kind, Context.Bindings));
        }

        // How the readings changed: on System, which keeps them (when this PC has that page).
        if (App.Store.Devices.Any(d => d.Kind == DeviceKinds.System))
        {
            group.Items.Add(SettingsRow.Link("Readings over time", "Temperature and load in the last minutes, on System", Glyphs.Health,
                () => App.Shell.NavigateTo(new NavRequest(NavKeys.Health, Section: "graphics"))));
        }
        if (group.Items.Count > 0)
        {
            Context.Sections.Children.Add(group);
        }

        // The rest the card has: lighting first (only when it has lights), then its other settings.
        foreach (var section in plan.Sections.Where(s => s.Kind is not (DeviceSectionKind.Sensors or DeviceSectionKind.Fans or DeviceSectionKind.Battery)))
        {
            if (section.Kind == DeviceSectionKind.Lighting)
            {
                if (device.Zones.Count > 0)
                {
                    Context.AddTo(Context.Sections, new BuiltSection("lighting", "Lighting", Context.CreateLighting().Section()));
                }
                continue;
            }
            foreach (var built in PropertySections.Build(section, device.Id, Kind, Context.Bindings))
            {
                Context.AddTo(Context.Sections, built);
            }
        }
        return true;
    }

    // ------------------------------------------------------------------ the picture with temperature and load

    private FrameworkElement BuildHero(DeviceItem device)
    {
        _picture = new DeviceArt
        {
            Device = Art.Device,
            ZoneNames = Art.ZoneNames,
            ArtHeight = 150,
            ShowCallouts = false,
            ShowConnectors = false,
            MaxWidth = 320,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetAccessibilityView(_picture, AccessibilityView.Raw);

        var numbers = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 40, VerticalAlignment = VerticalAlignment.Center };
        var updates = new List<Action>();
        void AddNumber(string propertyId, string label, Func<double, string> format, Func<double, string> word)
        {
            if (Entry(device.Id, propertyId) is not { } entry)
            {
                return;
            }
            var value = new TextBlock { Style = UiFactory.S(Res.TextStyle.BigNumber) };
            Microsoft.UI.Xaml.Documents.Typography.SetNumeralAlignment(value, FontNumeralAlignment.Tabular);
            var caption = UiFactory.Caption();
            // A fixed width, so a number or word that changes doesn't move what is beside it.
            var block = new StackPanel { Width = 170 };
            block.Children.Add(value);
            block.Children.Add(caption);
            numbers.Children.Add(block);
            void Update()
            {
                var v = entry.NumberValue;
                value.Text = v is { } n ? format(n) : "–";
                caption.Text = v is { } m ? $"{label} · {word(m)}" : label;
            }
            Context.Bindings.Track(entry, Update);
            updates.Add(Update);
        }
        AddNumber(GpuTemp, "Temperature", ReadingWords.Celsius, ReadingWords.Temperature);
        AddNumber(GpuLoad, "Load", ReadingWords.Percent, ReadingWords.Load);
        foreach (var u in updates)
        {
            u();
        }

        var grid = new Grid { ColumnSpacing = 40, RowSpacing = 16 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        grid.Children.Add(_picture);
        if (numbers.Children.Count > 0)
        {
            grid.Children.Add(numbers);
        }
        // Side by side when there is room; the numbers under the picture on narrow windows.
        void Arrange(double width)
        {
            var wide = width >= 600;
            Grid.SetColumn(numbers, wide ? 1 : 0);
            Grid.SetRow(numbers, wide ? 0 : 1);
            Grid.SetColumnSpan(_picture, wide ? 1 : 2);
            Grid.SetColumnSpan(numbers, wide ? 1 : 2);
            numbers.HorizontalAlignment = wide ? HorizontalAlignment.Left : HorizontalAlignment.Center;
        }
        grid.SizeChanged += (_, e) => Arrange(e.NewSize.Width);
        Arrange(800);
        var card = UiFactory.Surface(grid, new Thickness(24, 20, 32, 20));
        AutomationProperties.SetName(card, "Temperature and load");
        return card;
    }

    public override void RenderPreview(double timeSeconds)
    {
        if (_picture is null || Device.Zones.Count == 0)
        {
            return;
        }
        _frame.Render(Device.Zones, Device.Source, Device.Brightness, timeSeconds);
        if (ReferenceEquals(_picture.ZoneColors, _frame.ByZone))
        {
            _picture.RefreshPreview();
        }
        else
        {
            _picture.ZoneColors = _frame.ByZone;
        }
    }

    // ------------------------------------------------------------------ fans and memory

    /// <summary>All fans in one card ("Resting" when none spins), each fan's speed inside.</summary>
    private SettingsExpanderRow BuildFans(DeviceItem device, List<int> fans)
    {
        var meter = new ReadingMeter();
        var row = new SettingsExpanderRow { Header = "Fans", Glyph = FanGlyph, Content = meter.Element };
        var entries = fans.Select(n => (Rpm: Entry(device.Id, $"fan.{n}.rpm"), Duty: Entry(device.Id, $"fan.{n}.duty"))).ToList();
        var items = new List<object>();
        var updates = new List<Action>();
        for (var i = 0; i < fans.Count; i++)
        {
            var (rpm, duty) = entries[i];
            var fanMeter = new ReadingMeter();
            items.Add(new SettingsRow { Header = $"Fan {fans[i]}", Content = fanMeter.Element });
            updates.Add(() =>
            {
                var r = rpm?.NumberValue;
                var d = duty?.NumberValue;
                var text = r is > 0 ? ReadingWords.Rpm(r.Value, CultureInfo.CurrentCulture) : r is 0 || d is 0 ? "Resting" : d is { } dv ? ReadingWords.Percent(dv) : "–";
                fanMeter.Set(text, d);
            });
        }
        row.Items = items;
        updates.Add(() =>
        {
            var readings = entries.Select(e => (e.Rpm?.NumberValue, e.Duty?.NumberValue)).ToList();
            var (value, detail) = ReadingWords.Fans(readings, CultureInfo.CurrentCulture);
            var duties = readings.Select(r => r.Item2).OfType<double>().ToList();
            meter.Set(value, duties.Count > 0 ? duties.Average() : null);
            var description = value == "Resting" ? "They start by themselves when the card warms up" : detail;
            if (row.Description as string != description)
            {
                row.Description = description;
            }
        });
        void UpdateAll()
        {
            foreach (var u in updates)
            {
                u();
            }
        }
        foreach (var e in entries.SelectMany(e => new[] { e.Rpm, e.Duty }).OfType<PropertyEntry>())
        {
            Context.Bindings.Track(e, UpdateAll);
        }
        UpdateAll();
        return row;
    }

    private SettingsRow BuildMemory(PropertyEntry memory)
    {
        // The width of an expander's chevron at the right, so this meter lines up with the fans' meters.
        var meter = new ReadingMeter();
        meter.Element.Margin = new Thickness(0, 0, 28, 0);
        var row = new SettingsRow { Header = "Video memory", Glyph = NavigationModel.KindGlyph(DeviceKinds.Dram), Content = meter.Element };
        void Update()
        {
            var v = memory.NumberValue;
            meter.Set(v is { } n ? ReadingWords.Percent(n) : "–", v);
            var description = v is { } m ? $"{ReadingWords.MemoryUse(m)} for games and apps" : "Waiting for a reading";
            if (row.Description as string != description)
            {
                row.Description = description;
            }
        }
        Context.Bindings.Track(memory, Update);
        Update();
        return row;
    }
}
