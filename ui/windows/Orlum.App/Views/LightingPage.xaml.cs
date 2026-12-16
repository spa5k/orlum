// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using System.Diagnostics;
using System.Text.Json;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using Windows.UI;

namespace Orlum.App.Views;

/// <summary>
/// Lighting (task 4.7, design D4, spec "Lighting page"):
/// <list type="bullet">
/// <item>The master lights switch (<see cref="MasterLights"/>, same as Home) and "Sync all devices".</item>
/// <item>Style: a gallery of "Solid colour", every effect from <c>effects.list</c> (except <c>static</c>, which is the
/// solid colour) and "Off", each with a small preview. Choosing one applies it at once: with sync on to selector
/// <c>all</c>, with sync off to the chosen device. The chosen effect's <see cref="ParamEditor"/> (from its
/// <c>ParamSpec</c>s), the colour and brightness re-apply through the 50 ms latest-wins throttle. With sync off, the
/// device's built-in effects (hardware modes) are offered too.</item>
/// <item>Devices: every device with lights, its live preview, an on/off switch, and a note when the last change
/// skipped it ("keeps its current look") or failed.</item>
/// </list>
/// Sections for search and navigation: <c>effects</c> (Style) and <c>devices</c>.
/// </summary>
[System.Diagnostics.CodeAnalysis.SuppressMessage("Design", "CA1001", Justification = "WinUI never disposes pages; this page releases its disposables in OnNavigatedFrom.")]
public sealed partial class LightingPage : ShellPage
{
    private const string ColorTile = "color";
    private const string OffTile = "off";
    private const int TileLights = 24;
    private static readonly TimeSpan ThrottleInterval = TimeSpan.FromMilliseconds(50);
    private static readonly TimeSpan EchoGuard = TimeSpan.FromMilliseconds(800);

    // Kept for the app session so the page looks the same when the user comes back.
    private static bool s_sync = true;
    private static string? s_targetId;
    private static string s_color = "#fff1dc";
    private static readonly Dictionary<string, string> s_notes = new(StringComparer.Ordinal);
    private static readonly Dictionary<string, (Source Source, float Brightness)> s_beforeOff = new(StringComparer.Ordinal);

    private readonly LatestWinsThrottle<Func<CancellationToken, Task>> _throttle;
    private readonly HashSet<DeviceItem> _watched = [];
    private readonly List<(LedStripPreview Preview, Source Source)> _tilePreviews = [];
    private readonly Dictionary<string, DeviceRow> _rows = new(StringComparer.Ordinal);

    private readonly GridView _gallery = new()
    {
        SelectionMode = ListViewSelectionMode.Single,
        SingleSelectionFollowsFocus = false,
        IsItemClickEnabled = true,
        Padding = new Thickness(0),
    };
    private readonly ComboBox _target = new() { MinWidth = 240 };
    private readonly SettingsGroup _editor = new();
    private readonly ParamEditor _params = new();
    private readonly Slider _brightness = new() { Minimum = 0, Maximum = 100, StepFrequency = 1, Width = 240 };
    private readonly ComboBox _modes = new() { MinWidth = 0, Width = 180, PlaceholderText = "Choose an effect" };
    private readonly SectionHeader _styleHeader = new() { Title = "Effects" };
    private readonly SectionHeader _devicesHeader = new() { Title = "Devices" };
    private readonly SettingsGroup _deviceList = new();
    private readonly StackPanel _styleSection = new();
    private readonly StackPanel _devicesSection = new();
    private readonly TextBlock _empty = new() { TextWrapping = TextWrapping.Wrap, Text = "No device with lights is connected. Open Add a device to look again." };

    private readonly SettingsGroup _targetGroup = new() { Margin = new Thickness(0, 0, 0, 12) };

    // Two columns (design sample 2): style and devices on the left, the chosen style's settings beside them with a
    // live preview of the look. Below SideBySideWidth the settings move under the style tiles.
    private const double SideWidth = 340;
    private const double SideBySideWidth = 860;
    private readonly Grid _layout = new() { ColumnSpacing = 24, RowSpacing = 8 };
    private readonly StackPanel _left = new();
    private readonly StackPanel _side = new() { Spacing = 12 };
    private readonly TextBlock _sideTitle = new() { TextTrimming = TextTrimming.CharacterEllipsis };
    private readonly TextBlock _sideCaption = new() { TextWrapping = TextWrapping.Wrap };
    private SettingsRow? _targetRow, _colorRow, _paramsRow, _offRow, _brightnessRow, _modesRow;
    private PreviewTimer? _preview;
    private string? _tile;
    private string? _paramsFor;
    private long _lastUserChange;
    private bool _updating;
    private bool _switchBusy;
    private bool _built;

    public LightingPage()
    {
        InitializeComponent();
        _throttle = new LatestWinsThrottle<Func<CancellationToken, Task>>(ThrottleInterval, (work, ct) => work(ct), OnThrottleError);
        AutomationProperties.SetName(_gallery, "Style");
        AutomationProperties.SetName(_target, "Change the look of");
        AutomationProperties.SetName(_brightness, "Brightness");
        AutomationProperties.SetName(_modes, "Built-in effect");
        AutomationProperties.SetName(_editor, "Style settings");
        AutomationProperties.SetName(_deviceList, "Devices");
        _gallery.ItemClick += OnTileClicked;
        _gallery.SelectionChanged += OnTileSelectionChanged;
        _target.SelectionChanged += OnTargetChanged;
        _brightness.ValueChanged += OnBrightnessChanged;
        _brightness.ThumbToolTipValueConverter = new PercentFormatter();
        _params.ValuesChanged += (_, _) => OnParamsChanged();
    }

    // ------------------------------------------------------------------ page lifetime

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Store.Effects.CollectionChanged += OnEffectsChanged;
        App.Store.Refreshed += OnStoreRefreshed;
        _preview = new PreviewTimer(this, RenderFrame);
        Build();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        App.Store.Devices.CollectionChanged -= OnDevicesChanged;
        App.Store.Effects.CollectionChanged -= OnEffectsChanged;
        App.Store.Refreshed -= OnStoreRefreshed;
        foreach (var d in _watched)
        {
            d.PropertyChanged -= OnDeviceChanged;
        }
        _watched.Clear();
        _preview?.Dispose();
        _preview = null;
        _throttle.Dispose();
    }

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => Build();

    private void OnEffectsChanged(object? sender, NotifyCollectionChangedEventArgs e) => Build();

    private void OnStoreRefreshed(object? sender, EventArgs e) => Build();

    private void OnDeviceChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (sender is not DeviceItem d)
        {
            return;
        }
        if (e.PropertyName is nameof(DeviceItem.Summary))
        {
            Build();
        }
        else if (e.PropertyName is nameof(DeviceItem.Source) or nameof(DeviceItem.Brightness))
        {
            UpdateRow(d);
            SyncFromState();
            UpdateMaster();
            UpdateAnimation();
        }
    }

    private static List<DeviceItem> LightingDevices => MasterLights.LightingDevices.ToList();

    private DeviceItem? Target => s_sync ? null : LightingDevices.FirstOrDefault(d => d.Id == s_targetId);

    /// <summary>The devices the current choice applies to.</summary>
    private List<DeviceItem> TargetDevices => s_sync ? LightingDevices : Target is { } t ? [t] : [];

    private string? Selector => s_sync ? "all" : Target?.Id;

    // ------------------------------------------------------------------ building

    private void Build()
    {
        var devices = LightingDevices;
        foreach (var gone in _watched.Where(d => !App.Store.Devices.Contains(d)).ToList())
        {
            gone.PropertyChanged -= OnDeviceChanged;
            _watched.Remove(gone);
        }
        foreach (var d in devices.Where(d => _watched.Add(d)))
        {
            d.PropertyChanged += OnDeviceChanged;
        }
        if (!s_sync && devices.All(d => d.Id != s_targetId))
        {
            s_targetId = devices.FirstOrDefault()?.Id;
        }

        if (!_built)
        {
            _built = true;
            BuildStyleSection();
            BuildSide();
            _devicesSection.Children.Add(_devicesHeader);
            _devicesSection.Children.Add(_deviceList);
            _devicesSection.Margin = new Thickness(0, 8, 0, 0);
            _left.Children.Add(_styleSection);
            _left.Children.Add(_devicesSection);
            _layout.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            _layout.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(SideWidth) });
            _layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            _layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            _layout.Children.Add(_left);
            _layout.Children.Add(_side);
            _layout.SizeChanged += (_, e) => ArrangeColumns(e.NewSize.Width);
            Sections.Children.Add(_empty);
            Sections.Children.Add(_layout);
            PageLayout.RegisterSection("effects", "Effects", _styleSection);
            PageLayout.RegisterSection("devices", "Devices", _devicesSection);
        }

        var any = devices.Count > 0;
        _empty.Visibility = any ? Visibility.Collapsed : Visibility.Visible;
        _layout.Visibility = any ? Visibility.Visible : Visibility.Collapsed;

        _updating = true;
        ScopeChoice.SelectedIndex = s_sync ? 0 : 1;
        ScopeChoice.IsEnabled = devices.Count > 1 || !s_sync;
        _updating = false;

        BuildGallery();
        BuildTargets(devices);
        BuildDeviceRows(devices);
        SyncFromState(force: true);
        UpdateMaster();
        UpdateTexts();
        UpdateAnimation();
    }

    private void BuildStyleSection()
    {
        _styleSection.Children.Add(_styleHeader);

        _targetRow = new SettingsRow { Header = "Change the look of", Glyph = "\uE772", Content = _target };
        AutomationProperties.SetName(_targetGroup, "Device");
        _targetGroup.Items.Add(_targetRow);
        _styleSection.Children.Add(_targetGroup);

        _gallery.ItemContainerStyle = (Style)Application.Current.Resources["LsGalleryTileItemStyle"];
        _styleSection.Children.Add(_gallery);

        // Colour: quick colours and a custom colour.
        var colours = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        foreach (var (name, hex) in QuickColours)
        {
            var b = new Button
            {
                Width = 28,
                Height = 28,
                Padding = new Thickness(0),
                CornerRadius = new CornerRadius(14),
                Background = new SolidColorBrush(Parse(hex)),
            };
            ThemeBrushes.Bind(b, Control.BorderBrushProperty, "LsCardStrokeBrush");
            AutomationProperties.SetName(b, name);
            ToolTipService.SetToolTip(b, name);
            b.Click += (_, _) => OnColorPicked(hex);
            colours.Children.Add(b);
        }
        var custom = ParamEditor.CreateColorSwatchButton(s_color, OnColorPicked);
        AutomationProperties.SetName(custom, "Pick a colour");
        colours.Children.Add(custom);
        _colorRow = new SettingsRow { Header = "Colour", Glyph = "\uE790", Content = colours };

        _paramsRow = new SettingsRow
        {
            Header = "Effect settings",
            Description = "Changes show on your lights straight away.",
            Glyph = "\uE713",
            Content = _params,
            StackBelowWidth = 10000,
        };
        _offRow = new SettingsRow
        {
            Header = "Lights off",
            Description = "Choose another style to turn the lights on again.",
            Glyph = Glyphs.Power,
            Content = new TextBlock(),
        };
        _brightnessRow = new SettingsRow { Header = "Brightness", Glyph = "\uE706", Content = _brightness };

        var use = new Button { Content = "Use" };
        AutomationProperties.SetName(use, "Use this built-in effect");
        use.Click += (_, _) => ApplyModeAsync().SafeFireAndForget("ApplyMode");
        var modesPanel = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        modesPanel.Children.Add(_modes);
        modesPanel.Children.Add(use);
        _modesRow = new SettingsRow { Header = "Built-in effects", Glyph = "\uE945", Content = modesPanel };

        foreach (var row in new[] { _colorRow, _paramsRow, _offRow, _brightnessRow, _modesRow })
        {
            row.StackBelowWidth = 10000; // The settings column is narrow: controls always sit under their labels.
            _editor.Items.Add(row);
        }
        _brightness.Width = 250;
        _paramsRow.Description = null;
    }

    /// <summary>The settings column: the chosen look's name, its settings and "Save as scene" (the tiles and the device rows show the look).</summary>
    private void BuildSide()
    {
        _sideTitle.Style = (Style)Application.Current.Resources["LsSectionTitleTextStyle"];
        AutomationProperties.SetHeadingLevel(_sideTitle, AutomationHeadingLevel.Level2);
        _sideCaption.Style = (Style)Application.Current.Resources["LsCaptionTextStyle"];
        var titles = new StackPanel { Spacing = 2, Margin = new Thickness(2, 0, 0, 0) };
        titles.Children.Add(_sideTitle);
        titles.Children.Add(_sideCaption);
        _side.Children.Add(titles);
        _side.Children.Add(_editor);

        var save = new Button { Content = "Save as scene", HorizontalAlignment = HorizontalAlignment.Stretch };
        AutomationProperties.SetHelpText(save, "Save how every device looks now as a scene you can switch back to.");
        save.Click += (_, _) => App.Shell.SaveCurrentAsScene();
        _side.Children.Add(save);
    }

    private void ArrangeColumns(double width)
    {
        var sideBySide = width >= SideBySideWidth;
        _layout.ColumnDefinitions[1].Width = sideBySide ? new GridLength(SideWidth) : new GridLength(0);
        _layout.ColumnSpacing = sideBySide ? 24 : 0;
        Grid.SetColumn(_side, sideBySide ? 1 : 0);
        Grid.SetRow(_side, sideBySide ? 0 : 1);
        _side.Margin = sideBySide ? new Thickness(0, 32, 0, 0) : new Thickness(0, 16, 0, 0);
    }

    private sealed record Tile(string Id, string Name, string Description, EffectInfo? Effect);

    private IEnumerable<Tile> Tiles()
    {
        yield return new Tile(ColorTile, "Solid colour", "One colour", null);
        var order = new[] { EffectPreview.BreathingId, EffectPreview.RainbowWaveId, EffectPreview.SpectrumCycleId, EffectPreview.GradientId };
        foreach (var e in App.Store.Effects.Where(e => e.Id != EffectPreview.StaticId)
                     .OrderBy(e => Array.IndexOf(order, e.Id) is var i and >= 0 ? i : order.Length))
        {
            var words = DevicePage.StripEffectWords(e.Id);
            yield return new Tile(e.Id, words?.Name ?? e.Name, words?.Caption ?? e.Description, e);
        }
        yield return new Tile(OffTile, "Off", "Lights off", null);
    }

    private void BuildGallery()
    {
        var tiles = Tiles().ToList();
        var existing = _gallery.Items.OfType<GridViewItem>().Select(i => ((Tile)i.Tag).Id).ToList();
        if (existing.SequenceEqual(tiles.Select(t => t.Id)))
        {
            return;
        }
        _updating = true;
        _gallery.Items.Clear();
        _tilePreviews.Clear();
        foreach (var tile in tiles)
        {
            // A strip of lights playing the effect, then its name and what it does (as on the Light strip page).
            var preview = new LedStripPreview { Height = 18, Width = 196, Margin = new Thickness(0, 0, 0, 9) };
            AutomationProperties.SetAccessibilityView(preview, AccessibilityView.Raw);
            _tilePreviews.Add((preview, TileSource(tile)));
            var label = new TextBlock
            {
                Text = tile.Name,
                Style = (Style)Application.Current.Resources["LsBodyStrongTextStyle"],
                TextTrimming = TextTrimming.CharacterEllipsis,
                MaxWidth = 196,
            };
            var caption = new TextBlock
            {
                Text = tile.Description,
                Style = (Style)Application.Current.Resources["LsCaptionTextStyle"],
                TextTrimming = TextTrimming.CharacterEllipsis,
                MaxWidth = 196,
            };
            ThemeBrushes.Bind(caption, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
            AutomationProperties.SetAccessibilityView(label, AccessibilityView.Raw);
            AutomationProperties.SetAccessibilityView(caption, AccessibilityView.Raw);
            var content = new StackPanel { Spacing = 1, Padding = new Thickness(12, 12, 12, 10), Width = 216 };
            content.Children.Add(preview);
            content.Children.Add(label);
            content.Children.Add(caption);
            var item = new GridViewItem { Content = content, Tag = tile };
            AutomationProperties.SetName(item, tile.Name);
            if (!string.IsNullOrWhiteSpace(tile.Description))
            {
                AutomationProperties.SetHelpText(item, tile.Description);
                ToolTipService.SetToolTip(item, tile.Description);
            }
            _gallery.Items.Add(item);
        }
        _updating = false;
        _tile = null;
        _paramsFor = null;
    }

    /// <summary>What a tile's small preview shows: the colour, the effect with its defaults, or nothing.</summary>
    private static Source TileSource(Tile tile) => tile.Id switch
    {
        ColorTile => new StaticSource([s_color]),
        OffTile => new OffSource(),
        _ => new EffectSource(tile.Id, tile.Effect!.Params.ToDictionary(p => p.Key, p => p.Default, StringComparer.Ordinal)),
    };

    private void BuildTargets(List<DeviceItem> devices)
    {
        _updating = true;
        _target.Items.Clear();
        foreach (var d in devices)
        {
            _target.Items.Add(new ComboBoxItem { Content = DeviceLabel(d), Tag = d.Id });
        }
        _target.SelectedItem = _target.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string)i.Tag == s_targetId);
        _updating = false;
        _targetGroup.Visibility = s_sync ? Visibility.Collapsed : Visibility.Visible;
    }

    private static string DeviceLabel(DeviceItem d) =>
        App.Store.Devices.Count(x => x.Kind == d.Kind && x.Zones.Count > 0) > 1 || d.Kind is DeviceKinds.Other
            ? d.Name
            : $"{NavigationModel.KindTitle(d.Kind)} ({d.Name})";

    // ------------------------------------------------------------------ device list

    private sealed class DeviceRow
    {
        public required SettingsGroupItem Container { get; init; }
        public required ToggleSwitch Power { get; init; }
        public required TextBlock Note { get; init; }
        public required TextBlock Look { get; init; }
        public required Microsoft.UI.Xaml.Shapes.Ellipse Dot { get; init; }
        public required Button Choose { get; init; }
        public required DeviceItem Device { get; init; }
    }

    private void BuildDeviceRows(List<DeviceItem> devices)
    {
        var ids = devices.Select(d => d.Id).ToList();
        if (!_rows.Keys.ToHashSet().SetEquals(ids) || _deviceList.Items.Count != ids.Count
            || !_deviceList.Items.OfType<SettingsGroupItem>().Select(i => (string)i.Tag).SequenceEqual(ids))
        {
            _deviceList.Items.Clear();
            _rows.Clear();
            foreach (var d in devices)
            {
                var row = CreateRow(d);
                _rows[d.Id] = row;
                _deviceList.Items.Add(row.Container);
            }
        }
        foreach (var d in devices)
        {
            UpdateRow(d);
        }
    }

    private DeviceRow CreateRow(DeviceItem d)
    {
        var power = new ToggleSwitch { OnContent = "", OffContent = "", MinWidth = 0, VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetName(power, $"Lights on {d.Name}");
        power.Toggled += (_, _) => OnDevicePowerToggled(d, power).SafeFireAndForget("OnDevicePowerToggled");

        var name = new HyperlinkButton
        {
            Content = new TextBlock { Text = d.Name, Style = (Style)Application.Current.Resources["LsBodyStrongTextStyle"], TextTrimming = TextTrimming.CharacterEllipsis },
            Padding = new Thickness(0),
        };
        AutomationProperties.SetName(name, $"Open {d.Name}");
        ToolTipService.SetToolTip(name, $"Open the {NavigationModel.KindNoun(d.Kind)} page");
        name.Click += (_, _) => App.Shell.OpenDevice(d, "lighting");
        var kind = new TextBlock { Text = NavigationModel.KindTitle(d.Kind), Style = (Style)Application.Current.Resources["LsCaptionTextStyle"] };
        var note = new TextBlock
        {
            Style = (Style)Application.Current.Resources["LsCaptionTextStyle"],
            TextWrapping = TextWrapping.Wrap,
            Visibility = Visibility.Collapsed,
        };
        ThemeBrushes.Bind(note, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
        var texts = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
        texts.Children.Add(name);
        texts.Children.Add(kind);
        texts.Children.Add(note);
        AutomationProperties.SetAccessibilityView(kind, AccessibilityView.Raw);

        // What the device shows right now, in words ("Rainbow Wave", "Solid colour"): a row of per-light boxes read
        // as a count of lights, not as the look.
        var look = new TextBlock
        {
            Style = (Style)Application.Current.Resources["LsCaptionTextStyle"],
            VerticalAlignment = VerticalAlignment.Center,
            TextTrimming = TextTrimming.CharacterEllipsis,
            MaxWidth = 180,
        };
        var dot = new Microsoft.UI.Xaml.Shapes.Ellipse { Width = 10, Height = 10, VerticalAlignment = VerticalAlignment.Center };
        var chipContent = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        chipContent.Children.Add(dot);
        chipContent.Children.Add(look);
        var chip = new Border { Child = chipContent, Padding = new Thickness(12, 5, 12, 6), CornerRadius = new CornerRadius(15), BorderThickness = new Thickness(1), VerticalAlignment = VerticalAlignment.Center };
        ThemeBrushes.Bind(chip, Border.BorderBrushProperty, "LsCardStrokeBrush");
        AutomationProperties.SetAccessibilityView(chip, AccessibilityView.Raw);
        var choose = new Button { Content = "Change", VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetName(choose, $"Change the look of {d.Name}");
        choose.Click += (_, _) => ChooseTarget(d.Id, focusGallery: true);

        var icon = new Border
        {
            Width = 36,
            Height = 36,
            CornerRadius = new CornerRadius(6),
            VerticalAlignment = VerticalAlignment.Center,
            Child = new FontIcon { Glyph = NavigationModel.KindGlyph(d.Kind), FontSize = 16 },
        };
        ThemeBrushes.Bind(icon, Border.BackgroundProperty, "LsInsetBrush");
        AutomationProperties.SetAccessibilityView(icon, AccessibilityView.Raw);

        // Icon, name and kind; the current look; Change (per-device mode only); the device's lights switch on the right.
        var grid = new Grid { ColumnSpacing = 16, Padding = new Thickness(16, 10, 16, 10) };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.Children.Add(icon);
        Grid.SetColumn(texts, 1);
        grid.Children.Add(texts);
        Grid.SetColumn(chip, 2);
        grid.Children.Add(chip);
        Grid.SetColumn(choose, 3);
        grid.Children.Add(choose);
        Grid.SetColumn(power, 4);
        grid.Children.Add(power);

        var container = new SettingsGroupItem { Content = grid, Tag = d.Id };
        AutomationProperties.SetName(container, d.Name);
        return new DeviceRow { Container = container, Power = power, Note = note, Look = look, Dot = dot, Choose = choose, Device = d };
    }

    private void UpdateRow(DeviceItem d)
    {
        if (!_rows.TryGetValue(d.Id, out var row))
        {
            return;
        }
        _updating = true;
        row.Power.IsOn = d.Source is not OffSource;
        _updating = false;
        row.Power.IsEnabled = d.Status == DeviceStatus.Ok;

        var notes = new List<string>();
        if (d.Status != DeviceStatus.Ok)
        {
            notes.Add(DeviceNotice.StatusWords(d.Status, d.Kind, d.Id) + (string.IsNullOrWhiteSpace(d.Hint) ? "" : $". {d.Hint}"));
        }
        if (s_notes.TryGetValue(d.Id, out var note))
        {
            notes.Add(note);
        }
        row.Note.Text = string.Join(" ", notes);
        row.Note.Visibility = notes.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

        row.Choose.Visibility = s_sync ? Visibility.Collapsed : Visibility.Visible;
        var isTarget = !s_sync && d.Id == s_targetId;
        row.Choose.Content = isTarget ? "Changing" : "Change";
        row.Choose.Style = isTarget ? (Style)Application.Current.Resources["AccentButtonStyle"] : null;

        var look = DevicePreview.Describe(d.Source, App.Store.Effects);
        row.Look.Text = look;
        var colour = LookColour(d.Source);
        row.Dot.Visibility = colour is null ? Visibility.Collapsed : Visibility.Visible;
        row.Dot.Fill = colour is { } c ? new SolidColorBrush(c) : null;
        AutomationProperties.SetName(row.Container,
            $"{d.Name}, {look}{(s_sync ? ", synced" : "")}{(notes.Count > 0 ? ". " + string.Join(" ", notes) : "")}");
    }

    /// <summary>The one colour a look shows (a solid colour or an effect's colour), for the dot beside its name; null otherwise.</summary>
    private static Color? LookColour(Source? source)
    {
        string? hex = source switch
        {
            StaticSource s when s.Colors.Count > 0 && s.Colors.Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1 => s.Colors[0],
            EffectSource e when e.Params.TryGetValue("color", out var c) && c.ValueKind == System.Text.Json.JsonValueKind.String => c.GetString(),
            _ => null,
        };
        return hex is not null && ColorUtil.TryParseHex(hex, out var r, out var g, out var b) && r + g + b > 0 ? Color.FromArgb(255, r, g, b) : null;
    }

    private async Task OnDevicePowerToggled(DeviceItem d, ToggleSwitch power)
    {
        if (_updating)
        {
            return;
        }
        var on = power.IsOn;
        try
        {
            var client = App.Connection.RequireClient();
            MutationResult r;
            if (!on)
            {
                if (d.Source is { } src and not OffSource)
                {
                    s_beforeOff[d.Id] = (src, d.Brightness);
                }
                r = await client.OffAsync(d.Id);
            }
            else if (s_beforeOff.Remove(d.Id, out var before))
            {
                r = before.Source switch
                {
                    StaticSource s when s.Colors.Count > 0 => await client.SetColorAsync(d.Id, s.Colors[0], before.Brightness),
                    EffectSource ef => await client.SetEffectAsync(d.Id, ef.EffectId,
                        ef.Params.ToDictionary(kv => kv.Key, kv => (object?)kv.Value, StringComparer.Ordinal), before.Brightness),
                    HardwareModeSource h => await client.SetModeAsync(d.Id, h.ModeName, h.Params),
                    _ => await client.SetColorAsync(d.Id, s_color, Brightness),
                };
            }
            else
            {
                r = await client.SetColorAsync(d.Id, s_color, Brightness);
            }
            RecordOutcomes(r, [d.Id]);
            App.Shell.ReportMutation(r, on ? $"{d.Name} on" : $"{d.Name} off");
            App.Shell.Announce(on ? $"{d.Name} lights on" : $"{d.Name} lights off");
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError(on ? $"Couldn't turn on {d.Name}" : $"Couldn't turn off {d.Name}", ex);
            UpdateRow(d);
        }
    }

    // ------------------------------------------------------------------ state → controls

    /// <summary>Select the tile, colour, effect settings and brightness that match what the target devices show.</summary>
    private void SyncFromState(bool force = false)
    {
        var devices = TargetDevices;
        string? tile = null;
        EffectSource? effect = null;
        var sources = devices.Select(d => d.Source).ToList();
        if (sources.Count > 0)
        {
            if (sources.All(s => s is OffSource))
            {
                tile = OffTile;
            }
            else if (sources.All(s => s is StaticSource { Colors.Count: > 0 } st && st.Colors.Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1)
                && sources.Select(s => ((StaticSource)s!).Colors[0].ToLowerInvariant()).Distinct().Count() == 1)
            {
                tile = ColorTile;
                s_color = ((StaticSource)sources[0]!).Colors[0];
            }
            else if (sources.All(s => s is EffectSource) && sources.Select(s => ((EffectSource)s!).EffectId).Distinct().Count() == 1)
            {
                effect = (EffectSource)sources[0]!;
                tile = effect.EffectId == EffectPreview.StaticId ? ColorTile : effect.EffectId;
            }
        }

        var recentlyChanged = Stopwatch.GetElapsedTime(_lastUserChange) < EchoGuard;
        if (!recentlyChanged || force)
        {
            SelectTile(tile, effect?.Params);
            var lit = devices.Where(d => d.Source is not null and not OffSource).ToList();
            if (lit.Count > 0)
            {
                _updating = true;
                _brightness.Value = Math.Round(lit.Average(d => d.Brightness) * 100);
                _updating = false;
            }
        }
        UpdateEditorRows();
        UpdateTilePreviews();
    }

    private void SelectTile(string? tileId, IReadOnlyDictionary<string, JsonElement>? currentParams)
    {
        _updating = true;
        _gallery.SelectedItem = _gallery.Items.OfType<GridViewItem>().FirstOrDefault(i => ((Tile)i.Tag).Id == tileId);
        _updating = false;
        _tile = tileId;
        // The selection is drawn here (accent outline and bold name), so it shows with the card-like tiles in every theme.
        foreach (var item in _gallery.Items.OfType<GridViewItem>())
        {
            var selected = ((Tile)item.Tag).Id == tileId;
            item.BorderBrush = ThemeBrushes.Resolve(this, selected ? "LsAccentBrush" : "LsCardStrokeBrush");
            item.BorderThickness = new Thickness(selected ? 2 : 1);
            if (item.Content is StackPanel { Children: [_, TextBlock label] })
            {
                label.Style = (Style)Application.Current.Resources[selected ? "LsBodyStrongTextStyle" : "LsBodyTextStyle"];
            }
        }
        if (TileFor(tileId)?.Effect is { } effect && _paramsFor != effect.Id)
        {
            _params.SetSpecs(effect.Params, currentParams);
            _paramsFor = effect.Id;
        }
    }

    private Tile? TileFor(string? id) => _gallery.Items.OfType<GridViewItem>().Select(i => (Tile)i.Tag).FirstOrDefault(t => t.Id == id);

    private void UpdateEditorRows()
    {
        var tile = TileFor(_tile);
        _colorRow!.Visibility = _tile == ColorTile ? Visibility.Visible : Visibility.Collapsed;
        _paramsRow!.Visibility = tile?.Effect is { Params.Count: > 0 } ? Visibility.Visible : Visibility.Collapsed;
        _offRow!.Visibility = _tile == OffTile ? Visibility.Visible : Visibility.Collapsed;
        _brightnessRow!.Visibility = _tile is null or OffTile ? Visibility.Collapsed : Visibility.Visible;
        if (tile?.Effect is { } e)
        {
            _paramsRow.Header = "Settings";
        }
        _sideTitle.Text = tile?.Name ?? "Mixed looks";
        _sideCaption.Text = tile is not null && !s_sync && Target is { } who ? $"For {who.Name} only." : "";
        _sideCaption.Visibility = _sideCaption.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;

        var modes = Target?.Modes.Where(m => !string.Equals(m, "Direct", StringComparison.OrdinalIgnoreCase)).ToList() ?? [];
        var currentModes = _modes.Items.OfType<ComboBoxItem>().Select(i => (string)i.Tag).ToList();
        if (!currentModes.SequenceEqual(modes))
        {
            _modes.Items.Clear();
            foreach (var m in modes)
            {
                _modes.Items.Add(new ComboBoxItem { Content = ParamEditor.FormatOptionLabel(m), Tag = m });
            }
        }
        if (Target?.Source is HardwareModeSource hm)
        {
            _modes.SelectedItem = _modes.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string)i.Tag == hm.ModeName);
        }
        _modesRow!.Visibility = modes.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        if (Target is { } t)
        {
            _modesRow.Description = $"Effects the {NavigationModel.KindNoun(t.Kind)} runs by itself.";
        }
        _editor.Visibility = _editor.Items.OfType<UIElement>().Any(i => i.Visibility == Visibility.Visible) ? Visibility.Visible : Visibility.Collapsed;
    }

    private void UpdateTexts()
    {
        var target = Target;
        _styleHeader.Caption = s_sync ? null : target is null ? "Choose a device below." : $"For {target.Name}.";
        _devicesHeader.Caption = null;
        foreach (var d in LightingDevices)
        {
            UpdateRow(d);
        }
    }

    private void UpdateMaster()
    {
        _updating = true;
        MasterSwitch.IsEnabled = MasterLights.IsAvailable && !_switchBusy;
        MasterSwitch.IsOn = MasterLights.IsOn;
        _updating = false;
        ToolTipService.SetToolTip(MasterSwitch, MasterLights.IsAvailable ? null : "No device with lights is connected");
    }

    // ------------------------------------------------------------------ previews

    private void UpdateAnimation()
    {
        if (_preview is null)
        {
            return;
        }
        _preview.IsAnimated = _tilePreviews.Any(t => EffectPreview.IsSourceAnimated(t.Source));
        _preview.Invalidate();
    }

    private void UpdateTilePreviews()
    {
        for (var i = 0; i < _tilePreviews.Count; i++)
        {
            if (_tilePreviews[i].Source is StaticSource)
            {
                _tilePreviews[i] = (_tilePreviews[i].Preview, new StaticSource([s_color]));
            }
        }
        _preview?.Invalidate();
    }

    private static readonly NormalizedPoint[] TileLayout = EffectPreview.BuildLinearLayout(TileLights);

    private void RenderFrame(double t)
    {
        foreach (var (preview, source) in _tilePreviews)
        {
            var frame = EffectPreview.RenderSource(source, 1f, TileLayout, t);
            preview.SetColors(frame.Select(c => Color.FromArgb(255, c.R, c.G, c.B)).ToList());
        }
    }

    // ------------------------------------------------------------------ user actions

    private void OnScopeChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_updating || ScopeChoice.SelectedIndex < 0)
        {
            return;
        }
        s_sync = ScopeChoice.SelectedIndex != 1;
        if (!s_sync && LightingDevices.All(d => d.Id != s_targetId))
        {
            s_targetId = LightingDevices.FirstOrDefault()?.Id;
        }
        _paramsFor = null;
        BuildTargets(LightingDevices);
        SyncFromState(force: true);
        UpdateTexts();
        App.Shell.Announce(s_sync
            ? "All devices. Changes go to every device."
            : $"Each device. Changes go to {Target?.Name ?? "the chosen device"} only.");
    }

    private void OnTargetChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_updating || _target.SelectedItem is not ComboBoxItem { Tag: string id })
        {
            return;
        }
        ChooseTarget(id, focusGallery: false);
    }

    private void ChooseTarget(string id, bool focusGallery)
    {
        s_targetId = id;
        _paramsFor = null;
        _updating = true;
        _target.SelectedItem = _target.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string)i.Tag == id);
        _updating = false;
        SyncFromState(force: true);
        UpdateTexts();
        if (focusGallery)
        {
            PageLayout.BringSectionIntoView("effects");
            App.Shell.Announce($"Changing the look of {Target?.Name}");
        }
    }

    private void OnTileClicked(object sender, ItemClickEventArgs e)
    {
        var item = _gallery.Items.OfType<GridViewItem>().FirstOrDefault(i => ReferenceEquals(i, e.ClickedItem) || ReferenceEquals(i.Content, e.ClickedItem));
        if (item?.Tag is Tile tile)
        {
            ChooseTileAsync(tile).SafeFireAndForget("ChooseTile");
        }
    }

    /// <summary>Selection from UI Automation (SelectionItem.Select) or the keyboard.</summary>
    private void OnTileSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_updating && e.AddedItems.FirstOrDefault() is GridViewItem { Tag: Tile tile } && tile.Id != _tile)
        {
            ChooseTileAsync(tile).SafeFireAndForget("ChooseTile");
        }
    }

    private async Task ChooseTileAsync(Tile tile)
    {
        if (Selector is not { } selector)
        {
            return;
        }
        _lastUserChange = Stopwatch.GetTimestamp();
        _paramsFor = null;
        SelectTile(tile.Id, null);
        UpdateEditorRows();
        _throttle.CancelPending();
        var brightness = Brightness <= 0 ? 1f : Brightness;
        try
        {
            var client = App.Connection.RequireClient();
            var r = tile.Id switch
            {
                ColorTile => await client.SetColorAsync(selector, s_color, brightness),
                OffTile => await client.OffAsync(selector),
                _ => await client.SetEffectAsync(selector, tile.Id, _params.GetValues(), brightness),
            };
            RecordOutcomes(r, TargetDevices.Select(d => d.Id));
            App.Shell.ReportMutation(r, tile.Name);
            App.Shell.Announce(s_sync ? $"{tile.Name} on all devices" : $"{tile.Name} on {Target?.Name}");
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError($"Couldn't use {tile.Name}", ex);
        }
    }

    private void OnColorPicked(string hex)
    {
        s_color = hex;
        UpdateTilePreviews();
        if (_tile != ColorTile)
        {
            if (TileFor(ColorTile) is { } t)
            {
                ChooseTileAsync(t).SafeFireAndForget("ChooseTile");
            }
            return;
        }
        PostCurrent("Colour");
    }

    private void OnBrightnessChanged(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        if (!_updating)
        {
            PostCurrent("Brightness");
        }
    }

    private void OnParamsChanged()
    {
        if (!_updating && TileFor(_tile)?.Effect is not null)
        {
            PostCurrent("Effect settings");
        }
    }

    /// <summary>Re-apply the current tile with the current colour, settings and brightness (throttled).</summary>
    private void PostCurrent(string action)
    {
        if (Selector is not { } selector || _tile is null or OffTile)
        {
            return;
        }
        _lastUserChange = Stopwatch.GetTimestamp();
        var tile = _tile;
        var hex = s_color;
        var brightness = Brightness;
        var parameters = tile == ColorTile ? null : _params.GetValues();
        var targets = TargetDevices.Select(d => d.Id).ToList();
        _throttle.Post(async ct =>
        {
            var client = App.Connection.RequireClient();
            var r = tile == ColorTile
                ? await client.SetColorAsync(selector, hex, brightness, wait: false, ct: ct)
                : await client.SetEffectAsync(selector, tile, parameters, brightness, wait: false, ct: ct);
            DispatcherQueue.TryEnqueue(() => RecordOutcomes(r, targets));
            App.Shell.ReportMutation(r, action);
        });
    }

    private async Task ApplyModeAsync()
    {
        if (Target is not { } target || _modes.SelectedItem is not ComboBoxItem { Tag: string mode })
        {
            return;
        }
        _throttle.CancelPending();
        _lastUserChange = Stopwatch.GetTimestamp();
        try
        {
            var r = await App.Connection.RequireClient().SetModeAsync(target.Id, mode);
            RecordOutcomes(r, [target.Id]);
            App.Shell.ReportMutation(r, ParamEditor.FormatOptionLabel(mode));
            SelectTile(null, null);
            UpdateEditorRows();
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError("Couldn't start the built-in effect", ex);
        }
    }

    /// <summary>Remember per-device notes from a change: skipped devices keep their look, failed ones did not change.</summary>
    private void RecordOutcomes(MutationResult result, IEnumerable<string> targets)
    {
        foreach (var id in targets)
        {
            s_notes.Remove(id);
        }
        foreach (var o in result.Devices)
        {
            switch (o.Outcome)
            {
                case Outcome.Skipped:
                    // The daemon's message names the device by id; the row already says which device it is.
                    s_notes[o.Id] = o.Code == ErrorCodes.Unsupported
                        ? "Keeps its current look: it can only show its own built-in effects."
                        : "Keeps its current look: it can't show this style.";
                    break;
                case Outcome.Failed:
                    s_notes[o.Id] = $"Didn't change: {o.Message ?? "it did not respond"}.";
                    break;
                default:
                    s_notes.Remove(o.Id);
                    break;
            }
        }
        foreach (var d in LightingDevices)
        {
            UpdateRow(d);
        }
    }

    private async void OnMasterToggled(object sender, RoutedEventArgs e)
    {
        if (_updating || _switchBusy)
        {
            return;
        }
        _switchBusy = true;
        MasterSwitch.IsEnabled = false;
        var on = MasterSwitch.IsOn;
        try
        {
            await MasterLights.SetAllAsync(on);
        }
        finally
        {
            _switchBusy = false;
            UpdateMaster();
        }
        App.Shell.Announce(on ? "Lights on" : "Lights off");
    }

    private void OnThrottleError(Exception ex)
    {
        if (ex is OrlumException le)
        {
            DispatcherQueue.TryEnqueue(() => App.Shell.ShowError("Couldn't change the lights", le));
        }
    }

    // ------------------------------------------------------------------ helpers

    private float Brightness => (float)Math.Clamp(_brightness.Value / 100.0, 0, 1);

    private static readonly (string Name, string Hex)[] QuickColours =
    [
        ("Warm white", "#fff1dc"),
        ("Orange", "#ff7a00"),
        ("Red", "#ff0000"),
        ("Pink", "#ff3fa4"),
        ("Purple", "#8a2be2"),
        ("Blue", "#1f5bff"),
        ("Teal", "#00c2c7"),
        ("Green", "#00d04a"),
    ];

    private static Color Parse(string hex) =>
        ColorUtil.TryParseHex(hex, out var r, out var g, out var b) ? Color.FromArgb(255, r, g, b) : Microsoft.UI.Colors.White;


    private sealed partial class PercentFormatter : Microsoft.UI.Xaml.Data.IValueConverter
    {
        public object Convert(object value, Type targetType, object parameter, string language) => $"{value:0}%";

        public object ConvertBack(object value, Type targetType, object parameter, string language) => throw new NotSupportedException();
    }
}
