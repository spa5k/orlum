// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Collections.Specialized;
using System.ComponentModel;
using Lightsmith.App.Controls;
using Lightsmith.App.Services;
using Lightsmith.App.Views.Sections;
using Lightsmith.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;
using Windows.ApplicationModel.DataTransfer;

namespace Lightsmith.App.Views;

/// <summary>
/// Cooling &amp; lights (task 4.5). Shows the motherboard, cooler or fan hub: its catalog picture with connectors
/// labelled with each zone's light count, then one row per lighting zone (friendly name, connector, live preview,
/// light count as plain text, on/off). Light counts are read-only here: "Wrong number of lights?" explains that they
/// are changed with <c>lightsmith zone resize</c> from an administrator terminal and offers the command to copy
/// (only when the daemon has <c>zone_resize</c>). A count changed from the CLI updates the page through
/// <c>device.changed</c>. The Cooling view exists only when the board reports fan or temperature readings.
/// </summary>
public sealed partial class CoolingLightsPage : ShellPage
{
    /// <summary>Colours of strips the user switched off, so switching on brings them back (this session only).</summary>
    private static readonly Dictionary<string, string> OffColours = new(StringComparer.Ordinal);

    private readonly List<(ZoneSummary Zone, LedStripPreview Preview, ToggleSwitch Toggle)> _rows = [];
    private SectionBindings _bindings = new();
    private PreviewTimer? _preview;
    private DeviceItem? _board;
    private bool _updating;
    private string? _signature;

    public CoolingLightsPage()
    {
        InitializeComponent();
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _preview = new PreviewTimer(this, RenderPreview);
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Properties.DescriptorsChanged += OnDescriptorsChanged;
        App.Capabilities.Changed += OnCapabilitiesChanged;
        PageLayout.RegisterSection("strips", "Light strips", StripsSection);
        SelectBoard(Request.DeviceId);
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        App.Store.Devices.CollectionChanged -= OnDevicesChanged;
        App.Properties.DescriptorsChanged -= OnDescriptorsChanged;
        App.Capabilities.Changed -= OnCapabilitiesChanged;
        SetBoard(null);
        _preview?.Dispose();
        _bindings.Dispose();
    }

    public override void ApplyRequest(NavRequest request)
    {
        if (request.DeviceId is { } id && id != _board?.Id)
        {
            SelectBoard(id);
        }
        base.ApplyRequest(request);
    }

    public override bool NavigateToSection(string section)
    {
        if (section == "cooling" && ViewTabs.Visibility == Visibility.Visible)
        {
            ViewTabs.SelectedIndex = 1;
            return true;
        }
        if (section == "strips")
        {
            ViewTabs.SelectedIndex = 0;
        }
        return base.NavigateToSection(section);
    }

    // ------------------------------------------------------------------ which board

    private List<DeviceItem> Boards()
    {
        var boards = App.Store.Devices.Where(d => NavigationModel.CoolingKinds.Contains(d.Kind)).ToList();
        // A device asked for explicitly (the developer item uses a virtual strip) is shown too.
        if (Request.DeviceId is { } id && App.Store.FindDevice(id) is { } asked && !boards.Contains(asked))
        {
            boards.Insert(0, asked);
        }
        return boards;
    }

    private void SelectBoard(string? id)
    {
        var boards = Boards();
        var board = boards.FirstOrDefault(b => b.Id == id)
            ?? (_board is not null && boards.Contains(_board) ? _board : null)
            ?? boards.FirstOrDefault(b => b.Status == DeviceStatus.Ok)
            ?? boards.FirstOrDefault();
        SetBoard(board);
        BoardPicker.Items.Clear();
        foreach (var b in boards)
        {
            BoardPicker.Items.Add(new ComboBoxItem { Content = b.Name, Tag = b.Id });
        }
        _updating = true;
        BoardPicker.SelectedIndex = boards.IndexOf(board!);
        _updating = false;
        BoardPicker.Visibility = boards.Count > 1 ? Visibility.Visible : Visibility.Collapsed;
        Rebuild(force: true);
    }

    private void SetBoard(DeviceItem? board)
    {
        if (ReferenceEquals(board, _board))
        {
            return;
        }
        if (_board is not null)
        {
            _board.PropertyChanged -= OnBoardChanged;
        }
        _board = board;
        if (_board is not null)
        {
            _board.PropertyChanged += OnBoardChanged;
        }
    }

    private void OnBoardPicked(object sender, SelectionChangedEventArgs e)
    {
        if (!_updating && BoardPicker.SelectedItem is ComboBoxItem { Tag: string id })
        {
            SelectBoard(id);
        }
    }

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => SelectBoard(_board?.Id);

    private void OnDescriptorsChanged(object? sender, string id)
    {
        if (id == _board?.Id)
        {
            Rebuild();
        }
    }

    private void OnCapabilitiesChanged(object? sender, EventArgs e) => Rebuild(force: true);

    private void OnBoardChanged(object? sender, PropertyChangedEventArgs e)
    {
        switch (e.PropertyName)
        {
            case nameof(DeviceItem.Summary):
                Rebuild(); // e.g. a zone resized from the CLI
                break;
            case nameof(DeviceItem.Source) or nameof(DeviceItem.Brightness):
                UpdateToggles();
                UpdateLook();
                if (_preview is not null)
                {
                    _preview.IsAnimated = EffectPreview.IsSourceAnimated(_board?.Source);
                    _preview.Invalidate();
                }
                break;
        }
    }

    // ------------------------------------------------------------------ building

    private void Rebuild(bool force = false)
    {
        NoticeHost.Children.Clear();
        if (_board is null)
        {
            LightsView.Visibility = Visibility.Collapsed;
            CoolingView.Visibility = Visibility.Collapsed;
            ViewTabs.Visibility = Visibility.Collapsed;
            NoticeHost.Children.Add(DeviceNotice.Create(
                new DeviceStatusPresentation("Not connected", "No motherboard, cooler or fan controller is connected right now.", null, ShowHelpLink: true),
                DevicePageMode.CantControlYet, DeviceStatus.Offline));
            return;
        }
        var d = _board.Summary;
        var signature = string.Join("|", d.Id, d.Status, d.Model, App.Capabilities.HasProperties, App.Capabilities.HasZoneResize,
            string.Join(",", d.Zones.Select(z => $"{z.Name}:{z.LedCount}")),
            string.Join(",", App.Properties.GetSpecs(d.Id).Select(p => p.Id)));
        if (!force && signature == _signature)
        {
            return;
        }
        _signature = signature;

        PageLayout.Subtitle = d.Name;
        var catalog = App.Catalog.ResolveDevice(d.Id, d.Model, d.Kind);
        var names = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var z in d.Zones)
        {
            names[z.Name] = FriendlyName(catalog, z.Name);
        }
        Art.Device = catalog;
        Art.ZoneNames = names;
        Art.ConnectorValues = d.Zones.ToDictionary(z => z.Name, z => (string?)LightCount(z.LedCount), StringComparer.Ordinal);
        AutomationProperties.SetName(Art, $"{d.Name} picture");

        var plan = DeviceSectionPlanner.Plan(d, App.Capabilities.HasProperties, App.Properties.GetValues(d.Id), App.Properties.GetUnavailable(d.Id));
        if (plan.Mode == DevicePageMode.StatusHint)
        {
            LightsView.Visibility = Visibility.Collapsed;
            CoolingView.Visibility = Visibility.Collapsed;
            ViewTabs.Visibility = Visibility.Collapsed;
            NoticeHost.Children.Add(DeviceNotice.Create(plan.EmptyOrStatusState!, plan.Mode, d.Status));
            return;
        }

        BuildStrips(d, names);
        BuildCooling(plan, d);
        if (d.Zones.Count == 0 && !plan.HasCoolingReadings)
        {
            NoticeHost.Children.Add(DeviceNotice.Create(plan.EmptyOrStatusState
                ?? new DeviceStatusPresentation("Can't control this device yet", "Lightsmith can see this device but can't control it yet.", null, true),
                DevicePageMode.CantControlYet, d.Status));
        }
        UpdateTabs(plan.HasCoolingReadings, d.Zones.Count > 0);
        if (_preview is not null)
        {
            _preview.IsAnimated = EffectPreview.IsSourceAnimated(_board.Source);
            _preview.Invalidate();
        }
    }

    private string FriendlyName(Models.CatalogDevice catalog, string zone) =>
        App.Settings.GetUserZoneName(_board!.Id, zone) ?? catalog.FriendlyZoneName(zone) ?? zone;

    private static string LightCount(int n) => n == 1 ? "1 light" : $"{n} lights";

    private void BuildStrips(DeviceSummary d, IReadOnlyDictionary<string, string> names)
    {
        _rows.Clear();
        StripRows.Items.Clear();
        StripsSection.Visibility = d.Zones.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        BoardCard.Visibility = Visibility.Visible;
        var total = d.Zones.Sum(z => z.LedCount);
        StripsHeader.Action = new TextBlock
        {
            Text = $"{LightCount(total)} in total",
            Style = (Style)Application.Current.Resources["LsCaptionTextStyle"],
            VerticalAlignment = VerticalAlignment.Center,
        };
        foreach (var zone in d.Zones)
        {
            var name = names.GetValueOrDefault(zone.Name, zone.Name);
            var preview = new LedStripPreview { Width = 220, VerticalAlignment = VerticalAlignment.Center };
            // The count is plain text: light counts are changed with `lightsmith zone resize` (read-only here).
            var count = new TextBlock
            {
                Text = LightCount(zone.LedCount),
                Style = (Style)Application.Current.Resources["LsBodyTextStyle"],
                VerticalAlignment = VerticalAlignment.Center,
                MinWidth = 64,
            };
            var toggle = new ToggleSwitch { OnContent = "", OffContent = "", MinWidth = 0, VerticalAlignment = VerticalAlignment.Center };
            AutomationProperties.SetName(toggle, $"{name} lights");
            var zoneName = zone.Name;
            toggle.Toggled += async (_, _) => await OnStripToggled(zoneName, toggle.IsOn);
            var content = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 16 };
            content.Children.Add(preview);
            content.Children.Add(count);
            content.Children.Add(toggle);
            var row = new SettingsRow
            {
                Header = name,
                Description = name == zone.Name ? null : $"{zone.Name} connector",
                Content = content,
                StackBelowWidth = 620,
            };
            AutomationProperties.SetName(row, $"{name}, {LightCount(zone.LedCount)}");
            StripRows.Items.Add(row);
            _rows.Add((zone, preview, toggle));
        }
        UpdateToggles();
        UpdateLook();
    }

    private void BuildCooling(DevicePagePlan plan, DeviceSummary d)
    {
        _bindings.Dispose();
        _bindings = new SectionBindings();
        CoolingView.Children.Clear();
        foreach (var section in plan.Sections.Where(s => s.Kind is DeviceSectionKind.Sensors or DeviceSectionKind.Fans))
        {
            foreach (var built in PropertySections.Build(section, d.Id, d.Kind, _bindings))
            {
                CoolingView.Children.Add(built.Element);
            }
        }
        if (plan.HasCoolingReadings)
        {
            PageLayout.RegisterSection("cooling", "Cooling", CoolingView);
        }
    }

    private void UpdateTabs(bool hasCooling, bool hasLights)
    {
        ViewTabs.Visibility = hasCooling && hasLights ? Visibility.Visible : Visibility.Collapsed;
        if (!hasCooling)
        {
            ViewTabs.SelectedIndex = 0;
        }
        var showCooling = hasCooling && (!hasLights || ViewTabs.SelectedIndex == 1);
        LightsView.Visibility = hasLights && !showCooling ? Visibility.Visible : Visibility.Collapsed;
        CoolingView.Visibility = showCooling ? Visibility.Visible : Visibility.Collapsed;
    }

    private void OnTabChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_board is not null)
        {
            UpdateTabs(ViewTabs.Visibility == Visibility.Visible, _board.Zones.Count > 0);
        }
    }

    private void UpdateToggles()
    {
        if (_board is null)
        {
            return;
        }
        _updating = true;
        foreach (var (zone, _, toggle) in _rows)
        {
            toggle.IsOn = DevicePreview.IsZoneLit(_board.Zones, _board.Source, zone.Name);
        }
        _updating = false;
    }

    private void UpdateLook()
    {
        if (_board is null)
        {
            return;
        }
        var look = DevicePreview.Describe(_board.Source, App.Store.Effects);
        ColoursRow.Description = _board.Source is null or OffSource
            ? $"Now: {look}. Choose a style for all your lights, or one strip at a time."
            : $"Now: {look} · {Math.Round(_board.Brightness * 100)}%. Choose a style for all your lights, or one strip at a time.";
    }

    private async Task OnStripToggled(string zone, bool on)
    {
        if (_updating || _board is null)
        {
            return;
        }
        var selector = $"zone:{_board.Id}/{zone}";
        var key = $"{_board.Id}/{zone}";
        try
        {
            var client = App.Connection.RequireClient();
            MutationResult r;
            if (on)
            {
                var colour = OffColours.GetValueOrDefault(key)
                    ?? (_board.Source is StaticSource { Colors.Count: > 0 } s ? s.Colors.FirstOrDefault(c => !IsBlack(c)) : null)
                    ?? "#fff1dc";
                r = await client.SetColorAsync(selector, colour, _board.Brightness > 0 ? _board.Brightness : 1f);
            }
            else
            {
                if (DevicePreview.StaticZoneColors(_board.Zones, _board.Source, zone)?.FirstOrDefault(c => !IsBlack(c)) is { } current)
                {
                    OffColours[key] = current;
                }
                r = await client.SetColorAsync(selector, "#000000");
            }
            App.Shell.ReportMutation(r, on ? "Strip on" : "Strip off");
        }
        catch (LightsmithException ex)
        {
            App.Shell.ShowError(on ? "Couldn't turn the strip on" : "Couldn't turn the strip off", ex);
            UpdateToggles();
        }
    }

    private static bool IsBlack(string hex) => ColorUtil.TryParseHex(hex, out var r, out var g, out var b) && r + g + b == 0;

    private void RenderPreview(double t)
    {
        if (_board is null || _board.Zones.Count == 0)
        {
            return;
        }
        var frame = DevicePreview.ZoneColors(_board.Zones, _board.Source, _board.Brightness, t);
        Art.ZoneColors = frame;
        foreach (var (zone, preview, _) in _rows)
        {
            if (frame.TryGetValue(zone.Name, out var colors))
            {
                preview.SetColors(colors);
            }
            var text = DevicePreview.PreviewText(zone.LedCount, _board.Source, App.Store.Effects);
            if (preview.Description != text)
            {
                preview.Description = text;
            }
        }
    }

    private void OnArtItemInvoked(object? sender, DeviceArtItemEventArgs e)
    {
        Art.SelectedItemId = e.Id;
        var zone = e.Zone ?? (e.Binds?.StartsWith("zone:", StringComparison.Ordinal) == true ? e.Binds[5..] : null);
        var row = _rows.FirstOrDefault(r => string.Equals(r.Zone.Name, zone, StringComparison.OrdinalIgnoreCase));
        row.Toggle?.Focus(FocusState.Keyboard);
        row.Toggle?.StartBringIntoView(new BringIntoViewOptions { VerticalAlignmentRatio = 0.4, AnimationDesired = PreviewTimer.AnimationsEnabled });
    }

    private void OnOpenLighting(object sender, RoutedEventArgs e) => App.Shell.NavigateTo(new NavRequest(NavKeys.Lighting));

    // ------------------------------------------------------------------ "Wrong number of lights?"

    /// <summary>The copyable resize command for one zone, with a placeholder for the count.</summary>
    public static string ResizeCommand(string deviceId, string zone) => $"lightsmith zone resize \"{deviceId}\" \"{zone}\" <number of lights>";

    private async void OnWrongCountClicked(object sender, RoutedEventArgs e)
    {
        if (_board is null)
        {
            return;
        }
        var res = Application.Current.Resources;
        var content = new StackPanel { Spacing = 12, MaxWidth = 560 };
        content.Children.Add(new TextBlock
        {
            TextWrapping = TextWrapping.Wrap,
            Style = (Style)res["LsBodyTextStyle"],
            Text = "Light strips can't tell your PC how many lights they have, so Lightsmith starts with a typical number. "
                + "If colours or effects don't line up, set the real number from a terminal opened as administrator. "
                + "Count the lights on the strip, or look it up on the box.",
        });
        if (App.Capabilities.HasZoneResize)
        {
            content.Children.Add(new TextBlock
            {
                TextWrapping = TextWrapping.Wrap,
                Style = (Style)res["LsBodyTextStyle"],
                Text = "Copy the command for the strip, replace <number of lights> with the real number, and run it. The page updates by itself.",
            });
            foreach (var zone in _board.Zones)
            {
                var name = Art.ZoneNames?.GetValueOrDefault(zone.Name) ?? zone.Name;
                var command = ResizeCommand(_board.Id, zone.Name);
                var box = new TextBox
                {
                    Text = command,
                    IsReadOnly = true,
                    FontFamily = new Microsoft.UI.Xaml.Media.FontFamily("Cascadia Mono, Consolas"),
                    TextWrapping = TextWrapping.Wrap,
                };
                AutomationProperties.SetName(box, $"Command for {name}");
                var copy = new Button { Content = "Copy", VerticalAlignment = VerticalAlignment.Top };
                AutomationProperties.SetName(copy, $"Copy the command for {name}");
                copy.Click += (_, _) =>
                {
                    var package = new DataPackage();
                    package.SetText(command);
                    Clipboard.SetContent(package);
                    App.Shell.Announce($"Copied the command for {name}");
                    copy.Content = "Copied";
                };
                var label = new TextBlock { Text = $"{name} (now {LightCount(zone.LedCount)})", Style = (Style)res["LsLabelTextStyle"] };
                var line = new Grid { ColumnSpacing = 8 };
                line.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                line.Children.Add(box);
                Grid.SetColumn(copy, 1);
                line.Children.Add(copy);
                var block = new StackPanel { Spacing = 4 };
                block.Children.Add(label);
                block.Children.Add(line);
                content.Children.Add(block);
            }
        }
        else
        {
            content.Children.Add(new TextBlock
            {
                TextWrapping = TextWrapping.Wrap,
                Style = (Style)res["LsCaptionTextStyle"],
                Text = "The Lightsmith service on this PC is too old to change light counts. Update Lightsmith first.",
            });
        }
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = "Wrong number of lights?",
            Content = new ScrollViewer { Content = content, VerticalScrollBarVisibility = ScrollBarVisibility.Auto },
            CloseButtonText = "Close",
            DefaultButton = ContentDialogButton.Close,
            RequestedTheme = ActualTheme,
        };
        await dialog.ShowAsync();
    }
}
