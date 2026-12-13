// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;

namespace Orlum.App.Views;

/// <summary>
/// Home (task 4.1): a greeting with a one-line status built from device statuses, daemon warnings and conflicts
/// (problems link to Add a device / Help); the master lights switch (<see cref="MasterLights"/>); one tile per
/// device with its catalog tile image, name, connection, battery when the device has <c>battery.level</c>, and a
/// lighting summary. Choosing a tile opens the device's page.
/// </summary>
public sealed partial class HomePage : ShellPage
{
    private const double TileImageHeight = 96;

    private readonly Dictionary<string, (GridViewItem Item, Image Image, StackPanel Pills, TextBlock Name)> _tiles = new(StringComparer.Ordinal);
    private readonly HashSet<DeviceItem> _watched = [];
    private IReadOnlyList<string> _warnings = [];
    private IReadOnlyList<string> _conflicts = [];
    private bool _updatingSwitch;
    private bool _switchBusy;

    public HomePage()
    {
        InitializeComponent();
        ActualThemeChanged += (_, _) => ReloadImages();
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        PageLayout.Title = Greeting(DateTime.Now);
        PageLayout.RegisterSection("devices", "Your devices", DevicesHeader);
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Store.Refreshed += OnStoreRefreshed;
        App.Properties.ValuesChanged += OnValuesChanged;
        App.Properties.DescriptorsChanged += OnDescriptorsChanged;
        RebuildTiles();
        _ = LoadProblemsAsync();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        App.Store.Devices.CollectionChanged -= OnDevicesChanged;
        App.Store.Refreshed -= OnStoreRefreshed;
        App.Properties.ValuesChanged -= OnValuesChanged;
        App.Properties.DescriptorsChanged -= OnDescriptorsChanged;
        foreach (var d in _watched)
        {
            d.PropertyChanged -= OnDeviceChanged;
        }
        _watched.Clear();
    }

    /// <summary>"Good morning" (5–12), "Good afternoon" (12–18), else "Good evening".</summary>
    public static string Greeting(DateTime now) => now.Hour switch
    {
        >= 5 and < 12 => "Good morning",
        >= 12 and < 18 => "Good afternoon",
        _ => "Good evening",
    };

    // ------------------------------------------------------------------ status line

    private async Task LoadProblemsAsync()
    {
        if (App.Connection.Client is not { IsConnected: true } client)
        {
            return;
        }
        try
        {
            var status = await client.GetStatusAsync();
            _warnings = status.Warnings.Select(w => w.Message).ToList();
        }
        catch (OrlumException)
        {
            _warnings = [];
        }
        if (App.Capabilities.Has(Capabilities.DiagnosticsConflicts))
        {
            try
            {
                var conflicts = await client.GetConflictsAsync();
                _conflicts = (conflicts.Software ?? []).Select(s => s.Name)
                    .Concat(conflicts.Conflicts.Select(c => c.Name))
                    .Where(n => !string.IsNullOrWhiteSpace(n))
                    .Distinct()
                    .ToList();
            }
            catch (OrlumException)
            {
                _conflicts = [];
            }
        }
        UpdateStatus();
    }

    private void UpdateStatus()
    {
        var devices = App.Store.Devices.ToList();
        var problems = new List<string>();
        // A sleeping wireless device is fine.
        var notOk = devices.Count(d => d.Status != DeviceStatus.Ok && !DeviceWording.IsAsleep(d.Status, d.Kind, d.Id));
        if (notOk > 0)
        {
            problems.Add(notOk == 1 ? "1 device needs attention." : $"{notOk} devices need attention.");
        }
        if (_conflicts.Count > 0)
        {
            problems.Add($"{string.Join(" and ", _conflicts.Take(2))} {(_conflicts.Count == 1 ? "is" : "are")} running and can get in the way of your lights.");
        }
        if (_warnings.Count > 0)
        {
            problems.Add(_warnings.Count == 1 ? "Orlum has a warning for you." : $"Orlum has {_warnings.Count} warnings for you.");
        }
        var connected = devices.Count(d => d.Status == DeviceStatus.Ok);
        var count = connected == 1 ? "1 device connected." : $"{connected} devices connected.";
        var oldText = StatusText.Text;
        StatusText.Text = problems.Count == 0 ? $"{count} Everything is working." : $"{count} {string.Join(" ", problems)}";
        HelpLink.Visibility = problems.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        AutomationProperties.SetName(HelpLink, "Get help with these problems");
        UpdateSwitch();
        if (oldText.Length > 0 && oldText != StatusText.Text && problems.Count > 0)
        {
            AutomationProperties.SetLiveSetting(StatusText, Microsoft.UI.Xaml.Automation.Peers.AutomationLiveSetting.Polite);
        }
    }

    private void OnHelpClicked(object sender, RoutedEventArgs e) => App.Shell.NavigateTo(new NavRequest(NavKeys.AddDevice));

    // ------------------------------------------------------------------ master switch

    private void UpdateSwitch()
    {
        _updatingSwitch = true;
        MasterSwitch.IsEnabled = MasterLights.IsAvailable && !_switchBusy;
        MasterSwitch.IsOn = MasterLights.IsOn;
        _updatingSwitch = false;
        ToolTipService.SetToolTip(MasterSwitch, MasterLights.IsAvailable ? null : "No device with lights is connected");
    }

    private async void OnMasterToggled(object sender, RoutedEventArgs e)
    {
        if (_updatingSwitch || _switchBusy)
        {
            return;
        }
        _switchBusy = true;
        MasterSwitch.IsEnabled = false;
        var on = MasterSwitch.IsOn;
        if (on)
        {
            await MasterLights.TurnOnAsync();
        }
        else
        {
            await MasterLights.TurnOffAsync();
        }
        _switchBusy = false;
        UpdateSwitch();
        App.Shell.Announce(on ? "Lights on" : "Lights off");
    }

    // ------------------------------------------------------------------ device tiles

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => RebuildTiles();

    private void OnStoreRefreshed(object? sender, EventArgs e)
    {
        RebuildTiles();
        _ = LoadProblemsAsync();
    }

    private void OnValuesChanged(object? sender, PropertyValuesChangedEventArgs e)
    {
        if (App.Store.FindDevice(e.DeviceId) is { } d)
        {
            UpdateTile(d);
        }
    }

    private void OnDescriptorsChanged(object? sender, string id)
    {
        if (App.Store.FindDevice(id) is { } d)
        {
            UpdateTile(d);
        }
    }

    private void OnDeviceChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (sender is DeviceItem d && e.PropertyName is nameof(DeviceItem.Summary) or nameof(DeviceItem.Source) or nameof(DeviceItem.Brightness))
        {
            UpdateTile(d);
            UpdateStatus();
        }
    }

    private void RebuildTiles()
    {
        var devices = App.Store.Devices.ToList();
        foreach (var gone in _watched.Where(d => !devices.Contains(d)).ToList())
        {
            gone.PropertyChanged -= OnDeviceChanged;
            _watched.Remove(gone);
        }
        foreach (var d in devices.Where(d => _watched.Add(d)))
        {
            d.PropertyChanged += OnDeviceChanged;
        }

        Tiles.Items.Clear();
        foreach (var id in _tiles.Keys.Where(id => devices.All(d => d.Id != id)).ToList())
        {
            _tiles.Remove(id);
        }
        foreach (var d in devices)
        {
            if (!_tiles.TryGetValue(d.Id, out var tile))
            {
                tile = CreateTile(d);
                _tiles[d.Id] = tile;
                _ = LoadImageAsync(d, tile.Image);
            }
            Tiles.Items.Add(tile.Item);
            UpdateTile(d);
        }
        NoDevicesText.Visibility = devices.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        Tiles.Visibility = devices.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
        UpdateStatus();
    }

    private (GridViewItem, Image, StackPanel, TextBlock) CreateTile(DeviceItem d)
    {
        var image = new Image { Height = TileImageHeight, Stretch = Stretch.Uniform, HorizontalAlignment = HorizontalAlignment.Center };
        AutomationProperties.SetAccessibilityView(image, AccessibilityView.Raw);
        var title = new TextBlock
        {
            Text = TileTitle(d),
            Style = (Style)Application.Current.Resources["LsBodyStrongTextStyle"],
            HorizontalAlignment = HorizontalAlignment.Center,
            TextTrimming = TextTrimming.CharacterEllipsis,
        };
        var name = new TextBlock
        {
            Style = (Style)Application.Current.Resources["LsCaptionTextStyle"],
            HorizontalAlignment = HorizontalAlignment.Center,
            TextTrimming = TextTrimming.CharacterEllipsis,
        };
        var pills = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, HorizontalAlignment = HorizontalAlignment.Center };
        var content = new StackPanel { Spacing = 6, Padding = new Thickness(16), Width = 280 };
        content.Children.Add(image);
        content.Children.Add(title);
        content.Children.Add(name);
        content.Children.Add(pills);
        var card = new Border
        {
            Child = content,
            BorderThickness = new Thickness(1),
            CornerRadius = (CornerRadius)Application.Current.Resources["LsCardCornerRadius"],
        };
        ThemeBrushes.Bind(card, Border.BackgroundProperty, "LsCardBrush");
        ThemeBrushes.Bind(card, Border.BorderBrushProperty, "LsCardStrokeBrush");
        var item = new GridViewItem { Content = card, Tag = d.Id, Margin = new Thickness(0, 0, 12, 12), Padding = new Thickness(0) };
        foreach (var t in new UIElement[] { title, name, pills })
        {
            AutomationProperties.SetAccessibilityView(t, AccessibilityView.Raw);
        }
        return (item, image, pills, name);
    }

    private static string TileTitle(DeviceItem d) => NavigationModel.KindTitle(d.Kind);

    private void UpdateTile(DeviceItem d)
    {
        if (!_tiles.TryGetValue(d.Id, out var tile))
        {
            return;
        }
        tile.Name.Text = d.Name;
        tile.Pills.Children.Clear();
        var words = new List<string> { TileTitle(d), d.Name };

        var linkDown = d.Status == DeviceStatus.Ok
            && App.Properties.GetEntry(d.Id, PropertyIds.ConnectionLink)?.EnumValue == DeviceWording.LinkDown;
        var statusText = DeviceNotice.StatusWords(d.Status, d.Kind, d.Id);
        var statusKind = DeviceNotice.StatusKindFor(d.Status);
        if (linkDown)
        {
            statusText = DeviceWording.OffWords(d.Kind);
            statusKind = StatusKind.Neutral;
        }
        else if (d.Status == DeviceStatus.Ok && App.Properties.GetEntry(d.Id, PropertyIds.ConnectionType) is { HasValue: true } conn)
        {
            statusText = conn.DisplayValue;
        }
        tile.Pills.Children.Add(new StatusPill { Text = statusText, Kind = statusKind });
        words.Add(d.Status == DeviceStatus.Ok && !linkDown && statusText != "Connected" ? $"Connected, {statusText}" : statusText);

        if (App.Properties.GetEntry(d.Id, PropertyIds.BatteryLevel) is { Reading: { } reading } battery)
        {
            tile.Pills.Children.Add(new StatusPill { Text = reading, Kind = battery.NumberValue is < 15 ? StatusKind.Warning : StatusKind.Neutral, ShowDot = false });
            words.Add($"Battery {reading}");
        }
        if (d.Zones.Count > 0)
        {
            var look = DevicePreview.Describe(d.Source, App.Store.Effects);
            tile.Pills.Children.Add(new StatusPill { Text = look, Kind = StatusKind.Neutral, ShowDot = false });
            words.Add($"Lights: {look}");
        }
        ToolTipService.SetToolTip(tile.Item, null);
        if (d.Status != DeviceStatus.Ok && !DeviceWording.IsAsleep(d.Status, d.Kind, d.Id) && !string.IsNullOrWhiteSpace(d.Hint))
        {
            words.Add(d.Hint!);
            ToolTipService.SetToolTip(tile.Item, d.Hint);
        }
        AutomationProperties.SetName(tile.Item, string.Join(", ", words));
    }

    private async Task LoadImageAsync(DeviceItem d, Image image)
    {
        try
        {
            var catalog = App.Catalog.ResolveDevice(d.Id, d.Summary.Model, d.Kind);
            var scale = XamlRoot?.RasterizationScale ?? 1.0;
            image.Source = await App.Catalog.GetImageAsync(catalog, Models.CatalogImageRole.Tile, ArtStyles.For(this), TileImageHeight, scale);
        }
        catch (Exception)
        {
            // No picture is fine; the tile still has the name and status.
        }
    }

    private void ReloadImages()
    {
        foreach (var d in App.Store.Devices)
        {
            if (_tiles.TryGetValue(d.Id, out var tile))
            {
                _ = LoadImageAsync(d, tile.Image);
            }
        }
    }

    private void OnTileClicked(object sender, ItemClickEventArgs e)
    {
        var item = Tiles.Items.OfType<GridViewItem>().FirstOrDefault(i => ReferenceEquals(i, e.ClickedItem) || ReferenceEquals(i.Content, e.ClickedItem));
        if (item?.Tag is string id && App.Store.FindDevice(id) is { } device)
        {
            App.Shell.OpenDevice(device);
        }
    }
}
