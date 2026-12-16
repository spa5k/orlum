// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Diagnostics;
using System.Globalization;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;

namespace Orlum.App.Views;

/// <summary>
/// The Mouse page layout (design sample "Mouse B+C"): the picture in the middle with its callouts; under it, the part
/// chosen on the picture (a button's actions as tiles, or the pointer speed) and the other settings, beside a panel
/// with the battery, the mouse's lights (switch, quick colours, brightness) and what the mouse is. Buttons can also be
/// chosen from a list, so every button is reachable without the picture. The full lighting section stays at the end
/// of the page ("More lighting options").
/// </summary>
public sealed partial class DevicePage
{
    private const double MouseSideWidth = 300;
    private const double MouseSideBySideWidth = 760;
    private static readonly TimeSpan EchoGuard = TimeSpan.FromMilliseconds(600);

    internal static readonly (string Name, string Hex)[] MouseColours =
    [
        ("Warm white", "#fff1dc"),
        ("Red", "#ff0000"),
        ("Orange", "#ff7a00"),
        ("Green", "#00d04a"),
        ("Blue", "#1f5bff"),
        ("Purple", "#8a2be2"),
    ];

    private bool IsMouse => _kind == DeviceKinds.Mouse;

    // Built per page build (BuildMouse); cleared by DisposeMouse.
    private string? _part;
    private SectionBindings _partBindings = new();
    private TextBlock? _partTitle;
    private TextBlock? _partCaption;
    private ComboBox? _partPicker;
    private ContentControl? _partBody;
    private bool _partPickerUpdating;
    private LatestWinsThrottle<Func<CancellationToken, Task>>? _sideThrottle;
    private ToggleSwitch? _sideLights;
    private TextBlock? _sideLook;
    private Slider? _sideBrightness;
    private TextBlock? _sideBrightnessText;
    private StackPanel? _sideSwatches;
    private bool _sideUpdating;
    private long _lastSideBrightness;

    internal static Style S(string key) => (Style)Application.Current.Resources[key];

    private void DisposeMouse()
    {
        DisposeKeyboard();
        DisposeHeadset();
        DisposeStrip();
        DisposeGpu();
        _partBindings.Dispose();
        _partBindings = new SectionBindings();
        _sideThrottle?.Dispose();
        _sideThrottle = null;
        _sideLights = null;
        _sideLook = null;
        _sideBrightness = null;
        _sideBrightnessText = null;
        _sideSwatches = null;
        _partTitle = null;
        _partCaption = null;
        _partPicker = null;
        _partBody = null;
    }

    /// <summary>The mouse, drawn-keyboard and headset layouts put the status in the header and the name in the subtitle.</summary>
    private bool UsesHeaderChrome => _device is not null && (IsMouse || _keyboard is not null || _headsetBuilt || _gpuBuilt || _stripView is not null);

    /// <summary>Header and hero: name in the subtitle, status in the header, a hint under the mouse picture.</summary>
    private void ApplyDeviceChrome()
    {
        var header = UsesHeaderChrome;
        var keyboard = _keyboard is not null || _stripView is not null; // drawn instead of the catalog picture
        DeviceName.Visibility = header ? Visibility.Collapsed : Visibility.Visible;
        Pills.Visibility = header ? Visibility.Collapsed : Visibility.Visible;
        HeaderPills.Visibility = header ? Visibility.Visible : Visibility.Collapsed;
        ArtHint.Visibility = IsMouse && _device is not null && Art.ShowCallouts && MouseParts().Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        Art.Visibility = keyboard ? Visibility.Collapsed : Visibility.Visible;
        HeroRow.Visibility = keyboard ? Visibility.Collapsed : Visibility.Visible;
        KeyboardHost.Visibility = keyboard ? Visibility.Visible : Visibility.Collapsed;
        if (!keyboard)
        {
            KeyboardHost.Content = null;
        }
        Art.ArtHeight = _gpuBuilt ? 200 : _headsetBuilt ? 230 : 300;
        ApplyHeroLayout();
    }

    // ------------------------------------------------------------------ layout

    private void BuildMouse(DevicePagePlan plan)
    {
        DisposeMouse();
        var device = _device!;
        var left = new StackPanel();
        var lightingAtEnd = (BuiltSection?)null;

        var parts = MouseParts();
        if (parts.Count > 0)
        {
            var card = BuildPartCard(parts);
            left.Children.Add(card);
            PageLayout.RegisterSection("buttons", "Buttons", card);
        }
        foreach (var section in plan.Sections)
        {
            switch (section.Kind)
            {
                case DeviceSectionKind.Buttons or DeviceSectionKind.Battery:
                    continue; // the part card and the side panel show these
                case DeviceSectionKind.Lighting:
                    _lighting = new LightingSection(device, Art.ZoneNames);
                    lightingAtEnd = new BuiltSection("lighting", "Lighting", _lighting.Element);
                    continue;
            }
            foreach (var built in PropertySections.Build(section, device.Id, _kind, _sectionBindings))
            {
                left.Children.Add(built.Element);
                PageLayout.RegisterSection(built.Key, built.Title, built.Element);
            }
        }
        if (lightingAtEnd is not null)
        {
            left.Children.Add(lightingAtEnd.Element);
            PageLayout.RegisterSection(lightingAtEnd.Key, lightingAtEnd.Title, lightingAtEnd.Element);
        }

        var side = BuildDeviceSide(device, () => PageLayout.BringSectionIntoView("lighting"));
        Sections.Children.Add(SideBySide(left, side));

        SelectPart(_part is not null && parts.Any(p => p.Binds == _part) ? _part : parts.FirstOrDefault().Binds);
        UpdateSidePanel();
    }

    /// <summary>Main column and side panel side by side on wide windows; stacked (main first) on narrow ones.</summary>
    internal static Grid SideBySide(FrameworkElement left, FrameworkElement side)
    {
        var layout = new Grid { ColumnSpacing = 20, Margin = new Thickness(0, 16, 0, 0) };
        layout.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        layout.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(MouseSideWidth) });
        layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        layout.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        left.VerticalAlignment = VerticalAlignment.Top;
        side.VerticalAlignment = VerticalAlignment.Top;
        layout.Children.Add(left);
        layout.Children.Add(side);
        // Side by side on wide windows; on one column the chosen part stays right under the picture.
        void Arrange(double width)
        {
            var wide = width >= MouseSideBySideWidth;
            layout.ColumnDefinitions[1].Width = wide ? new GridLength(MouseSideWidth) : new GridLength(0);
            layout.ColumnSpacing = wide ? 20 : 0;
            Grid.SetColumn(side, wide ? 1 : 0);
            Grid.SetRow(left, 0);
            Grid.SetRow(side, wide ? 0 : 1);
            side.Margin = wide ? new Thickness(0) : new Thickness(0, 16, 0, 0);
        }
        layout.SizeChanged += (_, e) => Arrange(e.NewSize.Width);
        Arrange(1000);
        return layout;
    }

    private const string SideGridCallout = "side-grid";
    private const int FirstSideButton = 4;

    /// <summary>Buttons the mouse reports (<c>buttons.&lt;n&gt;.action</c>).</summary>
    private int MouseButtonCount() =>
        _device is null || !App.Capabilities.HasProperties ? 0
            : App.Properties.GetSpecs(_device.Id).Count(p => PropertyIds.IsButtonAction(p.Id));

    /// <summary>
    /// Art for the type of mouse, from the buttons it reports: up to 3 is a basic mouse, 9 or more an MMO mouse with
    /// a side grid, anything between (or a mouse that doesn't say) a gaming mouse with thumb buttons. A mouse with its
    /// own picture in the catalog keeps it.
    /// </summary>
    private string? MouseShape() => MouseButtonCount() switch
    {
        0 => "shapes/mouse-gaming",
        <= 3 => "shapes/mouse-basic",
        >= 9 => "shapes/mouse-mmo",
        _ => "shapes/mouse-gaming",
    };

    /// <summary>True when the picture has one label for the whole side grid (an MMO mouse).</summary>
    private bool HasSideGrid => Art.Device?.Callouts.Any(c => c.Id == SideGridCallout) == true;

    private static int ButtonNumber(string binds) =>
        binds.StartsWith("buttons.", StringComparison.Ordinal) && int.TryParse(binds["buttons.".Length..], NumberStyles.Integer, CultureInfo.InvariantCulture, out var n) ? n : 0;

    /// <summary>The side grid's label says how many buttons it has, not what the first one does.</summary>
    private void MouseCalloutValues(Dictionary<string, string?> values)
    {
        if (Art.Device?.Callouts.FirstOrDefault(c => c.Id == SideGridCallout) is { Binds: { } binds } && values.ContainsKey(binds))
        {
            var side = MouseParts().Count(p => ButtonNumber(p.Binds) >= FirstSideButton);
            values[binds] = side == 1 ? "1 button" : $"{side} buttons";
        }
    }

    /// <summary>Parts that can be chosen: every button action, then the pointer speed.</summary>
    private List<(string Binds, string Title, PropertyEntry Entry)> MouseParts()
    {
        var result = new List<(string, string, PropertyEntry)>();
        if (_device is null || !App.Capabilities.HasProperties)
        {
            return result;
        }
        foreach (var e in App.Properties.GetDeviceEntries(_device.Id).Where(e => PropertyIds.IsButtonAction(e.Id) && e.Spec.IsWritable).OrderBy(e => e.Id, StringComparer.Ordinal))
        {
            var binds = e.Id[..e.Id.LastIndexOf('.')];
            result.Add((binds, PartTitle(binds, e), e));
        }
        if (App.Properties.GetEntry(_device.Id, PropertyIds.PointerDpi) is { Spec.IsWritable: true } dpi)
        {
            result.Add((PropertyIds.PointerDpi, PartTitle(PropertyIds.PointerDpi, dpi), dpi));
        }
        return result;
    }

    /// <summary>The picture's name for a part ("Forward button"), else the device's label ("Side button 3").</summary>
    private string PartTitle(string binds, PropertyEntry entry) =>
        Art.Device?.Callouts.FirstOrDefault(c => c.Binds == binds && c.Id != SideGridCallout)?.Label is { Length: > 0 } label
            ? label.Replace(" (DPI)", "", StringComparison.Ordinal)
            : PropertySections.Describe(entry.Spec, _kind).Title;

    private Border BuildPartCard(List<(string Binds, string Title, PropertyEntry Entry)> parts)
    {
        var label = new TextBlock { Text = "CHOSEN ON THE PICTURE", Style = S("LsSmallTextStyle"), FontWeight = Microsoft.UI.Text.FontWeights.SemiBold };
        ThemeBrushes.Bind(label, TextBlock.ForegroundProperty, "LsTextTertiaryBrush");
        AutomationProperties.SetAccessibilityView(label, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
        _partTitle = new TextBlock { FontSize = 18, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, Margin = new Thickness(0, 2, 0, 0) };
        AutomationProperties.SetHeadingLevel(_partTitle, Microsoft.UI.Xaml.Automation.Peers.AutomationHeadingLevel.Level2);
        _partCaption = new TextBlock { Style = S("LsCaptionTextStyle"), TextWrapping = TextWrapping.Wrap };
        ThemeBrushes.Bind(_partCaption, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
        _partPicker = new ComboBox { MinWidth = 180, VerticalAlignment = VerticalAlignment.Top };
        AutomationProperties.SetName(_partPicker, "Part of the mouse");
        ToolTipService.SetToolTip(_partPicker, "Choose a part of the mouse");
        foreach (var p in parts)
        {
            _partPicker.Items.Add(new ComboBoxItem { Content = p.Title, Tag = p.Binds });
        }
        _partPicker.SelectionChanged += (_, _) =>
        {
            if (!_partPickerUpdating && _partPicker.SelectedItem is ComboBoxItem { Tag: string binds })
            {
                SelectPart(binds);
            }
        };
        var texts = new StackPanel();
        texts.Children.Add(label);
        texts.Children.Add(_partTitle);
        texts.Children.Add(_partCaption);
        var head = new Grid { ColumnSpacing = 12 };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.Children.Add(texts);
        Grid.SetColumn(_partPicker, 1);
        head.Children.Add(_partPicker);
        _partBody = new ContentControl { HorizontalContentAlignment = HorizontalAlignment.Stretch, HorizontalAlignment = HorizontalAlignment.Stretch, Margin = new Thickness(0, 14, 0, 0), IsTabStop = false };
        var panel = new StackPanel();
        panel.Children.Add(head);
        panel.Children.Add(_partBody);
        var card = Surface(panel, new Thickness(20, 18, 20, 20));
        AutomationProperties.SetName(card, "Buttons");
        return card;
    }

    /// <summary>Show a part's settings under the picture and mark it on the picture.</summary>
    private void SelectPart(string? binds)
    {
        if (_device is null || _partBody is null || _partTitle is null || _partCaption is null || _partPicker is null)
        {
            return;
        }
        var part = MouseParts().FirstOrDefault(p => p.Binds == binds);
        if (part.Entry is null)
        {
            return;
        }
        _part = part.Binds;
        _partBindings.Dispose();
        _partBindings = new SectionBindings();

        _partPickerUpdating = true;
        _partPicker.SelectedItem = _partPicker.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string?)i.Tag == part.Binds);
        _partPickerUpdating = false;
        var inGrid = HasSideGrid && ButtonNumber(part.Binds) >= FirstSideButton;
        Art.SelectedItemId = inGrid ? SideGridCallout : Art.Device?.Callouts.FirstOrDefault(c => c.Binds == part.Binds)?.Id;

        var spec = part.Entry.Spec;
        _partTitle.Text = part.Title;
        var saved = spec.Persistence == PropertyPersistence.Device ? "Saved on the mouse, so it works on any PC." : null;
        if (spec.Type == PropertyType.Enum && spec.Options.Count > 0)
        {
            _partCaption.Text = string.Join(" ", new[] { "What it does when you press it.", saved }.Where(s => s is not null));
            var tiles = ActionTiles(part.Entry, part.Title);
            if (inGrid)
            {
                var both = new StackPanel { Spacing = 14 };
                both.Children.Add(SideKeypad(part.Binds));
                both.Children.Add(tiles);
                _partBody.Content = both;
            }
            else
            {
                _partBody.Content = tiles;
            }
        }
        else
        {
            _partCaption.Text = string.Join(" ", new[] { "How far the pointer moves when you move the mouse.", saved }.Where(s => s is not null));
            var row = PropertySections.Row(part.Entry, _kind, _partBindings);
            row.Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent);
            row.Padding = new Thickness(0);
            _partBody.Content = row;
        }
    }

    /// <summary>A button's actions as tiles: the one in use is checked; choosing another one sends it.</summary>
    private FrameworkElement ActionTiles(PropertyEntry entry, string title)
    {
        var options = entry.Spec.Options;
        var grid = new Grid { ColumnSpacing = 8, RowSpacing = 8 };
        AutomationProperties.SetName(grid, $"What the {title.ToLowerInvariant()} does");
        var tiles = new List<ToggleButton>();
        foreach (var o in options)
        {
            var name = new TextBlock { Text = o.Label, Style = S("LsBodyStrongTextStyle"), TextTrimming = TextTrimming.CharacterEllipsis };
            var desc = new TextBlock { Text = ActionHint(o.Value), Style = S("LsCaptionTextStyle"), TextTrimming = TextTrimming.CharacterEllipsis, Opacity = 0.8 };
            var content = new StackPanel { Spacing = 1 };
            content.Children.Add(name);
            content.Children.Add(desc);
            var tile = new ToggleButton
            {
                Content = content,
                Tag = o.Value,
                HorizontalAlignment = HorizontalAlignment.Stretch,
                HorizontalContentAlignment = HorizontalAlignment.Left,
                Padding = new Thickness(12, 8, 12, 9),
                MinHeight = 54,
            };
            AutomationProperties.SetName(tile, o.Label);
            AutomationProperties.SetHelpText(tile, ActionHint(o.Value));
            tile.Click += (_, _) =>
            {
                if (entry.EnumValue == o.Value)
                {
                    tile.IsChecked = true; // choosing the action in use keeps it
                    return;
                }
                App.Properties.SetProperty(entry.DeviceId, entry.Id, o.Value);
                App.Shell.Announce($"{title}: {o.Label}");
            };
            tiles.Add(tile);
            grid.Children.Add(tile);
        }
        _partBindings.Track(entry, () =>
        {
            foreach (var t in tiles)
            {
                t.IsChecked = (string?)t.Tag == entry.EnumValue;
            }
        });

        var columns = 0;
        void Lay(double width)
        {
            var n = width >= 620 ? 4 : width >= 380 ? 3 : 2;
            if (n == columns)
            {
                return;
            }
            columns = n;
            grid.ColumnDefinitions.Clear();
            grid.RowDefinitions.Clear();
            for (var c = 0; c < n; c++)
            {
                grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            }
            for (var r = 0; r < (tiles.Count + n - 1) / n; r++)
            {
                grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            }
            for (var i = 0; i < tiles.Count; i++)
            {
                Grid.SetColumn(tiles[i], i % n);
                Grid.SetRow(tiles[i], i / n);
            }
        }
        grid.SizeChanged += (_, e) => Lay(e.NewSize.Width);
        Lay(700);
        return grid;
    }

    /// <summary>
    /// The side grid as numbered keys laid out like the picture (4 along the side, 3 rows): choose one to change it.
    /// </summary>
    private FrameworkElement SideKeypad(string selectedBinds)
    {
        var side = MouseParts().Where(p => ButtonNumber(p.Binds) >= FirstSideButton).OrderBy(p => ButtonNumber(p.Binds)).ToList();
        const int columns = 4;
        var grid = new Grid { ColumnSpacing = 6, RowSpacing = 6, HorizontalAlignment = HorizontalAlignment.Left };
        for (var c = 0; c < columns; c++)
        {
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(44) });
        }
        for (var r = 0; r < (side.Count + columns - 1) / columns; r++)
        {
            grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        }
        for (var i = 0; i < side.Count; i++)
        {
            var p = side[i];
            var key = new ToggleButton
            {
                Content = (i + 1).ToString(CultureInfo.CurrentCulture),
                IsChecked = p.Binds == selectedBinds,
                HorizontalAlignment = HorizontalAlignment.Stretch,
                Height = 36,
            };
            AutomationProperties.SetName(key, p.Title);
            AutomationProperties.SetHelpText(key, p.Entry.HasValue ? p.Entry.DisplayValue : "");
            ToolTipService.SetToolTip(key, $"{p.Title}: {(p.Entry.HasValue ? p.Entry.DisplayValue : "")}");
            var binds = p.Binds;
            key.Click += (_, _) => SelectPart(binds);
            Grid.SetColumn(key, i % columns);
            Grid.SetRow(key, i / columns);
            grid.Children.Add(key);
        }
        var label = new TextBlock { Text = "Side buttons", Style = S("LsCaptionTextStyle"), Margin = new Thickness(0, 0, 0, 6) };
        ThemeBrushes.Bind(label, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
        var panel = new StackPanel();
        panel.Children.Add(label);
        panel.Children.Add(grid);
        AutomationProperties.SetName(panel, "Side buttons");
        return panel;
    }

    private static string ActionHint(string value) => value switch
    {
        "click" => "The main click",
        "right_click" => "Opens menus",
        "middle_click" => "Like pressing the wheel",
        "back" => "Go back a page",
        "forward" => "Go forward a page",
        "dpi_cycle" => "Next pointer speed",
        "none" => "Does nothing",
        _ => "",
    };

    // ------------------------------------------------------------------ side panel

    /// <summary>
    /// Battery, lights (switch, quick colours, brightness, more options) and what the device is. Without the battery
    /// when the page already shows it beside the picture.
    /// </summary>
    private Border BuildDeviceSide(DeviceItem device, Action? moreLighting, bool battery = true)
    {
        var noun = NavigationModel.KindNoun(_kind);
        var Noun = char.ToUpperInvariant(noun[0]) + noun[1..];
        var panel = new StackPanel();
        var blocks = new List<FrameworkElement>();

        if (battery && App.Properties.GetEntry(device.Id, PropertyIds.BatteryLevel) is { } level)
        {
            var charging = App.Properties.GetEntry(device.Id, PropertyIds.BatteryCharging);
            var value = new TextBlock { Style = S("LsBodyStrongTextStyle") };
            var bar = new ProgressBar { Minimum = 0, Maximum = 100, Margin = new Thickness(0, 10, 0, 0) };
            AutomationProperties.SetAccessibilityView(bar, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
            var note = new TextBlock { Style = S("LsCaptionTextStyle"), Margin = new Thickness(0, 8, 0, 0) };
            ThemeBrushes.Bind(note, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
            var block = new StackPanel();
            block.Children.Add(Heading("BATTERY", value));
            block.Children.Add(bar);
            block.Children.Add(note);
            void Update()
            {
                var pct = level.NumberValue;
                var isCharging = charging?.BoolValue == true;
                value.Text = level.Reading ?? "Unknown";
                bar.Value = pct ?? 0;
                note.Text = isCharging ? "Charging" : pct is < 15 ? "Low battery. Charge it soon." : charging is not null ? "Not charging" : "";
                note.Visibility = note.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
                AutomationProperties.SetName(block, $"Battery {value.Text}{(isCharging ? ", charging" : "")}");
            }
            _sectionBindings.Track(level, Update);
            if (charging is not null)
            {
                _sectionBindings.Track(charging, Update);
            }
            blocks.Add(block);
            PageLayout.RegisterSection("battery", "Battery", block);
        }

        if (device.Zones.Count > 0)
        {
            _sideLights = new ToggleSwitch { OnContent = "", OffContent = "", MinWidth = 0, Margin = new Thickness(0, -6, -12, -6) };
            AutomationProperties.SetName(_sideLights, $"{Noun} lights");
            _sideLights.Toggled += async (_, _) =>
            {
                if (_sideUpdating || _device is null)
                {
                    return;
                }
                _sideLights.IsEnabled = false;
                try
                {
                    await MasterLights.SetDeviceOnAsync(_device, _sideLights.IsOn);
                }
                catch (Exception ex)
                {
                    AppLog.Error("Side lights switch", ex);
                }
                finally
                {
                    _sideLights.IsEnabled = true;
                }
            };
            _sideLook = new TextBlock { Style = S("LsCaptionTextStyle"), TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 6, 0, 12) };
            ThemeBrushes.Bind(_sideLook, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
            _sideSwatches = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            foreach (var (name, hex) in MouseColours)
            {
                var dot = new Ellipse { Width = 24, Height = 24, Fill = new SolidColorBrush(Hex(hex)), StrokeThickness = 1 };
                ThemeBrushes.Bind(dot, Shape.StrokeProperty, "LsCardStrokeBrush");
                var b = new Button
                {
                    Content = dot,
                    Tag = hex,
                    Padding = new Thickness(2),
                    CornerRadius = new CornerRadius(16),
                    BorderThickness = new Thickness(2),
                    Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
                };
                AutomationProperties.SetName(b, name);
                ToolTipService.SetToolTip(b, name);
                b.Click += (_, _) => OnSideColour(hex, name);
                _sideSwatches.Children.Add(b);
            }
            _sideBrightness = new Slider { Minimum = 1, Maximum = 100, StepFrequency = 1, VerticalAlignment = VerticalAlignment.Center };
            AutomationProperties.SetName(_sideBrightness, $"{Noun} brightness");
            _sideBrightness.ValueChanged += OnSideBrightness;
            _sideBrightnessText = new TextBlock { Style = S("LsCaptionTextStyle"), VerticalAlignment = VerticalAlignment.Center, Width = 36, TextAlignment = TextAlignment.Right };
            var bLabel = new TextBlock { Text = "Brightness", Style = S("LsCaptionTextStyle"), VerticalAlignment = VerticalAlignment.Center };
            var bRow = new Grid { ColumnSpacing = 10, Margin = new Thickness(0, 10, 0, 0) };
            bRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            bRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            bRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            bRow.Children.Add(bLabel);
            Grid.SetColumn(_sideBrightness, 1);
            bRow.Children.Add(_sideBrightness);
            Grid.SetColumn(_sideBrightnessText, 2);
            bRow.Children.Add(_sideBrightnessText);
            var more = new Button { Content = "More lighting options", HorizontalAlignment = HorizontalAlignment.Stretch, Margin = new Thickness(0, 12, 0, 0) };
            more.Click += (_, _) => moreLighting?.Invoke();

            _sideThrottle = new LatestWinsThrottle<Func<CancellationToken, Task>>(TimeSpan.FromMilliseconds(50), (work, ct) => work(ct),
                ex => DispatcherQueue.TryEnqueue(() => App.Shell.ShowMessage(InfoBarSeverity.Warning, $"Couldn't change the {noun} lights", ex.Message)));

            var block = new StackPanel();
            block.Children.Add(Heading("LIGHTS", _sideLights));
            block.Children.Add(_sideLook);
            block.Children.Add(_sideSwatches);
            block.Children.Add(bRow);
            if (moreLighting is not null)
            {
                block.Children.Add(more);
            }
            AutomationProperties.SetName(block, $"{Noun} lights");
            blocks.Add(block);
        }

        var about = new StackPanel { Spacing = 2 };
        about.Children.Add(Heading("ABOUT", null));
        var lines = new List<string> { device.Name };
        var make = string.Join(" ", new[] { device.Vendor, device.Summary.Model }.Where(s => !string.IsNullOrWhiteSpace(s) && !device.Name.Contains(s!, StringComparison.OrdinalIgnoreCase)));
        if (make.Length > 0)
        {
            lines.Add(make);
        }
        if (App.Properties.GetEntry(device.Id, PropertyIds.ConnectionType) is { HasValue: true } conn)
        {
            lines.Add($"Connected by {conn.DisplayValue}");
        }
        foreach (var l in lines)
        {
            var t = new TextBlock { Text = l, Style = S("LsCaptionTextStyle"), TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true };
            ThemeBrushes.Bind(t, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
            about.Children.Add(t);
        }
        about.Children[1].SetValue(FrameworkElement.MarginProperty, new Thickness(0, 8, 0, 0));
        AutomationProperties.SetName(about, $"About this {noun}");
        blocks.Add(about);

        for (var i = 0; i < blocks.Count; i++)
        {
            if (i > 0)
            {
                var line = new Border { Height = 1, Margin = new Thickness(-20, 18, -20, 18) };
                ThemeBrushes.Bind(line, Border.BackgroundProperty, "LsDividerBrush");
                panel.Children.Add(line);
            }
            panel.Children.Add(blocks[i]);
        }
        var card = Surface(panel, new Thickness(20, 18, 20, 20));
        AutomationProperties.SetName(card, battery ? "Battery and lights" : "Lights");
        return card;
    }

    private static Windows.UI.Color Hex(string hex) =>
        ColorUtil.TryParseHex(hex, out var r, out var g, out var b) ? Windows.UI.Color.FromArgb(255, r, g, b) : Microsoft.UI.Colors.Gray;

    private static Grid Heading(string text, FrameworkElement? right)
    {
        var label = new TextBlock { Text = text, Style = S("LsSmallTextStyle"), FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center };
        ThemeBrushes.Bind(label, TextBlock.ForegroundProperty, "LsTextTertiaryBrush");
        var g = new Grid();
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        g.Children.Add(label);
        if (right is not null)
        {
            right.VerticalAlignment = VerticalAlignment.Center;
            Grid.SetColumn(right, 1);
            g.Children.Add(right);
        }
        return g;
    }

    internal static Border Surface(UIElement child, Thickness padding)
    {
        var b = new Border
        {
            Child = child,
            Padding = padding,
            BorderThickness = new Thickness(1),
            CornerRadius = (CornerRadius)Application.Current.Resources["LsCardCornerRadius"],
        };
        ThemeBrushes.Bind(b, Border.BackgroundProperty, "LsCardBrush");
        ThemeBrushes.Bind(b, Border.BorderBrushProperty, "LsCardStrokeBrush");
        return b;
    }

    /// <summary>Lights switch, words, chosen colour and brightness from the device's current look.</summary>
    private void UpdateSidePanel()
    {
        UpdateKeyboardPanel();
        UpdateStripPanel();
        if (_device is null || _sideLights is null || _sideLook is null || _sideBrightness is null || _sideSwatches is null)
        {
            return;
        }
        var lit = _device.Source is not null and not OffSource;
        _sideUpdating = true;
        _sideLights.IsOn = lit;
        _sideLights.IsEnabled = _device.Status == DeviceStatus.Ok;
        _sideUpdating = false;

        var look = DevicePreview.Describe(_device.Source, App.Store.Effects);
        var scene = App.Store.ActiveProfile is { } active && App.Store.Profiles.FirstOrDefault(p => p.Name == active) is { } p
            ? $" · from the {SceneService.DisplayName(p)} scene" : "";
        _sideLook.Text = lit ? $"{look}{scene}" : "The lights are off.";

        var current = _device.Source is StaticSource { Colors.Count: > 0 } s && s.Colors.Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1 ? s.Colors[0] : null;
        foreach (var b in _sideSwatches.Children.OfType<Button>())
        {
            var on = current is not null && string.Equals((string)b.Tag, current, StringComparison.OrdinalIgnoreCase);
            b.BorderBrush = on ? ThemeBrushes.Resolve(this, "LsTextPrimaryBrush") : new SolidColorBrush(Microsoft.UI.Colors.Transparent);
            AutomationProperties.SetItemStatus(b, on ? "In use" : "");
        }

        _sideBrightness.IsEnabled = lit;
        if (Stopwatch.GetElapsedTime(_lastSideBrightness) > EchoGuard)
        {
            _sideUpdating = true;
            _sideBrightness.Value = Math.Max(1, Math.Round(_device.Brightness * 100));
            _sideUpdating = false;
        }
        _sideBrightnessText!.Text = string.Create(CultureInfo.CurrentCulture, $"{Math.Round(_sideBrightness.Value)}%");
    }

    private void OnSideColour(string hex, string name)
    {
        if (_device is null || _sideThrottle is null)
        {
            return;
        }
        var id = _device.Id;
        var brightness = _device.Source is null or OffSource || _device.Brightness <= 0 ? 1f : _device.Brightness;
        _sideThrottle.Post(async ct =>
        {
            var r = await App.Connection.RequireClient().SetColorAsync(id, hex, brightness, wait: false, ct: ct);
            App.Shell.ReportMutation(r, "Colour");
        });
        App.Shell.Announce($"{char.ToUpperInvariant(NavigationModel.KindNoun(_kind)[0])}{NavigationModel.KindNoun(_kind)[1..]} lights {name.ToLowerInvariant()}");
    }

    private void OnSideBrightness(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (_sideBrightnessText is not null)
        {
            _sideBrightnessText.Text = string.Create(CultureInfo.CurrentCulture, $"{Math.Round(e.NewValue)}%");
        }
        if (_sideUpdating || _device is null || _sideThrottle is null)
        {
            return;
        }
        _lastSideBrightness = Stopwatch.GetTimestamp();
        var device = _device;
        var source = device.Source;
        var brightness = (float)(e.NewValue / 100);
        _sideThrottle.Post(async ct =>
        {
            var r = await MasterLights.ApplyLookAsync(App.Connection.RequireClient(), device, source, brightness);
            if (r is not null)
            {
                App.Shell.ReportMutation(r, "Brightness");
            }
        });
    }
}
