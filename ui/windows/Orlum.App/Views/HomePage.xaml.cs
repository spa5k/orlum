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
using Microsoft.UI.Xaml.Shapes;

namespace Orlum.App.Views;

/// <summary>
/// Home, after Windows Settings' Home page:
/// <list type="bullet">
/// <item>The greeting, with one status line under it (how many devices, whether anything needs attention).</item>
/// <item>A calm summary of the lights: the profile that is on (or "Lights on"/"Lights off"), what the lights show in
/// words, their colours as small dots, and the switch for every light. With no devices it welcomes the person and
/// offers Add a device instead.</item>
/// <item>Needs attention, only while something does: a device that isn't working, another lighting app, a battery
/// that is running out, a warning from the service. Each says what to do and offers the button that does it.</item>
/// <item>Lighting: switch profile (the main place to do it), brightness of every light, colours and effects.</item>
/// <item>Devices: one card each that opens the device's page (memory sticks are one card; this PC is on System).</item>
/// </list>
/// Each fact is shown once: the profile and look in the summary, batteries and temperatures on the device cards.
/// </summary>
[System.Diagnostics.CodeAnalysis.SuppressMessage("Design", "CA1001", Justification = "WinUI never disposes pages; this page releases its disposables in OnNavigatedFrom.")]
public sealed partial class HomePage : ShellPage
{
    private static readonly TimeSpan BrightnessThrottle = TimeSpan.FromMilliseconds(120);

    private readonly HashSet<DeviceItem> _watched = [];
    private LatestWinsThrottle<float>? _brightnessThrottle;
    private IReadOnlyList<string> _warnings = [];
    private IReadOnlyList<string> _conflicts = [];
    private bool _updating;
    private bool _switchBusy;

    // Summary
    private readonly Border _summary;
    private readonly Border _summaryIcon = new() { Width = 56, Height = 56, CornerRadius = new CornerRadius(8), VerticalAlignment = VerticalAlignment.Center };
    private readonly FontIcon _summaryGlyph = new() { FontSize = 24 };
    private readonly TextBlock _summaryTitle = new() { TextWrapping = TextWrapping.Wrap };
    private readonly TextBlock _summaryLine = new() { TextWrapping = TextWrapping.Wrap };
    private readonly StackPanel _summaryDots = new() { Orientation = Orientation.Horizontal, Spacing = 6, Margin = new Thickness(0, 8, 0, 0) };
    private readonly ToggleSwitch _master = new() { OnContent = "", OffContent = "", MinWidth = 0, Width = 40, VerticalAlignment = VerticalAlignment.Center };
    private readonly TextBlock _masterText = new() { VerticalAlignment = VerticalAlignment.Center };
    private readonly StackPanel _masterPanel = new() { Orientation = Orientation.Horizontal, Spacing = 12, VerticalAlignment = VerticalAlignment.Center };
    private bool _summaryOn;
    private readonly Button _addDevice = new() { Content = "Add a device", VerticalAlignment = VerticalAlignment.Center };

    // Needs attention
    private readonly StackPanel _attention = new() { Visibility = Visibility.Collapsed };
    private readonly SettingsGroup _attentionRows = new();

    // Lighting
    private readonly StackPanel _lighting = new();
    private readonly SettingsGroup _lightingRows = new();
    private readonly ComboBox _profiles = new() { MinWidth = 200, PlaceholderText = "Choose a profile" };
    private readonly SettingsRow _profileRow;
    private readonly SettingsRow _starterRow;
    private readonly SettingsRow _saveRow;
    private readonly SettingsRow _brightnessRow;
    private readonly Slider _brightness;
    private readonly TextBlock _brightnessText;
    private readonly SettingsRow _effectsRow;

    // Devices
    private readonly StackPanel _devices = new();
    private readonly SettingsGroup _deviceRows = new();
    private readonly Dictionary<string, SettingsRow> _rows = new(StringComparer.Ordinal);

    public HomePage()
    {
        InitializeComponent();

        _summary = BuildSummary();
        Body.Children.Add(_summary);

        // Needs attention comes right under the summary: it is the one thing the person may have to act on.
        AutomationProperties.SetName(_attentionRows, "Needs attention");
        _attention.Children.Add(new SectionHeader { Title = "Needs attention" });
        _attention.Children.Add(_attentionRows);
        Body.Children.Add(_attention);

        // Lighting
        _profiles.SelectionChanged += OnProfileChosen;
        _profileRow = new SettingsRow { Header = "Profile", Description = "Change every light at once", Glyph = Glyphs.Profiles, Content = _profiles };
        _starterRow = SettingsRow.Link("Profiles", "Looks for all your lights at once: ready-made ones, and your own", Glyphs.Profiles,
            () => App.Shell.NavigateTo(new NavRequest(NavKeys.Profiles)));
        var save = new Button { Content = "Save as profile" };
        AutomationProperties.SetName(save, "Save as profile");
        save.Click += (_, _) => App.Shell.SaveCurrentAsProfile();
        _saveRow = new SettingsRow { Header = "Save this look", Description = "Keep how every light looks now, to switch back to it later", Glyph = Glyphs.Save, Content = save };
        (var brightness, _brightness, _brightnessText) = UiFactory.ValueSlider("Brightness of every light", 1, 100, 1);
        _brightness.ValueChanged += OnBrightnessChanged;
        _brightnessRow = new SettingsRow { Header = "Brightness", Description = "Every light at once", Glyph = "", Content = brightness };
        _effectsRow = SettingsRow.Link("Colours and effects", "Choose what each device shows", Glyphs.Lighting,
            () => App.Shell.NavigateTo(new NavRequest(NavKeys.Lighting)));
        AutomationProperties.SetName(_lightingRows, "Lighting");
        _lightingRows.Items.Add(_profileRow);
        _lightingRows.Items.Add(_starterRow);
        _lightingRows.Items.Add(_saveRow);
        _lightingRows.Items.Add(_brightnessRow);
        _lightingRows.Items.Add(_effectsRow);
        _lighting.Children.Add(new SectionHeader { Title = "Lighting" });
        _lighting.Children.Add(_lightingRows);
        Body.Children.Add(_lighting);

        // Devices
        AutomationProperties.SetName(_deviceRows, "Devices");
        _devices.Children.Add(new SectionHeader { Title = "Devices" });
        _devices.Children.Add(_deviceRows);
        Body.Children.Add(_devices);

        PageLayout.RegisterSection("lights", "Lights", _summary);
        PageLayout.RegisterSection("attention", "Needs attention", _attention);
        PageLayout.RegisterSection("lighting", "Profile and brightness", _lighting);
        PageLayout.RegisterSection("devices", "Devices", _devices);
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        PageLayout.Title = HomeWords.Greeting(DateTime.Now);
        _brightnessThrottle = new LatestWinsThrottle<float>(BrightnessThrottle, ApplyBrightnessAsync, _ => { });
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Store.Refreshed += OnStoreRefreshed;
        App.Store.PropertyChanged += OnStorePropertyChanged;
        App.Store.Profiles.CollectionChanged += OnProfilesChanged;
        App.Properties.ValuesChanged += OnValuesChanged;
        App.Updates.Changed += OnUpdateChanged;
        App.Properties.DescriptorsChanged += OnDescriptorsChanged;
        RebuildAll();
        LoadProblemsAsync().SafeFireAndForget("LoadProblems");
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        App.Store.Devices.CollectionChanged -= OnDevicesChanged;
        App.Store.Refreshed -= OnStoreRefreshed;
        App.Store.PropertyChanged -= OnStorePropertyChanged;
        App.Store.Profiles.CollectionChanged -= OnProfilesChanged;
        App.Properties.ValuesChanged -= OnValuesChanged;
        App.Updates.Changed -= OnUpdateChanged;
        App.Properties.DescriptorsChanged -= OnDescriptorsChanged;
        foreach (var d in _watched)
        {
            d.PropertyChanged -= OnDeviceChanged;
        }
        _watched.Clear();
        _brightnessThrottle?.Dispose();
        _brightnessThrottle = null;
    }

    /// <summary>The devices Home lists: everything but this PC (System shows it), memory sticks as one entry.</summary>
    private static List<IGrouping<string, DeviceItem>> Entries() =>
        App.Store.Devices.Where(d => d.Kind != DeviceKinds.System)
            .OrderBy(d => NavigationModel.KindOrder(d.Kind))
            .GroupBy(d => NavigationModel.GroupedKinds.Contains(d.Kind) ? d.Kind : d.Id)
            .ToList();

    // ------------------------------------------------------------------ summary

    private Border BuildSummary()
    {
        _summaryIcon.Child = _summaryGlyph;
        _summaryIcon.ActualThemeChanged += (_, _) => PaintSummaryIcon();
        _summaryIcon.Loaded += (_, _) => PaintSummaryIcon();
        _summaryTitle.Style = UiFactory.S(Res.TextStyle.SectionTitle);
        _summaryTitle.FontSize = 20;
        AutomationProperties.SetHeadingLevel(_summaryTitle, AutomationHeadingLevel.Level2);
        _summaryLine.Style = UiFactory.S(Res.TextStyle.Body);
        ThemeBrushes.Bind(_summaryLine, TextBlock.ForegroundProperty, Res.Brush.TextSecondary);
        _summaryLine.Margin = new Thickness(0, 2, 0, 0);
        AutomationProperties.SetAccessibilityView(_summaryDots, AccessibilityView.Raw);

        var texts = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        texts.Children.Add(_summaryTitle);
        texts.Children.Add(_summaryLine);
        texts.Children.Add(_summaryDots);

        AutomationProperties.SetName(_master, "All lights");
        _master.Toggled += OnMasterToggled;
        _addDevice.Style = UiFactory.S("AccentButtonStyle");
        _addDevice.Click += (_, _) => App.Shell.NavigateTo(new NavRequest(NavKeys.AddDevice));
        // "On"/"Off" before the switch, as Windows Settings shows it.
        _masterText.Style = UiFactory.S(Res.TextStyle.Body);
        AutomationProperties.SetAccessibilityView(_masterText, AccessibilityView.Raw);
        _masterPanel.Children.Add(_masterText);
        _masterPanel.Children.Add(_master);
        var controls = new Grid { VerticalAlignment = VerticalAlignment.Center };
        controls.Children.Add(_masterPanel);
        controls.Children.Add(_addDevice);

        var grid = new Grid { ColumnSpacing = 16 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.Children.Add(_summaryIcon);
        Grid.SetColumn(texts, 1);
        grid.Children.Add(texts);
        Grid.SetColumn(controls, 2);
        grid.Children.Add(controls);

        var card = UiFactory.Surface(grid, new Thickness(20, 18, 20, 18));
        AutomationProperties.SetName(card, "Lights");
        return card;
    }

    private void UpdateSummary()
    {
        var entries = Entries();
        var lit = MasterLights.LightingDevices.ToList();
        var shown = lit.Where(d => d.Source is not null and not OffSource).ToList();
        var profile = App.Store.ActiveProfile is { } active ? App.Store.Profiles.FirstOrDefault(p => p.Name == active) : null;

        string glyph;
        if (entries.Count == 0)
        {
            glyph = Glyphs.Devices;
            _summaryTitle.Text = "No devices yet";
            _summaryLine.Text = "Plug in your mouse, keyboard, headset or lights, and Orlum finds them by itself.";
        }
        else if (lit.Count == 0)
        {
            glyph = Glyphs.Lighting;
            _summaryTitle.Text = "No lights to change";
            _summaryLine.Text = "None of your devices has lights that Orlum can set.";
        }
        else
        {
            glyph = Glyphs.Lighting;
            var (title, line) = HomeWords.Lights(shown.Select(d => DevicePreview.Describe(d.Source, App.Store.Effects)).ToList(),
                lit.Count, profile is null ? null : ProfileService.DisplayName(profile));
            _summaryTitle.Text = title;
            _summaryLine.Text = shown.Count > 0 ? line : "Turn them on to show your last look again.";
        }
        _summaryLine.Visibility = _summaryLine.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        _summaryGlyph.Glyph = glyph;
        _summaryOn = shown.Count > 0;
        PaintSummaryIcon();

        // The colours that show now, as small dots under the words.
        _summaryDots.Children.Clear();
        foreach (var c in LookColors.Distinct(shown.SelectMany(d => LookColors.Sample(d.Source, 1f))).Take(6))
        {
            var dot = new Ellipse { Width = 12, Height = 12, Fill = new SolidColorBrush(c), StrokeThickness = 1 };
            ThemeBrushes.Bind(dot, Shape.StrokeProperty, Res.Brush.CardStroke);
            _summaryDots.Children.Add(dot);
        }
        _summaryDots.Visibility = _summaryDots.Children.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

        _masterPanel.Visibility = lit.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        _addDevice.Visibility = entries.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        AutomationProperties.SetName(_summary, entries.Count == 0 ? "No devices yet" : "Lights");
        AutomationProperties.SetHelpText(_summary, entries.Count == 0 ? "" : $"{_summaryTitle.Text}. {_summaryLine.Text}".TrimEnd(' ', '.'));
        UpdateSwitch();
        UpdateLighting(lit.Count, shown, profile);
    }

    /// <summary>The icon is in the accent colour while lights are on. Painted again when the theme changes.</summary>
    private void PaintSummaryIcon()
    {
        _summaryIcon.Background = ThemeBrushes.Resolve(_summaryIcon, _summaryOn ? Res.Brush.AccentSoft : Res.Brush.Inset);
        _summaryGlyph.Foreground = ThemeBrushes.Resolve(_summaryIcon, _summaryOn ? Res.Brush.AccentText : Res.Brush.TextSecondary);
    }

    // ------------------------------------------------------------------ lighting

    private void UpdateLighting(int lit, List<DeviceItem> shown, ProfileSummary? active)
    {
        _lighting.Visibility = lit > 0 ? Visibility.Visible : Visibility.Collapsed;
        var profiles = ProfileService.Ordered(App.Store.Profiles);
        _updating = true;
        var names = profiles.Select(ProfileService.DisplayName).ToList();
        if (_profiles.Items.Count != profiles.Count || !_profiles.Items.OfType<ComboBoxItem>().Select(i => (string)i.Content).SequenceEqual(names))
        {
            _profiles.Items.Clear();
            foreach (var s in profiles)
            {
                _profiles.Items.Add(new ComboBoxItem { Content = ProfileService.DisplayName(s), Tag = s.Name });
            }
        }
        _profiles.SelectedItem = _profiles.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string)i.Tag == active?.Name);
        _profileRow.Visibility = profiles.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        _starterRow.Visibility = profiles.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        _saveRow.Visibility = shown.Count > 0 && active is null ? Visibility.Visible : Visibility.Collapsed;
        _brightnessRow.Visibility = shown.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        if (shown.Count > 0)
        {
            _brightness.Value = Math.Max(1, Math.Round(shown.Average(d => d.Brightness) * 100));
            _brightnessText.Text = $"{_brightness.Value:0}%";
        }
        _updating = false;
    }

    private void OnBrightnessChanged(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        _brightnessText.Text = $"{Math.Round(e.NewValue)}%";
        if (!_updating)
        {
            _brightnessThrottle?.Post((float)(e.NewValue / 100.0));
        }
    }

    private async Task ApplyBrightnessAsync(float brightness, CancellationToken ct)
    {
        var targets = await DispatchAsync(() => MasterLights.LightingDevices.Where(d => d.Source is not null and not OffSource).ToList());
        var client = App.Connection.RequireClient();
        foreach (var d in targets)
        {
            if (ct.IsCancellationRequested)
            {
                return;
            }
            try
            {
                await MasterLights.ApplyLookAsync(client, d, d.Source, Math.Max(0.01f, brightness));
            }
            catch (OrlumException)
            {
                // A device that refuses keeps its brightness; its page shows why.
            }
        }
    }

    private Task<T> DispatchAsync<T>(Func<T> work)
    {
        var tcs = new TaskCompletionSource<T>();
        if (!DispatcherQueue.TryEnqueue(() => tcs.SetResult(work())))
        {
            tcs.SetResult(work());
        }
        return tcs.Task;
    }

    private async void OnProfileChosen(object sender, SelectionChangedEventArgs e)
    {
        if (_updating || _profiles.SelectedItem is not ComboBoxItem { Tag: string name }
            || name == App.Store.ActiveProfile || App.Store.Profiles.FirstOrDefault(p => p.Name == name) is not { } profile)
        {
            return;
        }
        try
        {
            if (await ProfileService.LoadAsync(profile))
            {
                App.Shell.Announce($"Profile {ProfileService.DisplayName(profile)} is on");
            }
        }
        catch (Exception ex)
        {
            AppLog.Error("Switching profile", ex);
        }
        UpdateSummary();
    }

    // ------------------------------------------------------------------ needs attention

    private async Task LoadProblemsAsync()
    {
        if (App.Connection.Client is not { IsConnected: true } client)
        {
            return;
        }
        var ct = NavigationToken;
        try
        {
            var status = await client.GetStatusAsync(ct);
            _warnings = status.Warnings.Select(w => w.Message).Where(m => !string.IsNullOrWhiteSpace(m)).ToList();
        }
        catch (OrlumException)
        {
            _warnings = [];
        }
        if (App.Capabilities.Has(Capabilities.DiagnosticsConflicts))
        {
            try
            {
                var conflicts = await client.GetConflictsAsync(ct);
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
        if (!ct.IsCancellationRequested)
        {
            UpdateAttention();
        }
    }

    private void OnUpdateChanged(object? sender, EventArgs e) => UpdateAttention();

    private void UpdateAttention()
    {
        var items = new List<(AttentionWords Words, Action? Go)>();
        foreach (var d in App.Store.Devices)
        {
            var device = d;
            if (HomeWords.DeviceWords(d.Name, d.Status, DeviceWording.IsAsleep(d.Status, d.Kind, d.Id)) is { } words)
            {
                items.Add((words, words.Action == "Open" ? () => App.Shell.OpenDevice(device) : LookAgain));
            }
            else if (d.Status == DeviceStatus.Ok
                && App.Properties.GetEntry(d.Id, PropertyIds.BatteryLevel) is { HasValue: true, NumberValue: { } level }
                && HomeWords.IsLowBattery(level, App.Properties.GetEntry(d.Id, PropertyIds.BatteryCharging)?.BoolValue))
            {
                items.Add((HomeWords.LowBatteryWords(d.Name, level), null));
            }
        }
        if (HomeWords.ConflictWords(_conflicts) is { } conflict)
        {
            items.Add((conflict, () => App.Shell.NavigateTo(new NavRequest(NavKeys.AddDevice, Section: "conflicts"))));
        }
        foreach (var w in _warnings)
        {
            items.Add((new AttentionWords("Orlum needs a look", w, "Show me"),
                () => App.Shell.NavigateTo(new NavRequest(NavKeys.AddDevice, Section: "troubleshooting"))));
        }

        var problems = items.Count; // a newer version is news, not a problem
        if (UpdateWords.Attention(App.Updates.Latest) is { } update)
        {
            items.Add((update, () => App.Shell.NavigateTo(new NavRequest(NavKeys.Settings, Section: "updates"))));
        }

        _attentionRows.Items.Clear();
        foreach (var (words, go) in items)
        {
            var icon = new FontIcon { Glyph = _attentionRows.Items.Count < problems ? Glyphs.Warning : Glyphs.Update };
            if (_attentionRows.Items.Count < problems)
            {
                ThemeBrushes.Bind(icon, IconElement.ForegroundProperty, Res.Brush.Warn);
            }
            Button? button = null;
            if (go is not null && words.Action is not null)
            {
                button = new Button { Content = words.Action };
                AutomationProperties.SetName(button, $"{words.Action}: {words.Title}");
                button.Click += (_, _) => go();
            }
            var row = new SettingsRow { Header = words.Title, Description = words.Detail, Content = button! };
            row.HeaderIcon = icon;
            _attentionRows.Items.Add(row);
        }
        _attention.Visibility = items.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        PageLayout.Subtitle = HomeWords.StatusLine(Entries().Count, problems);
    }

    /// <summary>Look for devices again: reopens devices that failed, once the other app is closed or it is plugged in.</summary>
    private async void LookAgain()
    {
        try
        {
            await App.Connection.RequireClient().RescanAsync();
            App.Shell.Announce("Looked for devices again");
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError("Couldn't look for devices again", ex);
        }
        catch (Exception ex)
        {
            AppLog.Error("Looking for devices again", ex);
        }
    }

    // ------------------------------------------------------------------ devices

    private void RebuildDevices()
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

        var entries = Entries();
        var keys = entries.Select(g => g.Key).ToList();
        if (!_deviceRows.Items.OfType<SettingsRow>().Select(r => (string)r.Tag).SequenceEqual(keys))
        {
            _rows.Clear();
            _deviceRows.Items.Clear();
            foreach (var group in entries)
            {
                var first = group.First();
                var title = NavigationModel.GroupedKinds.Contains(first.Kind) ? NavigationModel.KindTitle(first.Kind) : first.Name;
                var row = SettingsRow.Link(title, null, NavigationModel.KindGlyph(first.Kind), () => OpenEntry(group.Key));
                row.Tag = group.Key;
                _rows[group.Key] = row;
                _deviceRows.Items.Add(row);
            }
        }
        foreach (var group in entries)
        {
            UpdateRow(group.Key, group.ToList());
        }
        _devices.Visibility = entries.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    private static void OpenEntry(string key)
    {
        if (Entries().FirstOrDefault(g => g.Key == key)?.First() is { } device)
        {
            App.Shell.OpenDevice(device);
        }
    }

    private void UpdateDevice(DeviceItem d)
    {
        var key = NavigationModel.GroupedKinds.Contains(d.Kind) ? d.Kind : d.Id;
        UpdateRow(key, App.Store.Devices.Where(x => (NavigationModel.GroupedKinds.Contains(x.Kind) ? x.Kind : x.Id) == key).ToList());
    }

    private void UpdateRow(string key, List<DeviceItem> group)
    {
        if (!_rows.TryGetValue(key, out var row) || group.Count == 0)
        {
            return;
        }
        var d = group[0];
        string? problem = null;
        if (group.FirstOrDefault(x => x.Status != DeviceStatus.Ok) is { } bad)
        {
            problem = DeviceNotice.StatusWords(bad.Status, bad.Kind, bad.Id);
        }
        else if (App.Properties.GetEntry(d.Id, PropertyIds.ConnectionLink)?.EnumValue == DeviceWording.LinkDown)
        {
            problem = DeviceWording.OffWords(d.Kind);
        }
        var battery = App.Properties.GetEntry(d.Id, PropertyIds.BatteryLevel) is { Reading: { } reading } ? reading : null;
        var look = d.Zones.Count > 0 && d.Source is not null
            // "Lights off" only while other lights are on: with every light off the summary says so already.
            ? d.Source is OffSource ? (MasterLights.IsOn ? "Lights off" : null) : DevicePreview.Describe(d.Source, App.Store.Effects)
            : null;
        row.Description = HomeWords.DeviceLine(NavigationModel.KindTitle(d.Kind), group.Count, problem, battery, Temperature(d), look);
    }

    /// <summary>The device's own temperature ("36 °C"), for a graphics card.</summary>
    private static string? Temperature(DeviceItem d) =>
        App.Properties.GetEntry(d.Id, "temp.gpu") is { HasValue: true, NumberValue: { } v }
            ? ReadingWords.Celsius(v)
            : null;

    // ------------------------------------------------------------------ master switch

    private void UpdateSwitch()
    {
        _updating = true;
        _master.IsEnabled = MasterLights.IsAvailable && !_switchBusy;
        _master.IsOn = MasterLights.IsOn;
        _masterText.Text = _master.IsOn ? "On" : "Off";
        _updating = false;
    }

    private async void OnMasterToggled(object sender, RoutedEventArgs e)
    {
        if (_updating || _switchBusy)
        {
            return;
        }
        _switchBusy = true;
        _master.IsEnabled = false;
        var on = _master.IsOn;
        _masterText.Text = on ? "On" : "Off";
        try
        {
            await MasterLights.SetAllAsync(on);
        }
        catch (Exception ex)
        {
            AppLog.Error("Lights switch", ex);
        }
        finally
        {
            _switchBusy = false;
            UpdateSwitch();
        }
        App.Shell.Announce(on ? "Lights on" : "Lights off");
    }

    // ------------------------------------------------------------------ updates

    private void RebuildAll()
    {
        RebuildDevices();
        UpdateSummary();
        UpdateAttention();
    }

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => RebuildAll();

    private void OnProfilesChanged(object? sender, NotifyCollectionChangedEventArgs e) => UpdateSummary();

    private void OnStoreRefreshed(object? sender, EventArgs e)
    {
        RebuildAll();
        LoadProblemsAsync().SafeFireAndForget("LoadProblems");
    }

    private void OnStorePropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(LightingStore.ActiveProfile))
        {
            UpdateSummary();
        }
    }

    private void OnValuesChanged(object? sender, PropertyValuesChangedEventArgs e)
    {
        if (App.Store.FindDevice(e.DeviceId) is { } d)
        {
            UpdateDevice(d);
        }
        if (e.PropertyIds.Contains(PropertyIds.BatteryLevel) || e.PropertyIds.Contains(PropertyIds.BatteryCharging))
        {
            UpdateAttention(); // a low battery needs attention
        }
    }

    private void OnDescriptorsChanged(object? sender, string id)
    {
        if (App.Store.FindDevice(id) is { } d)
        {
            UpdateDevice(d);
        }
    }

    private void OnDeviceChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (sender is not DeviceItem d)
        {
            return;
        }
        if (e.PropertyName is nameof(DeviceItem.Summary))
        {
            RebuildDevices();
            UpdateSummary();
            UpdateAttention();
        }
        else if (e.PropertyName is nameof(DeviceItem.Source) or nameof(DeviceItem.Brightness))
        {
            foreach (var group in Entries())
            {
                UpdateRow(group.Key, group.ToList());
            }
            UpdateSummary();
        }
    }
}
