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
/// <item>Greeting with a one-line status (devices connected, problems) and the master lights switch.</item>
/// <item>Now showing: the active scene (or "Your own look"), what the lights show in words, its colours as solid
/// swatches, Change look (Lighting), Save as scene, and a brightness slider for every lit device.</item>
/// <item>Needs attention: devices that are not working, other lighting apps in the way, daemon warnings.</item>
/// <item>Status tiles with a 60-second trend (<see cref="SensorHistory"/>): processor and graphics temperature, fans,
/// lowest battery. Only the readings that exist are shown.</item>
/// <item>Devices (a card each, opening the device's page, with its colours and its own lights switch) beside
/// Scenes (switch with one click, save the current lighting).</item>
/// </list>
/// Colours are shown as solid swatches and dots, never as gradients.
/// </summary>
public sealed partial class HomePage : ShellPage
{
    private const double SideBySideWidth = 820;
    private static readonly TimeSpan BrightnessThrottle = TimeSpan.FromMilliseconds(120);
    private static readonly NormalizedPoint[] SampleLayout = EffectPreview.BuildLinearLayout(5);

    private readonly HashSet<DeviceItem> _watched = [];
    private readonly LatestWinsThrottle<float> _brightnessThrottle;
    private IReadOnlyList<string> _warnings = [];
    private IReadOnlyList<string> _conflicts = [];
    private bool _updating;
    private bool _switchBusy;
    private DispatcherQueueTimer? _trendTimer;

    // Now showing
    private readonly TextBlock _sceneName = new();
    private readonly TextBlock _lookText = new() { TextWrapping = TextWrapping.Wrap };
    private readonly StackPanel _palette = new() { Orientation = Orientation.Horizontal, Spacing = 8, Margin = new Thickness(0, 16, 0, 16) };
    private readonly Slider _brightness = new() { Minimum = 0, Maximum = 100, StepFrequency = 1, Width = 160, VerticalAlignment = VerticalAlignment.Center };
    private readonly TextBlock _brightnessText = new() { Width = 36, TextAlignment = TextAlignment.Right, VerticalAlignment = VerticalAlignment.Center };
    private readonly StackPanel _brightnessRow = new() { Orientation = Orientation.Horizontal, Spacing = 10, VerticalAlignment = VerticalAlignment.Center };

    // Needs attention
    private readonly StackPanel _attentionRows = new();
    private readonly TextBlock _attentionCount = new() { VerticalAlignment = VerticalAlignment.Center };

    // Layout
    private readonly Grid _top = new() { ColumnSpacing = 16, RowSpacing = 16 };
    private readonly Grid _bottom = new() { ColumnSpacing = 16, RowSpacing = 16 };
    private readonly Grid _tiles = new() { ColumnSpacing = 12 };
    private readonly Grid _deviceGrid = new() { ColumnSpacing = 10, RowSpacing = 10 };
    private readonly StackPanel _sceneRows = new();
    private readonly SectionHeader _devicesHeader = new() { Title = "Devices", Caption = "Select one for its settings." };
    private readonly SectionHeader _scenesHeader = new() { Title = "Scenes", Caption = "Switch with one click (Ctrl+Shift+S)." };
    private readonly TextBlock _noDevices = new()
    {
        TextWrapping = TextWrapping.Wrap,
        Text = "Orlum hasn't found any devices yet. Open Add a device to look again.",
        Visibility = Visibility.Collapsed,
    };

    private readonly List<Trend> _trends = [];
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
        _ = SensorHistory.Shared; // start keeping readings for the trends
        _trendTimer = DispatcherQueue.CreateTimer();
        _trendTimer.Interval = TimeSpan.FromSeconds(1);
        _trendTimer.Tick += (_, _) => RedrawTrends();
        _trendTimer.Start();
        RebuildAll();
        _ = LoadProblemsAsync();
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
        _trendTimer?.Stop();
        _trendTimer = null;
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
        var attention = BuildAttention();
        _top.Children.Add(now);
        _top.Children.Add(attention);
        Body.Children.Add(_top);

        // Row 2: status tiles
        Body.Children.Add(_tiles);

        // Row 3: Devices | Scenes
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
        foreach (var grid in new[] { _top, _bottom })
        {
            grid.ColumnDefinitions[1].Width = wide ? new GridLength(1, GridUnitType.Star) : new GridLength(0);
            grid.ColumnSpacing = wide ? 16 : 0;
            var right = grid.Children[1];
            Grid.SetColumn((FrameworkElement)right, wide ? 1 : 0);
            Grid.SetRow((FrameworkElement)right, wide ? 0 : 1);
        }
        _deviceGrid.ColumnDefinitions[1].Width = width >= 560 ? new GridLength(1, GridUnitType.Star) : new GridLength(0);
        LayoutDeviceCards();
    }

    private static Border Surface(UIElement child, Thickness padding)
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
        ThemeBrushes.Bind(d, Border.BackgroundProperty, "LsDividerBrush");
        return d;
    }

    // ------------------------------------------------------------------ now showing

    private Border BuildNowShowing()
    {
        var label = Text("LsSmallTextStyle", "NOW SHOWING");
        label.FontWeight = Microsoft.UI.Text.FontWeights.SemiBold;
        label.CharacterSpacing = 40;
        AutomationProperties.SetAccessibilityView(label, AccessibilityView.Raw);
        _sceneName.Style = (Style)Application.Current.Resources["LsPageTitleTextStyle"];
        AutomationProperties.SetHeadingLevel(_sceneName, AutomationHeadingLevel.Level2);
        _lookText.Style = (Style)Application.Current.Resources["LsCaptionTextStyle"];
        AutomationProperties.SetAccessibilityView(_palette, AccessibilityView.Raw);

        var change = new Button { Content = "Change look", Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
        change.Click += (_, _) => App.Shell.NavigateTo(new NavRequest(NavKeys.Lighting));
        var save = new Button { Content = "Save as scene" };
        AutomationProperties.SetHelpText(save, "Save how every device looks now as a scene you can switch back to.");
        save.Click += (_, _) => App.Shell.SaveCurrentAsScene();

        var brightnessLabel = Text("LsCaptionTextStyle", "Brightness");
        brightnessLabel.VerticalAlignment = VerticalAlignment.Center;
        AutomationProperties.SetAccessibilityView(brightnessLabel, AccessibilityView.Raw);
        _brightnessText.Style = (Style)Application.Current.Resources["LsCaptionTextStyle"];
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

        var actions = new Grid { ColumnSpacing = 8 };
        actions.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        actions.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        actions.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        actions.Children.Add(change);
        Grid.SetColumn(save, 1);
        actions.Children.Add(save);
        _brightnessRow.HorizontalAlignment = HorizontalAlignment.Right;
        Grid.SetColumn(_brightnessRow, 2);
        actions.Children.Add(_brightnessRow);

        var panel = new StackPanel();
        panel.Children.Add(label);
        panel.Children.Add(_sceneName);
        panel.Children.Add(_lookText);
        panel.Children.Add(_palette);
        panel.Children.Add(actions);
        var card = Surface(panel, new Thickness(22, 18, 22, 18));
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
            _lookText.Text = "Turn the lights on to bring back the last look.";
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

        // Colours: the scene's own preview, else what the first lit device shows, as solid swatches.
        var colours = shown.SelectMany(d => SampleColors(d.Source, 1f)).ToList();
        if (colours.Count == 0 && scene is not null)
        {
            colours = SceneService.PreviewColors(scene, 8).ToList();
        }
        _palette.Children.Clear();
        foreach (var c in Distinct(colours).Take(5))
        {
            var sw = new Border { Width = 44, Height = 28, CornerRadius = new CornerRadius(6), Background = new SolidColorBrush(c), BorderThickness = new Thickness(1) };
            ThemeBrushes.Bind(sw, Border.BorderBrushProperty, "LsCardStrokeBrush");
            _palette.Children.Add(sw);
        }
        _palette.Visibility = _palette.Children.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

        _updating = true;
        _brightnessRow.Visibility = shown.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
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

    /// <summary>
    /// The colours a look shows, at full strength: sampled over a few seconds (so a breathing effect is not caught at
    /// its dimmest) keeping the brightest moment of each light.
    /// </summary>
    private static List<Color> SampleColors(Source? source, float brightness)
    {
        if (source is null or OffSource)
        {
            return [];
        }
        var best = new Color[SampleLayout.Length];
        for (var t = 0.0; t < 4.0; t += 0.25)
        {
            var frame = EffectPreview.RenderSource(source, brightness, SampleLayout, t);
            for (var i = 0; i < frame.Length && i < best.Length; i++)
            {
                var c = frame[i];
                if (Math.Max(c.R, Math.Max(c.G, c.B)) > Math.Max(best[i].R, Math.Max(best[i].G, best[i].B)))
                {
                    best[i] = Color.FromArgb(255, c.R, c.G, c.B);
                }
            }
        }
        return best.ToList();
    }

    /// <summary>Scale a colour up so its strongest channel is full: the hue people chose, not how bright it is now.</summary>
    private static Color Full(Color c)
    {
        var max = Math.Max(c.R, Math.Max(c.G, c.B));
        if (max is 0 or 255)
        {
            return c;
        }
        var k = 255.0 / max;
        return Color.FromArgb(255, (byte)Math.Min(255, c.R * k), (byte)Math.Min(255, c.G * k), (byte)Math.Min(255, c.B * k));
    }

    /// <summary>Drop near-duplicate and black colours, keeping the order; the rest at full strength.</summary>
    private static List<Color> Distinct(IEnumerable<Color> colours)
    {
        var kept = new List<Color>();
        foreach (var c in colours.Where(c => c.R + c.G + c.B >= 24).Select(Full))
        {
            if (c.R + c.G + c.B < 24 || kept.Any(k => Math.Abs(k.R - c.R) + Math.Abs(k.G - c.G) + Math.Abs(k.B - c.B) < 60))
            {
                continue;
            }
            kept.Add(c);
        }
        return kept;
    }

    // ------------------------------------------------------------------ needs attention

    private Border BuildAttention()
    {
        var title = Text("LsBodyStrongTextStyle", "Needs attention");
        AutomationProperties.SetHeadingLevel(title, AutomationHeadingLevel.Level2);
        _attentionCount.Style = (Style)Application.Current.Resources["LsCaptionTextStyle"];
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
        var items = new List<(string Severity, string Title, string Detail, string Action, Action Go)>();
        // A sleeping wireless device is fine.
        foreach (var d in devices.Where(d => d.Status != DeviceStatus.Ok && !DeviceWording.IsAsleep(d.Status, d.Kind, d.Id)))
        {
            var device = d;
            items.Add(("LsWarnBrush", $"{d.Name}: {DeviceNotice.StatusWords(d.Status, d.Kind, d.Id)}",
                string.IsNullOrWhiteSpace(d.Hint) ? "Open the device to see what to do." : d.Hint!,
                "Open", () => App.Shell.OpenDevice(device)));
        }
        if (_conflicts.Count > 0)
        {
            var names = string.Join(" and ", _conflicts.Take(2));
            items.Add(("LsWarnBrush", _conflicts.Count == 1 ? $"{names} is running" : $"{names} are running",
                "It can change your lights behind Orlum's back.", "Fix",
                () => App.Shell.NavigateTo(new NavRequest(NavKeys.AddDevice, Section: "conflicts"))));
        }
        foreach (var w in _warnings)
        {
            items.Add(("LsAccentBrush", "Orlum has a warning", w, "Look",
                () => App.Shell.NavigateTo(new NavRequest(NavKeys.AddDevice, Section: "troubleshooting"))));
        }

        _attentionRows.Children.Clear();
        if (items.Count == 0)
        {
            var row = new Grid { ColumnSpacing = 12, Padding = new Thickness(16, 4, 16, 16) };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            var ok = new FontIcon { Glyph = Glyphs.Check, FontSize = 14, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 3, 0, 0) };
            ThemeBrushes.Bind(ok, IconElement.ForegroundProperty, "LsGoodBrush");
            AutomationProperties.SetAccessibilityView(ok, AccessibilityView.Raw);
            var texts = new StackPanel { Spacing = 2 };
            texts.Children.Add(Text("LsBodyTextStyle", "Nothing needs attention"));
            texts.Children.Add(Text("LsCaptionTextStyle", "Every device is working and nothing is in the way of your lights."));
            row.Children.Add(ok);
            Grid.SetColumn(texts, 1);
            row.Children.Add(texts);
            _attentionRows.Children.Add(row);
        }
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
            texts.Children.Add(Text("LsBodyStrongTextStyle", title));
            texts.Children.Add(Text("LsCaptionTextStyle", detail));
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

        var connected = devices.Count(d => d.Status == DeviceStatus.Ok);
        var count = connected == 1 ? "1 device connected" : $"{connected} devices connected";
        PageLayout.Subtitle = items.Count == 0
            ? $"{count} · everything is working"
            : $"{count} · {(items.Count == 1 ? "1 thing needs" : $"{items.Count} things need")} attention";
        UpdateSwitch();
    }

    // ------------------------------------------------------------------ status tiles with trends

    /// <summary>One status tile: its reading, value text and trend line.</summary>
    private sealed class Trend
    {
        public required string DeviceId { get; init; }
        public required string PropertyId { get; init; }
        public required TextBlock Value { get; init; }
        public required TextBlock Unit { get; init; }
        public required Polyline Line { get; init; }
        public required Func<double, string> Format { get; init; }
    }

    private void RebuildTiles()
    {
        _tiles.Children.Clear();
        _tiles.ColumnDefinitions.Clear();
        _trends.Clear();
        var devices = App.Store.Devices.Where(d => d.Status == DeviceStatus.Ok).ToList();

        (string DeviceId, string PropertyId)? Find(string id) =>
            devices.Select(d => (d.Id, Entry: App.Properties.GetEntry(d.Id, id))).Where(x => x.Entry is { HasValue: true })
                .Select(x => ((string, string)?)(x.Id, id)).FirstOrDefault();

        var tiles = new List<FrameworkElement>();
        if (Find("temp.cpu") is { } cpu)
        {
            tiles.Add(TrendTile("Processor", "\uE950", cpu.DeviceId, cpu.PropertyId, " °C", v => $"{v:0}"));
        }
        if (Find("temp.gpu") is { } gpu)
        {
            tiles.Add(TrendTile("Graphics card", "\uE7F4", gpu.DeviceId, gpu.PropertyId, " °C", v => $"{v:0}"));
        }
        var fan = devices.SelectMany(d => App.Properties.GetSpecs(d.Id).Where(s => SensorHistory.IsFanRpm(s.Id))
                .Select(s => (d.Id, s.Id, Entry: App.Properties.GetEntry(d.Id, s.Id))))
            .FirstOrDefault(x => x.Entry is { NumberValue: > 0 });
        if (fan.Entry is not null)
        {
            tiles.Add(TrendTile("Fans", "\uE895", fan.Item1, fan.Item2, " rpm", v => $"{v:N0}"));
        }
        var batteries = devices.Select(d => (Device: d, Entry: App.Properties.GetEntry(d.Id, PropertyIds.BatteryLevel)))
            .Where(x => x.Entry is { NumberValue: not null })
            .OrderBy(x => x.Entry!.NumberValue)
            .ToList();
        if (batteries.Count > 0)
        {
            tiles.Add(BatteryTile(batteries.Select(b => (b.Device, b.Entry!.NumberValue!.Value)).ToList()));
        }

        for (var i = 0; i < tiles.Count; i++)
        {
            _tiles.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            Grid.SetColumn(tiles[i], i);
            _tiles.Children.Add(tiles[i]);
        }
        _tiles.Visibility = tiles.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        RedrawTrends();
    }

    private static StackPanel TileHead(string glyph, string label)
    {
        var head = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        var icon = new FontIcon { Glyph = glyph, FontSize = 14 };
        ThemeBrushes.Bind(icon, IconElement.ForegroundProperty, "LsTextSecondaryBrush");
        head.Children.Add(icon);
        head.Children.Add(Text("LsCaptionTextStyle", label));
        AutomationProperties.SetAccessibilityView(icon, AccessibilityView.Raw);
        return head;
    }

    private Border TrendTile(string label, string glyph, string deviceId, string propertyId, string unit, Func<double, string> format)
    {
        var value = Text("LsBigNumberTextStyle");
        value.FontSize = 24;
        var unitText = Text("LsCaptionTextStyle", unit.Trim(), "LsTextTertiaryBrush");
        unitText.VerticalAlignment = VerticalAlignment.Bottom;
        unitText.Margin = new Thickness(4, 0, 0, 4);
        var number = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 6, 0, 0) };
        number.Children.Add(value);
        number.Children.Add(unitText);

        // The trend: 60 seconds drawn in a fixed 200 × 24 box that the Viewbox stretches to the tile's width.
        var line = new Polyline { StrokeThickness = 1.6, StrokeLineJoin = PenLineJoin.Round };
        ThemeBrushes.Bind(line, Shape.StrokeProperty, "LsAccentBrush");
        var box = new Grid { Width = 200, Height = 24 };
        box.Children.Add(line);
        var view = new Viewbox { Child = box, Stretch = Stretch.Fill, Height = 24, Margin = new Thickness(0, 8, 0, 0) };
        AutomationProperties.SetAccessibilityView(view, AccessibilityView.Raw);

        var panel = new StackPanel();
        panel.Children.Add(TileHead(glyph, label));
        panel.Children.Add(number);
        panel.Children.Add(view);
        var tile = Surface(panel, new Thickness(16, 14, 16, 14));
        AutomationProperties.SetName(tile, label);
        _trends.Add(new Trend { DeviceId = deviceId, PropertyId = propertyId, Value = value, Unit = unitText, Line = line, Format = format });
        return tile;
    }

    private static Border BatteryTile(List<(DeviceItem Device, double Percent)> batteries)
    {
        var (lowest, pct) = batteries[0];
        var value = Text("LsBigNumberTextStyle", $"{pct:0}");
        value.FontSize = 24;
        var unit = Text("LsCaptionTextStyle", $"% · {lowest.Name}", "LsTextTertiaryBrush");
        unit.VerticalAlignment = VerticalAlignment.Bottom;
        unit.Margin = new Thickness(4, 0, 0, 4);
        unit.TextTrimming = TextTrimming.CharacterEllipsis;
        var number = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 6, 0, 0) };
        number.Children.Add(value);
        number.Children.Add(unit);
        var others = Text("LsCaptionTextStyle",
            batteries.Count > 1 ? string.Join(" · ", batteries.Skip(1).Take(2).Select(b => $"{b.Device.Name} {b.Percent:0}%")) : "The only device with a battery");
        others.Margin = new Thickness(0, 9, 0, 0);
        others.TextTrimming = TextTrimming.CharacterEllipsis;
        others.TextWrapping = TextWrapping.NoWrap;
        var panel = new StackPanel();
        panel.Children.Add(TileHead(Glyphs.Battery, "Lowest battery"));
        panel.Children.Add(number);
        panel.Children.Add(others);
        var tile = Surface(panel, new Thickness(16, 14, 16, 14));
        AutomationProperties.SetName(tile, $"Lowest battery: {lowest.Name} {pct:0}%");
        if (pct < 15)
        {
            ThemeBrushes.Bind(value, TextBlock.ForegroundProperty, "LsWarnBrush");
        }
        return tile;
    }

    private void RedrawTrends()
    {
        foreach (var t in _trends)
        {
            var live = App.Properties.GetEntry(t.DeviceId, t.PropertyId)?.NumberValue;
            var window = SensorHistory.Shared.GetWindow(t.DeviceId, t.PropertyId, liveValue: live);
            var current = live ?? window.Current;
            t.Value.Text = current is { } v ? t.Format(v) : "–";
            var points = new PointCollection();
            if (window.Points.Count > 0 && window.Min is { } min && window.Max is { } max)
            {
                // Keep small wobbles small: at least a 10-unit (or 10 %) range.
                var span = Math.Max(max - min, Math.Max(10, Math.Abs(max) * 0.1));
                var mid = (max + min) / 2;
                foreach (var p in window.Points)
                {
                    var x = p.OffsetSeconds / SensorHistory.WindowSeconds * 200;
                    var y = 12 - (p.Value - mid) / span * 20;
                    points.Add(new Windows.Foundation.Point(x, Math.Clamp(y, 1, 23)));
                }
                if (points.Count == 1)
                {
                    points.Add(new Windows.Foundation.Point(200, points[0].Y));
                }
            }
            t.Line.Points = points;
            AutomationProperties.SetName(t.Line, current is { } c ? $"{t.Format(c)}{t.Unit.Text}" : "No reading");
        }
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
        _devicesHeader.Caption = devices.Count == 0 ? null : "Select one for its settings.";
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
        ThemeBrushes.Bind(icon, Border.BackgroundProperty, "LsInsetBrush");
        var name = Text("LsBodyStrongTextStyle", d.Kind == DeviceKinds.System ? "This PC" : NavigationModel.KindTitle(d.Kind));
        name.TextTrimming = TextTrimming.CharacterEllipsis;
        name.TextWrapping = TextWrapping.NoWrap;
        var detail = Text("LsCaptionTextStyle");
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
            CornerRadius = (CornerRadius)Application.Current.Resources["LsCardCornerRadius"],
        };
        ThemeBrushes.Bind(open, Control.BackgroundProperty, "LsCardBrush");
        ThemeBrushes.Bind(open, Control.BorderBrushProperty, "LsCardStrokeBrush");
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
            await MasterLights.SetDeviceOnAsync(d, power.IsOn);
            power.IsEnabled = d.Status == DeviceStatus.Ok;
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
        else if (d.Zones.Count > 0)
        {
            detail = DevicePreview.Describe(d.Source, App.Store.Effects);
        }
        else
        {
            detail = d.Name;
        }
        card.Detail.Text = detail;

        card.Dots.Children.Clear();
        foreach (var c in Distinct(SampleColors(d.Source, 1f)).Take(3))
        {
            var dot = new Ellipse { Width = 8, Height = 8, Fill = new SolidColorBrush(c) };
            card.Dots.Children.Add(dot);
        }

        _updating = true;
        card.Power.IsOn = d.Source is not null and not OffSource;
        card.Power.IsEnabled = d.Status == DeviceStatus.Ok;
        _updating = false;

        var look = d.Zones.Count > 0 ? $", lights: {DevicePreview.Describe(d.Source, App.Store.Effects)}" : "";
        AutomationProperties.SetName(card.Open, $"{NavigationModel.KindTitle(d.Kind)}, {d.Name}, {detail}{look}");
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
            foreach (var c in Distinct(SceneService.PreviewColors(scene, 8)).Take(3))
            {
                dots.Children.Add(new Ellipse { Width = 10, Height = 10, Fill = new SolidColorBrush(c) });
            }
            AutomationProperties.SetAccessibilityView(dots, AccessibilityView.Raw);
            var name = Text(active ? "LsBodyStrongTextStyle" : "LsBodyTextStyle", SceneService.DisplayName(scene));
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
                var on = Text("LsCaptionTextStyle", "On", "LsAccentTextBrush");
                on.VerticalAlignment = VerticalAlignment.Center;
                Grid.SetColumn(on, 2);
                content.Children.Add(on);
            }
            var row = FlatRow(content);
            AutomationProperties.SetName(row, active ? $"{SceneService.DisplayName(scene)}, on" : SceneService.DisplayName(scene));
            row.Click += async (_, _) =>
            {
                if (scene.Name != App.Store.ActiveProfile && await SceneService.LoadAsync(scene))
                {
                    App.Shell.Announce($"Scene {SceneService.DisplayName(scene)} is on");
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
        ThemeBrushes.Bind(plusIcon, IconElement.ForegroundProperty, "LsTextSecondaryBrush");
        plus.Children.Add(plusIcon);
        plus.Children.Add(Text("LsBodyTextStyle", hasScenes ? "Save current as scene" : "Create starter scenes", "LsTextSecondaryBrush"));
        var add = FlatRow(plus);
        AutomationProperties.SetName(add, hasScenes ? "Save current as scene" : "Create starter scenes");
        add.Click += async (_, _) =>
        {
            if (hasScenes)
            {
                App.Shell.SaveCurrentAsScene();
            }
            else if (await SceneService.CreateStarterScenesAsync() is var n && n > 0)
            {
                App.Shell.Announce($"Created {n} starter scenes");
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
        MasterSwitch.IsEnabled = MasterLights.IsAvailable && !_switchBusy;
        MasterSwitch.IsOn = MasterLights.IsOn;
        _updating = false;
        ToolTipService.SetToolTip(MasterSwitch, MasterLights.IsAvailable ? null : "No device with lights is connected");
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

    // ------------------------------------------------------------------ updates

    private void RebuildAll()
    {
        RebuildDevices();
        RebuildTiles();
        RebuildScenes();
        UpdateNowShowing();
        UpdateStatus();
    }

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => RebuildAll();

    private void OnStoreRefreshed(object? sender, EventArgs e)
    {
        RebuildAll();
        _ = LoadProblemsAsync();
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
        if (_trends.Count == 0 || e.PropertyIds.Contains(PropertyIds.BatteryLevel))
        {
            RebuildTiles();
        }
    }

    private void OnDescriptorsChanged(object? sender, string id) => RebuildTiles();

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
