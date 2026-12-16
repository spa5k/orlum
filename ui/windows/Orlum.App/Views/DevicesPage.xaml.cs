// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using CommunityToolkit.WinUI.Controls;
using Orlum.App.Controls;
using Orlum.App.Models;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

namespace Orlum.App.Views;

/// <summary>
/// Everything connected, like Windows Settings' Bluetooth &amp; devices: "Add a device" on top, then one card per
/// device with its picture, its name, a line only when there is something to say (what it is, asleep, off, or what is
/// wrong and what to do) and its battery at the right. Memory sticks are one card, because they share a page. The
/// cards are kept and updated in place, so live changes never flicker or lose focus or the scroll position. There is
/// no lights switch per card: Home has those, and this list is for finding a device.
/// </summary>
public sealed partial class DevicesPage : ShellPage
{
    /// <summary>The picture box: wide enough for a keyboard, as tall as a card allows.</summary>
    private const double PictureWidth = 48;
    private const double PictureHeight = 40;

    private readonly SectionHeader _heading = new() { Title = "Your devices" };
    private readonly SettingsGroup _list = new();
    private readonly StackPanel _empty;
    private readonly Button _emptyLook;
    private readonly ProgressRing _emptyRing = new() { Width = 20, Height = 20, IsActive = false, Visibility = Visibility.Collapsed };
    private readonly TextBlock _emptyResult = UiFactory.Caption();
    private readonly Dictionary<string, Entry> _entries = new(StringComparer.Ordinal);
    private readonly HashSet<DeviceItem> _watched = [];
    private bool _scanning;

    public DevicesPage()
    {
        InitializeComponent();
        AutomationProperties.SetName(_list, "Your devices");
        var add = SettingsRow.Link("Add a device", "Look again, or get help with a device that isn't listed", Glyphs.Add,
            () => App.Shell.NavigateTo(new NavRequest(NavKeys.AddDevice)));
        Body.Children.Add(add);
        Body.Children.Add(_heading);
        Body.Children.Add(_list);

        _emptyLook = new Button { Content = "Look again", Style = (Style)Application.Current.Resources["AccentButtonStyle"], MinWidth = 120 };
        AutomationProperties.SetName(_emptyLook, "Look again for devices");
        _emptyLook.Click += (_, _) => LookAgainAsync().SafeFireAndForget("Looking for devices");
        _empty = BuildEmpty();
        Body.Children.Add(_empty);

        ActualThemeChanged += (_, _) =>
        {
            foreach (var entry in _entries.Values)
            {
                Update(entry);
            }
        };
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        PageLayout.RegisterSection("devices", "Your devices", _heading);
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Store.Refreshed += OnRefreshed;
        App.Properties.ValuesChanged += OnValuesChanged;
        App.Properties.DescriptorsChanged += OnDescriptorsChanged;
        Sync();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        App.Store.Devices.CollectionChanged -= OnDevicesChanged;
        App.Store.Refreshed -= OnRefreshed;
        App.Properties.ValuesChanged -= OnValuesChanged;
        App.Properties.DescriptorsChanged -= OnDescriptorsChanged;
        foreach (var d in _watched)
        {
            d.PropertyChanged -= OnDeviceChanged;
        }
        _watched.Clear();
    }

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => Sync();

    private void OnRefreshed(object? sender, EventArgs e) => Sync();

    private void OnDescriptorsChanged(object? sender, string deviceId) => Sync();

    private void OnDeviceChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(DeviceItem.Summary))
        {
            Sync();
        }
    }

    private void OnValuesChanged(object? sender, PropertyValuesChangedEventArgs e)
    {
        foreach (var entry in _entries.Values.Where(x => x.Device.Id == e.DeviceId))
        {
            Update(entry);
        }
    }

    /// <summary>Bring the cards in line with the store: update the ones that stay, add and remove the rest.</summary>
    private void Sync()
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

        var wanted = devices.Where(d => d.Kind != DeviceKinds.System)
            .OrderBy(d => NavigationModel.KindOrder(d.Kind))
            .GroupBy(d => NavigationModel.GroupedKinds.Contains(d.Kind) ? "kind:" + d.Kind : d.Id, StringComparer.Ordinal)
            .Select(g => (Key: g.Key, Devices: g.ToList()))
            .ToList();

        foreach (var key in _entries.Keys.Where(k => wanted.All(w => w.Key != k)).ToList())
        {
            _list.Items.Remove(_entries[key].Row);
            _entries.Remove(key);
        }
        for (var i = 0; i < wanted.Count; i++)
        {
            var (key, group) = wanted[i];
            if (!_entries.TryGetValue(key, out var entry))
            {
                entry = Create(group[0]);
                _entries[key] = entry;
            }
            entry.Device = group[0];
            entry.Count = group.Count;
            Update(entry);
            var at = _list.Items.IndexOf(entry.Row);
            if (at != i)
            {
                // Only a new card or a change of order moves a card; an update in place never does.
                if (at >= 0)
                {
                    _list.Items.RemoveAt(at);
                }
                _list.Items.Insert(Math.Min(i, _list.Items.Count), entry.Row);
            }
        }

        var none = wanted.Count == 0;
        var loaded = App.Store.IsLoaded;
        _heading.Visibility = none ? Visibility.Collapsed : Visibility.Visible;
        _list.Visibility = none ? Visibility.Collapsed : Visibility.Visible;
        _empty.Visibility = none && loaded ? Visibility.Visible : Visibility.Collapsed;
    }

    private Entry Create(DeviceItem device)
    {
        var entry = new Entry();
        var right = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, VerticalAlignment = VerticalAlignment.Center };
        right.Children.Add(entry.Experimental);
        right.Children.Add(entry.Problem);
        right.Children.Add(entry.BatteryIcon);
        right.Children.Add(entry.BatteryText);
        ThemeBrushes.Bind(entry.Problem, IconElement.ForegroundProperty, Res.Brush.Warn);
        ThemeBrushes.Bind(entry.BatteryText, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        foreach (var part in new FrameworkElement[] { entry.Experimental, entry.Problem, entry.BatteryIcon, entry.BatteryText })
        {
            AutomationProperties.SetAccessibilityView(part, AccessibilityView.Raw);
        }

        entry.Row = SettingsRow.Link(device.Name, null, null, () => App.Shell.OpenDevice(entry.Device), right);
        // A device picture instead of a small glyph, as Windows shows for devices it knows.
        entry.Row.Resources["SettingsCardHeaderIconMaxSize"] = PictureWidth;
        AutomationProperties.SetAccessibilityView(entry.Picture, AccessibilityView.Raw);
        // The picture only repeats the name: keep its inner image away from screen readers too.
        entry.Picture.Loaded += (s, _) => HideFromScreenReaders((DependencyObject)s);
        entry.Row.HeaderIcon = entry.Picture;
        return entry;
    }

    private void Update(Entry entry)
    {
        var d = entry.Device;
        var grouped = NavigationModel.GroupedKinds.Contains(d.Kind);
        var name = grouped ? NavigationModel.KindTitle(d.Kind) : d.Name;
        var plan = DeviceSectionPlanner.Plan(d.Summary, App.Capabilities.HasProperties,
            App.Properties.GetValues(d.Id), App.Properties.GetUnavailable(d.Id));
        var receiverOnly = App.Properties.GetEntry(d.Id, PropertyIds.ConnectionLink)?.EnumValue == DeviceWording.LinkDown;
        var words = DeviceListWording.Row(name, d.Kind, d.Status, d.Id, receiverOnly,
            canControl: d.Status != DeviceStatus.Ok || plan.Mode == DevicePageMode.Controls, count: entry.Count,
            switchedOff: d.Summary.SwitchedOff);

        SetIfChanged(entry.Row, SettingsCard.HeaderProperty, name);
        SetIfChanged(entry.Row, SettingsCard.DescriptionProperty, words.Line);
        var experimental = d.Summary is { Experimental: true, SwitchedOff: false };
        entry.Experimental.Visibility = experimental ? Visibility.Visible : Visibility.Collapsed;
        entry.Problem.Visibility = words.Tone == DeviceRowTone.Problem ? Visibility.Visible : Visibility.Collapsed;
        // Resting devices are drawn a little quieter, like a paired device that isn't connected in Windows.
        entry.Picture.Opacity = words.Tone == DeviceRowTone.Resting ? 0.55 : 1;

        var battery = App.Properties.GetEntry(d.Id, PropertyIds.BatteryLevel);
        var charging = App.Properties.GetEntry(d.Id, PropertyIds.BatteryCharging)?.BoolValue == true;
        var reading = battery?.Reading;
        var showBattery = reading is not null && words.Tone != DeviceRowTone.Problem;
        entry.BatteryIcon.Visibility = entry.BatteryText.Visibility = showBattery ? Visibility.Visible : Visibility.Collapsed;
        var help = words.Line ?? "";
        if (experimental)
        {
            help = help.Length == 0 ? DeviceListWording.ExperimentalLabel : $"{DeviceListWording.ExperimentalLabel}. {help}";
        }
        if (showBattery)
        {
            entry.BatteryIcon.Glyph = DeviceHeader.BatteryGlyph(battery!.NumberValue, charging);
            entry.BatteryText.Text = reading!;
            var low = battery.NumberValue is < 15 && !charging;
            entry.BatteryIcon.Foreground = ThemeBrushes.Resolve(this, low ? Res.Brush.Warn : Res.Brush.TextSecondary);
            var said = charging ? $"Battery {reading}, charging" : $"Battery {reading}";
            help = help.Length == 0 ? said : $"{help}. {said}";
        }
        // The label and the battery aren't in the description, so screen readers hear it from the card's help text.
        AutomationProperties.SetHelpText(entry.Row, help);
        LoadPictureAsync(entry).SafeFireAndForget("Loading a device picture");
    }

    private static void HideFromScreenReaders(DependencyObject root)
    {
        for (var i = 0; i < Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChildrenCount(root); i++)
        {
            var child = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChild(root, i);
            if (child is UIElement element)
            {
                AutomationProperties.SetAccessibilityView(element, AccessibilityView.Raw);
            }
            HideFromScreenReaders(child);
        }
    }

    private static void SetIfChanged(DependencyObject o, DependencyProperty p, string? value)
    {
        if (!Equals(o.GetValue(p) as string, value))
        {
            o.SetValue(p, value);
        }
    }

    private async Task LoadPictureAsync(Entry entry)
    {
        var d = entry.Device;
        var catalog = App.Catalog.ResolveDevice(d.Id, d.Summary.Model, d.Kind);
        var key = $"{(catalog.Chain.Count > 0 ? catalog.Chain[0].Entry.Id : "")}|{ActualTheme}";
        if (key == entry.PictureKey)
        {
            return;
        }
        entry.PictureKey = key;
        // The light drawings are too faint at this size; the dark ones read well on both themes.
        var source = await App.Catalog.GetImageAsync(catalog, CatalogImageRole.Tile, ArtStyles.For(dark: true), PictureHeight,
            XamlRoot?.RasterizationScale ?? 1);
        if (entry.PictureKey == key)
        {
            entry.Picture.Source = source;
            if (source is null)
            {
                entry.Row.Glyph = NavigationModel.KindGlyph(d.Kind);
            }
        }
    }

    private StackPanel BuildEmpty()
    {
        var icon = new FontIcon { Glyph = Glyphs.Devices, FontSize = 48, HorizontalAlignment = HorizontalAlignment.Center };
        ThemeBrushes.Bind(icon, IconElement.ForegroundProperty, Res.Brush.TextSecondary);
        AutomationProperties.SetAccessibilityView(icon, AccessibilityView.Raw);
        var title = new TextBlock
        {
            Text = "No devices yet",
            Style = UiFactory.S(Res.TextStyle.SectionTitle),
            HorizontalAlignment = HorizontalAlignment.Center,
        };
        AutomationProperties.SetHeadingLevel(title, AutomationHeadingLevel.Level2);
        var text = new TextBlock
        {
            Text = "Plug in your keyboard, mouse or headset, or the receiver of a wireless one, and switch it on. Orlum finds most devices on its own.",
            Style = UiFactory.S(Res.TextStyle.Body),
            TextWrapping = TextWrapping.Wrap,
            TextAlignment = TextAlignment.Center,
            MaxWidth = 440,
            HorizontalAlignment = HorizontalAlignment.Center,
        };
        var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12, HorizontalAlignment = HorizontalAlignment.Center };
        actions.Children.Add(_emptyRing);
        actions.Children.Add(_emptyLook);
        var help = new HyperlinkButton { Content = "My device isn't listed", HorizontalAlignment = HorizontalAlignment.Center };
        help.Click += (_, _) => App.Shell.NavigateTo(new NavRequest(NavKeys.AddDevice, Section: "not-listed"));
        _emptyResult.HorizontalAlignment = HorizontalAlignment.Center;
        _emptyResult.Visibility = Visibility.Collapsed;
        AutomationProperties.SetLiveSetting(_emptyResult, AutomationLiveSetting.Polite);

        var panel = new StackPanel { Spacing = 12, Margin = new Thickness(0, 56, 0, 0), Visibility = Visibility.Collapsed };
        panel.Children.Add(icon);
        panel.Children.Add(title);
        panel.Children.Add(text);
        panel.Children.Add(actions);
        panel.Children.Add(_emptyResult);
        panel.Children.Add(help);
        return panel;
    }

    private async Task LookAgainAsync()
    {
        if (_scanning)
        {
            return;
        }
        _scanning = true;
        _emptyLook.IsEnabled = false;
        _emptyLook.Content = "Looking…";
        _emptyRing.Visibility = Visibility.Visible;
        _emptyRing.IsActive = true;
        var shown = Task.Delay(TimeSpan.FromMilliseconds(900));
        var result = await AddDevicePage.LookAgainAsync();
        var message = result is null ? null : AddDevicePage.Describe(result);
        await shown;
        _scanning = false;
        _emptyLook.IsEnabled = true;
        _emptyLook.Content = "Look again";
        _emptyRing.IsActive = false;
        _emptyRing.Visibility = Visibility.Collapsed;
        if (message is not null)
        {
            _emptyResult.Text = message;
            _emptyResult.Visibility = Visibility.Visible;
            App.Shell.Announce(message);
        }
        Sync();
    }

    private sealed class Entry
    {
        public SettingsRow Row { get; set; } = null!;
        public DeviceItem Device { get; set; } = null!;
        public int Count { get; set; } = 1;
        public string? PictureKey { get; set; }
        public ImageIcon Picture { get; } = new() { Width = PictureWidth, Height = PictureHeight };
        public StatusPill Experimental { get; } = new()
        {
            Text = DeviceListWording.ExperimentalLabel,
            ShowDot = false,
            Visibility = Visibility.Collapsed,
            VerticalAlignment = VerticalAlignment.Center,
        };
        public FontIcon Problem { get; } = new() { Glyph = Glyphs.Warning, FontSize = 16, Visibility = Visibility.Collapsed };
        public FontIcon BatteryIcon { get; } = new() { FontSize = 16, Visibility = Visibility.Collapsed };
        public TextBlock BatteryText { get; } = new() { VerticalAlignment = VerticalAlignment.Center, Visibility = Visibility.Collapsed };
    }
}
