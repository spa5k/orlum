// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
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
using Windows.UI;

namespace Orlum.App.Views;

/// <summary>
/// Home (task 4.1; layout from design sample "Home A+C"):
/// <list type="bullet">
/// <item>Greeting with a one-line status (devices connected, problems).</item>
/// <item>Now showing: the lights switch for every device, the active scene (or "Your own look"), what the lights
/// show in words, its colours as solid swatches, Change look (Lighting), Save as scene, and a brightness slider for
/// every lit device.</item>
/// <item>Needs attention, only when something does: devices that are not working, low batteries, other lighting
/// apps in the way, daemon warnings.</item>
/// <item>Devices (a card each, opening the device's page, with one useful fact, its colours and its own lights
/// switch) beside Scenes (switch with one click, save the current lighting).</item>
/// </list>
/// Each fact is shown once: batteries and temperatures on their device's card, on/off on the switches.
/// Colours are shown as solid swatches and dots, never as gradients.
/// </summary>
[System.Diagnostics.CodeAnalysis.SuppressMessage("Design", "CA1001", Justification = "WinUI never disposes pages; this page releases its disposables in OnNavigatedFrom.")]
public sealed partial class HomePage : ShellPage
{
    private const double SideBySideWidth = 820;
    private const double LowBattery = 15;
    private static readonly TimeSpan BrightnessThrottle = TimeSpan.FromMilliseconds(120);

    private readonly HashSet<DeviceItem> _watched = [];
    private readonly LatestWinsThrottle<float> _brightnessThrottle;
    private IReadOnlyList<string> _warnings = [];
    private IReadOnlyList<string> _conflicts = [];
    private bool _updating;
    private bool _switchBusy;

    // Now showing
    private readonly TextBlock _sceneName = new();
    private readonly TextBlock _lookText = new() { TextWrapping = TextWrapping.Wrap };
    private readonly StackPanel _palette = new() { Orientation = Orientation.Horizontal, Spacing = 8, Margin = new Thickness(0, 14, 0, 0) };
    private readonly Slider _brightness = new() { Minimum = 0, Maximum = 100, StepFrequency = 1, Width = 160, VerticalAlignment = VerticalAlignment.Center };
    private readonly TextBlock _brightnessText = new() { Width = 36, TextAlignment = TextAlignment.Right, VerticalAlignment = VerticalAlignment.Center };
    private readonly StackPanel _brightnessRow = new() { Orientation = Orientation.Horizontal, Spacing = 10, VerticalAlignment = VerticalAlignment.Center };

    // Needs attention
    private readonly StackPanel _attentionRows = new();
    private readonly TextBlock _attentionCount = new() { VerticalAlignment = VerticalAlignment.Center };

    // Layout
    private readonly Grid _top = new() { ColumnSpacing = 16, RowSpacing = 16 };
    private readonly Grid _bottom = new() { ColumnSpacing = 16, RowSpacing = 16 };
    private readonly Grid _deviceGrid = new() { ColumnSpacing = 10, RowSpacing = 10 };
    private readonly StackPanel _sceneRows = new();
    // The page already spaces its rows; the headers only add a little more.
    private readonly SectionHeader _devicesHeader = new() { Title = "Devices", Margin = new Thickness(0, 12, 0, 12) };
    private readonly SectionHeader _scenesHeader = new() { Title = "Scenes", Margin = new Thickness(0, 12, 0, 12) };
    private readonly ToggleSwitch _master = new() { OnContent = "", OffContent = "", MinWidth = 0, VerticalAlignment = VerticalAlignment.Center };
    private Button? _saveScene;
    private Border? _attention;
    private readonly TextBlock _noDevices = new()
    {
        TextWrapping = TextWrapping.Wrap,
        Text = "Orlum hasn't found any devices yet. Open Add a device to look again.",
        Visibility = Visibility.Collapsed,
    };

    private readonly Dictionary<string, DeviceCard> _cards = new(StringComparer.Ordinal);

    public HomePage()
    {
        InitializeComponent();
        _brightnessThrottle = new LatestWinsThrottle<float>(BrightnessThrottle, ApplyBrightnessAsync, _ => { });
        BuildLayout();
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        PageLayout.Title = Greeting(DateTime.Now);
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Store.Refreshed += OnStoreRefreshed;
        App.Store.PropertyChanged += OnStorePropertyChanged;
        App.Properties.ValuesChanged += OnValuesChanged;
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
        App.Properties.ValuesChanged -= OnValuesChanged;
        App.Properties.DescriptorsChanged -= OnDescriptorsChanged;
        foreach (var d in _watched)
        {
            d.PropertyChanged -= OnDeviceChanged;
        }
        _watched.Clear();
        _brightnessThrottle.Dispose();
    }

    /// <summary>"Good morning" (5–12), "Good afternoon" (12–18), else "Good evening".</summary>
    public static string Greeting(DateTime now) => now.Hour switch
    {
        >= 5 and < 12 => "Good morning",
        >= 12 and < 18 => "Good afternoon",
        _ => "Good evening",
    };

    // ------------------------------------------------------------------ layout

    private void BuildLayout()
    {
        // Row 1: Now showing | Needs attention
        _top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1.55, GridUnitType.Star) });
        _top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        _top.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        _top.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        var now = BuildNowShowing();
        var attention = _attention = BuildAttention();
        _top.Children.Add(now);
        _top.Children.Add(attention);
        Body.Children.Add(_top);

        // Row 2: Devices | Scenes
        _bottom.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1.55, GridUnitType.Star) });
        _bottom.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        _bottom.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        _bottom.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        var devices = new StackPanel();
        devices.Children.Add(_devicesHeader);
        _deviceGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        _deviceGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        devices.Children.Add(_deviceGrid);
        devices.Children.Add(_noDevices);
        var scenes = new StackPanel();
        scenes.Children.Add(_scenesHeader);
        scenes.Children.Add(Surface(_sceneRows, new Thickness(0)));
        _bottom.Children.Add(devices);
        _bottom.Children.Add(scenes);
        Body.Children.Add(_bottom);

        PageLayout.RegisterSection("now", "Now showing", now);
        PageLayout.RegisterSection("attention", "Needs attention", attention);
        PageLayout.RegisterSection("devices", "Devices", devices);
        PageLayout.RegisterSection("scenes", "Scenes", scenes);

        Body.SizeChanged += (_, e) => Arrange(e.NewSize.Width);
    }

    /// <summary>Two columns when there is room; otherwise the right-hand cards go under the left-hand ones.</summary>
    private void Arrange(double width)
    {
        var wide = width >= SideBySideWidth;
        _lastWidth = width;
        foreach (var grid in new[] { _top, _bottom })
        {
            // Without anything that needs attention, "Now showing" takes the whole row.
            var side = grid == _bottom || _attention?.Visibility == Visibility.Visible;
            grid.ColumnDefinitions[1].Width = wide && side ? new GridLength(1, GridUnitType.Star) : new GridLength(0);
            grid.ColumnSpacing = wide && side ? 16 : 0;
            grid.RowSpacing = wide || !side ? 0 : 16; // no gap for an empty second row
            var right = grid.Children[1];
            Grid.SetColumn((FrameworkElement)right, wide ? 1 : 0);
            Grid.SetRow((FrameworkElement)right, wide ? 0 : 1);
        }
        _deviceGrid.ColumnDefinitions[1].Width = width >= 560 ? new GridLength(1, GridUnitType.Star) : new GridLength(0);
        LayoutDeviceCards();
    }

    private double _lastWidth = SideBySideWidth;

    private static Border Surface(UIElement child, Thickness padding)
    {
        var b = new Border
        {
            Child = child,
            Padding = padding,
            BorderThickness = new Thickness(1),
            CornerRadius = (CornerRadius)Application.Current.Resources[Res.Layout.CardCornerRadius],
        };
        ThemeBrushes.Bind(b, Border.BackgroundProperty, Res.Brush.Card);
        ThemeBrushes.Bind(b, Border.BorderBrushProperty, Res.Brush.CardStroke);
        return b;
    }

    private static TextBlock Text(string style, string? text = null, string? brush = null)
    {
        var t = new TextBlock { Style = (Style)Application.Current.Resources[style], Text = text ?? "" };
        if (brush is not null)
        {
            ThemeBrushes.Bind(t, TextBlock.ForegroundProperty, brush);
        }
        return t;
    }

    private static Border Divider()
    {
        var d = new Border { Height = 1 };
        ThemeBrushes.Bind(d, Border.BackgroundProperty, Res.Brush.Divider);
        return d;
    }

    // ------------------------------------------------------------------ now showing

    private Border BuildNowShowing()
    {
        var label = Text(Res.TextStyle.Small, "NOW SHOWING");
        label.FontWeight = Microsoft.UI.Text.FontWeights.SemiBold;
        label.CharacterSpacing = 40;
        AutomationProperties.SetAccessibilityView(label, AccessibilityView.Raw);
        _sceneName.Style = (Style)Application.Current.Resources[Res.TextStyle.PageTitle];
        AutomationProperties.SetHeadingLevel(_sceneName, AutomationHeadingLevel.Level2);
        _lookText.Style = (Style)Application.Current.Resources[Res.TextStyle.Caption];
        AutomationProperties.SetAccessibilityView(_palette, AccessibilityView.Raw);

        var change = new Button { Content = "Change look", Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
        change.Click += (_, _) => App.Shell.NavigateTo(new NavRequest(NavKeys.Lighting));
        var save = _saveScene = new Button { Content = "Save as scene" };
        AutomationProperties.SetHelpText(save, "Save how every device looks now as a scene you can switch back to.");
        save.Click += (_, _) => App.Shell.SaveCurrentAsScene();

        var brightnessLabel = Text(Res.TextStyle.Caption, "Brightness");
        brightnessLabel.VerticalAlignment = VerticalAlignment.Center;
        AutomationProperties.SetAccessibilityView(brightnessLabel, AccessibilityView.Raw);
        _brightnessText.Style = (Style)Application.Current.Resources[Res.TextStyle.Caption];
        AutomationProperties.SetName(_brightness, "Brightness of every light");
        _brightness.ThumbToolTipValueConverter = new PercentFormatter();
        _brightness.ValueChanged += (_, e) =>
        {
            _brightnessText.Text = $"{Math.Round(e.NewValue)}%";
            if (!_updating)
            {
                _brightnessThrottle.Post((float)(e.NewValue / 100.0));
            }
        };
        _brightnessRow.Children.Add(brightnessLabel);
        _brightnessRow.Children.Add(_brightness);
        _brightnessRow.Children.Add(_brightnessText);

        var actions = new Grid { ColumnSpacing = 8, Margin = new Thickness(0, 18, 0, 0) };
        actions.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        actions.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        actions.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        actions.Children.Add(change);
        Grid.SetColumn(save, 1);
        actions.Children.Add(save);
        _brightnessRow.HorizontalAlignment = HorizontalAlignment.Right;
        Grid.SetColumn(_brightnessRow, 2);
        actions.Children.Add(_brightnessRow);

        // The one lights switch for every device, beside what they show.
        AutomationProperties.SetName(_master, "All lights");
        _master.Toggled += OnMasterToggled;
        var head = new Grid();
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        label.VerticalAlignment = VerticalAlignment.Center;
        head.Children.Add(label);
        _master.Margin = new Thickness(0, -6, -12, -6);
        Grid.SetColumn(_master, 1);
        head.Children.Add(_master);

        var panel = new StackPanel();
        panel.Children.Add(head);
        panel.Children.Add(_sceneName);
        panel.Children.Add(_lookText);
        panel.Children.Add(_palette);
        panel.Children.Add(actions);
        var card = Surface(panel, new Thickness(22, 18, 22, 20));
        AutomationProperties.SetName(card, "Now showing");
        return card;
    }

    private void UpdateNowShowing()
    {
        var lit = MasterLights.LightingDevices.ToList();
        var shown = lit.Where(d => d.Source is not null and not OffSource).ToList();
        var scene = App.Store.ActiveProfile is { } active ? App.Store.Profiles.FirstOrDefault(p => p.Name == active) : null;

        if (lit.Count == 0)
        {
            _sceneName.Text = "No lights yet";
            _lookText.Text = "Connect a device with lights, or open Add a device to look again.";
        }
        else if (shown.Count == 0)
        {
            _sceneName.Text = "Lights off";
            _lookText.Text = "";
        }
        else
        {
            _sceneName.Text = scene is not null ? SceneService.DisplayName(scene) : "Your own look";
            var looks = shown.Select(d => DevicePreview.Describe(d.Source, App.Store.Effects)).Distinct().ToList();
            var on = shown.Count == lit.Count ? $"all {lit.Count} devices" : $"{shown.Count} of {lit.Count} devices";
            var what = looks.Count == 1 ? $"{looks[0]} on {on}" : $"Different looks on {on}";
            _lookText.Text = scene is not null && DateTimeOffset.TryParse(scene.Modified, out var saved)
                ? $"{what} · scene saved {saved.LocalDateTime:d MMM}"
                : what;
        }

        _lookText.Visibility = _lookText.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        _lookText.Margin = new Thickness(0, 2, 0, 0);

        // Colours: the scene's own preview, else what the first lit device shows, as solid swatches.
        var colours = shown.SelectMany(d => LookColors.Sample(d.Source, 1f)).ToList();
        if (colours.Count == 0 && scene is not null)
        {
            colours = SceneService.PreviewColors(scene, 8).ToList();
        }
        _palette.Children.Clear();
        foreach (var c in LookColors.Distinct(colours).Take(5))
        {
            var sw = new Border { Width = 44, Height = 28, CornerRadius = new CornerRadius(6), Background = new SolidColorBrush(c), BorderThickness = new Thickness(1) };
            ThemeBrushes.Bind(sw, Border.BorderBrushProperty, Res.Brush.CardStroke);
            _palette.Children.Add(sw);
        }
        _palette.Visibility = _palette.Children.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

        _updating = true;
        _brightnessRow.Visibility = shown.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        if (_saveScene is not null)
        {
            _saveScene.Visibility = shown.Count > 0 ? Visibility.Visible : Visibility.Collapsed; // nothing to save while off
        }
        if (shown.Count > 0)
        {
            _brightness.Value = Math.Round(shown.Average(d => d.Brightness) * 100);
            _brightnessText.Text = $"{Math.Round(_brightness.Value)}%";
        }
        _updating = false;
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

    // ------------------------------------------------------------------ needs attention

    private Border BuildAttention()
    {
        var title = Text(Res.TextStyle.BodyStrong, "Needs attention");
        AutomationProperties.SetHeadingLevel(title, AutomationHeadingLevel.Level2);
        _attentionCount.Style = (Style)Application.Current.Resources[Res.TextStyle.Caption];
        var head = new Grid { Padding = new Thickness(16, 12, 16, 12) };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.Children.Add(title);
        Grid.SetColumn(_attentionCount, 1);
        head.Children.Add(_attentionCount);
        var panel = new StackPanel();
        panel.Children.Add(head);
        panel.Children.Add(_attentionRows);
        var card = Surface(panel, new Thickness(0));
        card.VerticalAlignment = VerticalAlignment.Top;
        AutomationProperties.SetName(card, "Needs attention");
        return card;
    }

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
        UpdateStatus();
    }

    private void UpdateStatus()
    {
        var devices = App.Store.Devices.ToList();
        var items = new List<(string Severity, string Title, string Detail, string Action, Action Go)>();
        // A sleeping wireless device is fine.
        foreach (var d in devices.Where(d => d.Status != DeviceStatus.Ok && !DeviceWording.IsAsleep(d.Status, d.Kind, d.Id)))
        {
            var device = d;
            items.Add((Res.Brush.Warn, $"{d.Name}: {DeviceNotice.StatusWords(d.Status, d.Kind, d.Id)}",
                string.IsNullOrWhiteSpace(d.Hint) ? "Open the device to see what to do." : d.Hint!,
                "Open", () => App.Shell.OpenDevice(device)));
        }
        if (_conflicts.Count > 0)
        {
            var names = string.Join(" and ", _conflicts.Take(2));
            items.Add((Res.Brush.Warn, _conflicts.Count == 1 ? $"{names} is running" : $"{names} are running",
                "It can change your lights behind Orlum's back.", "Fix",
                () => App.Shell.NavigateTo(new NavRequest(NavKeys.AddDevice, Section: "conflicts"))));
        }
        foreach (var d in devices.Where(d => d.Status == DeviceStatus.Ok))
        {
            if (App.Properties.GetEntry(d.Id, PropertyIds.BatteryLevel) is { HasValue: true, NumberValue: < LowBattery } level
                && App.Properties.GetEntry(d.Id, PropertyIds.BatteryCharging)?.BoolValue != true)
            {
                var device = d;
                items.Add((Res.Brush.Warn, $"{d.Name}: battery {level.DisplayValue}", "Charge it soon.", "Open", () => App.Shell.OpenDevice(device)));
            }
        }
        foreach (var w in _warnings)
        {
            items.Add((Res.Brush.Accent, "Orlum has a warning", w, "Look",
                () => App.Shell.NavigateTo(new NavRequest(NavKeys.AddDevice, Section: "troubleshooting"))));
        }

        _attentionRows.Children.Clear();
        foreach (var (severity, title, detail, action, go) in items.Take(4))
        {
            _attentionRows.Children.Add(Divider());
            var row = new Grid { ColumnSpacing = 12, Padding = new Thickness(16, 10, 16, 10) };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var dot = new Ellipse { Width = 8, Height = 8, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 7, 0, 0) };
            ThemeBrushes.Bind(dot, Shape.FillProperty, severity);
            var texts = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
            texts.Children.Add(Text(Res.TextStyle.BodyStrong, title));
            texts.Children.Add(Text(Res.TextStyle.Caption, detail));
            var button = new Button { Content = action, VerticalAlignment = VerticalAlignment.Center };
            AutomationProperties.SetName(button, $"{action}: {title}");
            button.Click += (_, _) => go();
            row.Children.Add(dot);
            Grid.SetColumn(texts, 1);
            row.Children.Add(texts);
            Grid.SetColumn(button, 2);
            row.Children.Add(button);
            _attentionRows.Children.Add(row);
        }
        _attentionCount.Text = items.Count > 0 ? items.Count.ToString(System.Globalization.CultureInfo.CurrentCulture) : "";
        if (_attention is not null && (_attention.Visibility == Visibility.Visible) != (items.Count > 0))
        {
            _attention.Visibility = items.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
            Arrange(_lastWidth);
        }

        var connected = devices.Count(d => d.Status == DeviceStatus.Ok);
        var count = connected == 1 ? "1 device connected" : $"{connected} devices connected";
        PageLayout.Subtitle = items.Count == 0
            ? $"{count} · everything is working"
            : $"{count} · {(items.Count == 1 ? "1 thing needs" : $"{items.Count} things need")} attention";
        UpdateSwitch();
    }



    // ------------------------------------------------------------------ devices

    private sealed class DeviceCard
    {
        public required Grid Root { get; init; }
        public required Button Open { get; init; }
        public required TextBlock Detail { get; init; }
        public required StackPanel Dots { get; init; }
        public required ToggleSwitch Power { get; init; }
        public required DeviceItem Device { get; init; }
    }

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
        foreach (var id in _cards.Keys.Where(id => devices.All(d => d.Id != id)).ToList())
        {
            _cards.Remove(id);
        }
        foreach (var d in devices.Where(d => !_cards.ContainsKey(d.Id)))
        {
            _cards[d.Id] = CreateCard(d);
        }
        LayoutDeviceCards();
        foreach (var d in devices)
        {
            UpdateCard(d);
        }
        _noDevices.Visibility = devices.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    private void LayoutDeviceCards()
    {
        var cards = App.Store.Devices.Select(d => _cards.GetValueOrDefault(d.Id)).OfType<DeviceCard>().ToList();
        var columns = _deviceGrid.ColumnDefinitions[1].Width.Value > 0 ? 2 : 1;
        _deviceGrid.Children.Clear();
        _deviceGrid.RowDefinitions.Clear();
        for (var i = 0; i < cards.Count; i++)
        {
            if (i % columns == 0)
            {
                _deviceGrid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            }
            Grid.SetRow(cards[i].Root, i / columns);
            Grid.SetColumn(cards[i].Root, i % columns);
            _deviceGrid.Children.Add(cards[i].Root);
        }
    }

    private DeviceCard CreateCard(DeviceItem d)
    {
        var icon = new Border
        {
            Width = 36,
            Height = 36,
            CornerRadius = new CornerRadius(7),
            Child = new FontIcon { Glyph = NavigationModel.KindGlyph(d.Kind), FontSize = 16 },
        };
        ThemeBrushes.Bind(icon, Border.BackgroundProperty, Res.Brush.Inset);
        var name = Text(Res.TextStyle.BodyStrong, d.Kind == DeviceKinds.System ? "This PC" : NavigationModel.KindTitle(d.Kind));
        name.TextTrimming = TextTrimming.CharacterEllipsis;
        name.TextWrapping = TextWrapping.NoWrap;
        var detail = Text(Res.TextStyle.Caption);
        detail.TextTrimming = TextTrimming.CharacterEllipsis;
        detail.TextWrapping = TextWrapping.NoWrap;
        var texts = new StackPanel { Spacing = 1, VerticalAlignment = VerticalAlignment.Center };
        texts.Children.Add(name);
        texts.Children.Add(detail);
        var dots = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetAccessibilityView(dots, AccessibilityView.Raw);

        var content = new Grid { ColumnSpacing = 12 };
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        content.Children.Add(icon);
        Grid.SetColumn(texts, 1);
        content.Children.Add(texts);
        Grid.SetColumn(dots, 2);
        content.Children.Add(dots);

        // The card is one button (opens the device); its lights switch sits beside the content, not inside the button.
        var open = new Button
        {
            Content = content,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            Padding = new Thickness(14, 12, 72, 12),
            BorderThickness = new Thickness(1),
            CornerRadius = (CornerRadius)Application.Current.Resources[Res.Layout.CardCornerRadius],
        };
        ThemeBrushes.Bind(open, Control.BackgroundProperty, Res.Brush.Card);
        ThemeBrushes.Bind(open, Control.BorderBrushProperty, Res.Brush.CardStroke);
        open.Click += (_, _) => App.Shell.OpenDevice(d);

        var power = new ToggleSwitch
        {
            OnContent = "",
            OffContent = "",
            MinWidth = 0,
            Width = 44,
            HorizontalAlignment = HorizontalAlignment.Right,
            VerticalAlignment = VerticalAlignment.Center,
            Margin = new Thickness(0, 0, 14, 0),
            Visibility = d.Zones.Count > 0 ? Visibility.Visible : Visibility.Collapsed,
        };
        AutomationProperties.SetName(power, $"Lights on {d.Name}");
        power.Toggled += async (_, _) =>
        {
            if (_updating)
            {
                return;
            }
            power.IsEnabled = false;
            try
            {
                await MasterLights.SetDeviceOnAsync(d, power.IsOn);
            }
            catch (Exception ex)
            {
                AppLog.Error("Device power switch", ex);
            }
            finally
            {
                power.IsEnabled = d.Status == DeviceStatus.Ok;
            }
        };
        if (d.Zones.Count == 0)
        {
            open.Padding = new Thickness(14, 12, 14, 12);
        }

        var root = new Grid();
        root.Children.Add(open);
        root.Children.Add(power);
        return new DeviceCard { Root = root, Open = open, Detail = detail, Dots = dots, Power = power, Device = d };
    }

    /// <summary>The device's own temperature ("36 °C"): the graphics card's or, for this PC, the processor's.</summary>
    private static string? Temperature(DeviceItem d)
    {
        foreach (var id in new[] { "temp.gpu", "temp.cpu" })
        {
            if (App.Properties.GetEntry(d.Id, id) is { HasValue: true, NumberValue: { } v })
            {
                return string.Create(System.Globalization.CultureInfo.CurrentCulture, $"{v:0} °C");
            }
        }
        return null;
    }

    private void UpdateCard(DeviceItem d)
    {
        if (!_cards.TryGetValue(d.Id, out var card))
        {
            return;
        }
        string detail;
        if (d.Status != DeviceStatus.Ok)
        {
            detail = DeviceNotice.StatusWords(d.Status, d.Kind, d.Id);
        }
        else if (App.Properties.GetEntry(d.Id, PropertyIds.ConnectionLink)?.EnumValue == DeviceWording.LinkDown)
        {
            detail = DeviceWording.OffWords(d.Kind);
        }
        else if (App.Properties.GetEntry(d.Id, PropertyIds.BatteryLevel) is { Reading: { } reading })
        {
            detail = $"Battery {reading}";
        }
        else if (Temperature(d) is { } temp)
        {
            detail = temp;
        }
        else if (d.Zones.Count > 0)
        {
            // The switch already says the lights are off.
            detail = d.Source is OffSource ? "" : DevicePreview.Describe(d.Source, App.Store.Effects);
        }
        else
        {
            // The model when it says more than the card's title ("NVIDIA GeForce RTX 5070 Ti", not "This PC (MS-7E59)").
            var title = d.Kind == DeviceKinds.System ? "This PC" : NavigationModel.KindTitle(d.Kind);
            detail = d.Name.Contains(title, StringComparison.OrdinalIgnoreCase) ? "" : d.Name;
        }
        card.Detail.Text = detail;
        card.Detail.Visibility = detail.Length > 0 ? Visibility.Visible : Visibility.Collapsed;

        card.Dots.Children.Clear();
        foreach (var c in LookColors.Distinct(LookColors.Sample(d.Source, 1f)).Take(3))
        {
            var dot = new Ellipse { Width = 8, Height = 8, Fill = new SolidColorBrush(c) };
            card.Dots.Children.Add(dot);
        }

        _updating = true;
        card.Power.IsOn = d.Source is not null and not OffSource;
        card.Power.IsEnabled = d.Status == DeviceStatus.Ok;
        _updating = false;

        var look = d.Zones.Count > 0 ? $", lights: {DevicePreview.Describe(d.Source, App.Store.Effects)}" : "";
        AutomationProperties.SetName(card.Open, string.Join(", ", new[] { NavigationModel.KindTitle(d.Kind), d.Name, detail }.Where(w => w.Length > 0)) + look);
    }

    // ------------------------------------------------------------------ scenes

    private void RebuildScenes()
    {
        _sceneRows.Children.Clear();
        var scenes = SceneService.Ordered(App.Store.Profiles);
        foreach (var scene in scenes.Take(6))
        {
            if (_sceneRows.Children.Count > 0)
            {
                _sceneRows.Children.Add(Divider());
            }
            var active = scene.Name == App.Store.ActiveProfile;
            var dots = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, VerticalAlignment = VerticalAlignment.Center, Width = 44 };
            foreach (var c in LookColors.Distinct(SceneService.PreviewColors(scene, 8)).Take(3))
            {
                dots.Children.Add(new Ellipse { Width = 10, Height = 10, Fill = new SolidColorBrush(c) });
            }
            AutomationProperties.SetAccessibilityView(dots, AccessibilityView.Raw);
            var name = Text(active ? Res.TextStyle.BodyStrong : Res.TextStyle.Body, SceneService.DisplayName(scene));
            name.VerticalAlignment = VerticalAlignment.Center;
            var content = new Grid { ColumnSpacing = 12 };
            content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            content.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            content.Children.Add(dots);
            Grid.SetColumn(name, 1);
            content.Children.Add(name);
            if (active)
            {
                var on = Text(Res.TextStyle.Caption, "On", Res.Brush.AccentText);
                on.VerticalAlignment = VerticalAlignment.Center;
                Grid.SetColumn(on, 2);
                content.Children.Add(on);
            }
            var row = FlatRow(content);
            AutomationProperties.SetName(row, active ? $"{SceneService.DisplayName(scene)}, on" : SceneService.DisplayName(scene));
            row.Click += async (_, _) =>
            {
                try
                {
                    if (scene.Name != App.Store.ActiveProfile && await SceneService.LoadAsync(scene))
                    {
                        App.Shell.Announce($"Scene {SceneService.DisplayName(scene)} is on");
                    }
                }
                catch (Exception ex)
                {
                    AppLog.Error("Switching scene", ex);
                }
            };
            _sceneRows.Children.Add(row);
        }

        if (_sceneRows.Children.Count > 0)
        {
            _sceneRows.Children.Add(Divider());
        }
        var hasScenes = scenes.Count > 0;
        var plus = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
        var plusIcon = new FontIcon { Glyph = hasScenes ? Glyphs.Add : Glyphs.Scenes, FontSize = 14, Width = 44, HorizontalAlignment = HorizontalAlignment.Left };
        ThemeBrushes.Bind(plusIcon, IconElement.ForegroundProperty, Res.Brush.TextSecondary);
        plus.Children.Add(plusIcon);
        plus.Children.Add(Text(Res.TextStyle.Body, hasScenes ? "Save current as scene" : "Create starter scenes", Res.Brush.TextSecondary));
        var add = FlatRow(plus);
        AutomationProperties.SetName(add, hasScenes ? "Save current as scene" : "Create starter scenes");
        add.Click += async (_, _) =>
        {
            try
            {
                if (hasScenes)
                {
                    App.Shell.SaveCurrentAsScene();
                }
                else if (await SceneService.CreateStarterScenesAsync() is var n && n > 0)
                {
                    App.Shell.Announce($"Created {n} starter scenes");
                }
            }
            catch (Exception ex)
            {
                AppLog.Error("Adding scenes", ex);
            }
        };
        _sceneRows.Children.Add(add);
        if (scenes.Count > 6)
        {
            _scenesHeader.Caption = $"{scenes.Count} scenes · the rest are on Scenes.";
        }
    }

    private static Button FlatRow(UIElement content) => new()
    {
        Content = content,
        HorizontalAlignment = HorizontalAlignment.Stretch,
        HorizontalContentAlignment = HorizontalAlignment.Stretch,
        Padding = new Thickness(16, 11, 16, 11),
        BorderThickness = new Thickness(0),
        CornerRadius = new CornerRadius(0),
        Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent),
    };

    // ------------------------------------------------------------------ master switch

    private void UpdateSwitch()
    {
        _updating = true;
        _master.IsEnabled = MasterLights.IsAvailable && !_switchBusy;
        _master.IsOn = MasterLights.IsOn;
        _updating = false;
        ToolTipService.SetToolTip(_master, MasterLights.IsAvailable ? null : "No device with lights is connected");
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
        try
        {
            await MasterLights.SetAllAsync(on);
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
        RebuildScenes();
        UpdateNowShowing();
        UpdateStatus();
    }

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => RebuildAll();

    private void OnStoreRefreshed(object? sender, EventArgs e)
    {
        RebuildAll();
        LoadProblemsAsync().SafeFireAndForget("LoadProblems");
    }

    private void OnStorePropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(LightingStore.ActiveProfile))
        {
            RebuildScenes();
            UpdateNowShowing();
        }
    }

    private void OnValuesChanged(object? sender, PropertyValuesChangedEventArgs e)
    {
        if (App.Store.FindDevice(e.DeviceId) is { } d)
        {
            UpdateCard(d);
        }
        if (e.PropertyIds.Contains(PropertyIds.BatteryLevel) || e.PropertyIds.Contains(PropertyIds.BatteryCharging))
        {
            UpdateStatus(); // a low battery needs attention
        }
    }

    private void OnDescriptorsChanged(object? sender, string id)
    {
        if (App.Store.FindDevice(id) is { } d)
        {
            UpdateCard(d);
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
            UpdateCard(d);
            UpdateStatus();
        }
        else if (e.PropertyName is nameof(DeviceItem.Source) or nameof(DeviceItem.Brightness))
        {
            UpdateCard(d);
            UpdateNowShowing();
            UpdateSwitch();
        }
    }

    private sealed partial class PercentFormatter : Microsoft.UI.Xaml.Data.IValueConverter
    {
        public object Convert(object value, Type targetType, object parameter, string language) => $"{value:0}%";

        public object ConvertBack(object value, Type targetType, object parameter, string language) => throw new NotSupportedException();
    }
}
