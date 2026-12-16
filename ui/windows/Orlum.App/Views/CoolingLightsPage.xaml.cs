// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using System.Text.Json;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using Windows.ApplicationModel.DataTransfer;

namespace Orlum.App.Views;

/// <summary>
/// Cooling &amp; lights (task 4.5, layout "Cooling &amp; lights B"). Shows the motherboard, cooler or fan hub: a picture
/// (a 3D board for motherboards) beside strips on, lights and what they play in big words; each lighting zone drawn
/// light by light with its name, connector, light count and on/off; effect tiles that play on the whole board at once;
/// colour and brightness in a side panel. Light counts are read-only here: "Wrong number of lights?"
/// explains that they are changed with <c>orlum zone resize</c> from an administrator terminal and offers the command
/// to copy (only when the daemon has <c>zone_resize</c>). A count changed from the CLI updates the page through
/// <c>device.changed</c>. The Cooling view exists only when the board reports fan or temperature readings.
/// </summary>
[System.Diagnostics.CodeAnalysis.SuppressMessage("Design", "CA1001", Justification = "WinUI never disposes pages; this page releases its disposables in OnNavigatedFrom.")]
public sealed partial class CoolingLightsPage : ShellPage
{
    /// <summary>Colours of strips the user switched off, so switching on brings them back (this session only).</summary>
    private static readonly Dictionary<string, string> OffColours = new(StringComparer.Ordinal);

    private const string BoardShape = "shapes/motherboard-atx";
    private const string SolidTile = "static";

    private readonly List<(ZoneSummary Zone, StripView View, ToggleSwitch Toggle)> _rows = [];
    private readonly List<(Button Tile, string Key)> _tiles = [];
    private readonly List<Button> _swatches = [];
    private Dictionary<string, string> _names = new(StringComparer.Ordinal);
    private (TextBlock? Value, TextBlock? Note) _factStrips, _factPlaying;
    private Slider? _brightness;
    private TextBlock? _brightnessText;
    private LatestWinsThrottle<Func<CancellationToken, Task>>? _throttle;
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
        _throttle = new LatestWinsThrottle<Func<CancellationToken, Task>>(TimeSpan.FromMilliseconds(50), (work, ct) => work(ct),
            ex => DispatcherQueue.TryEnqueue(() => App.Shell.ShowMessage(InfoBarSeverity.Warning, "Couldn't change the lights", ex.Message)));
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Properties.DescriptorsChanged += OnDescriptorsChanged;
        App.Capabilities.Changed += OnCapabilitiesChanged;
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
        _throttle?.Dispose();
        _throttle = null;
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
        if (section is "strips" or "lighting")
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
                UpdateFacts();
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
        _names = names;
        // A motherboard is drawn as a 3D board (just the picture: its strips are drawn below); other boards keep their own.
        Art.Device = d.Kind == DeviceKinds.Motherboard ? App.Catalog.WithShape(App.Catalog.ResolveKind(d.Kind), BoardShape) : catalog;
        Art.ZoneNames = names;
        Art.ConnectorValues = d.Zones.ToDictionary(z => z.Name, z => (string?)LightCount(z.LedCount), StringComparer.Ordinal);
        AutomationProperties.SetName(Art, $"{NavigationModel.KindTitle(d.Kind)} picture");

        var plan = DeviceSectionPlanner.Plan(d, App.Capabilities.HasProperties, App.Properties.GetValues(d.Id), App.Properties.GetUnavailable(d.Id));
        if (plan.Mode == DevicePageMode.StatusHint)
        {
            LightsView.Visibility = Visibility.Collapsed;
            CoolingView.Visibility = Visibility.Collapsed;
            ViewTabs.Visibility = Visibility.Collapsed;
            NoticeHost.Children.Add(DeviceNotice.Create(plan.EmptyOrStatusState!, plan.Mode, d.Status));
            return;
        }

        BuildLights(d);
        BuildCooling(plan, d);
        if (d.Zones.Count == 0 && !plan.HasCoolingReadings)
        {
            NoticeHost.Children.Add(DeviceNotice.Create(plan.EmptyOrStatusState
                ?? new DeviceStatusPresentation("Can't control this device yet", "Orlum can see this device but can't control it yet.", null, true),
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

    private string ZoneTitle(string zone) => _names.GetValueOrDefault(zone, zone);

    private void BuildLights(DeviceSummary d)
    {
        _rows.Clear();
        _tiles.Clear();
        _swatches.Clear();
        _brightness = null;
        _brightnessText = null;
        BoardCard.Visibility = Visibility.Visible;
        BuildFacts(d);

        var left = new StackPanel { Spacing = 12 };
        if (d.Zones.Count > 0)
        {
            var strips = BuildStripList(d);
            left.Children.Add(strips);
            PageLayout.RegisterSection("strips", "Light strips", strips);
            if (BuildEffectTiles(d) is { } effects)
            {
                left.Children.Add(effects);
                PageLayout.RegisterSection("lighting", "Effects", effects);
            }
        }
        BodyHost.Content = DevicePage.SideBySide(left, BuildSide(d));
        UpdateToggles();
        UpdateLook();
        UpdateFacts();
    }

    // ------------------------------------------------------------------ beside the picture

    private void BuildFacts(DeviceSummary d)
    {
        Facts.Children.Clear();
        Facts.ColumnDefinitions.Clear();
        _factStrips = (null, null);
        _factPlaying = (null, null);
        if (d.Zones.Count == 0)
        {
            return;
        }
        var blocks = new List<FrameworkElement>();
        var (strips, sv, sn) = DevicePage.Fact(d.Zones.Count == 1 ? "STRIP" : "STRIPS");
        _factStrips = (sv, sn);
        blocks.Add(strips);
        if (d.Zones.Count > 1)
        {
            var total = d.Zones.Sum(z => z.LedCount);
            var (lights, lv, ln) = DevicePage.Fact("LIGHTS");
            lv.Text = total.ToString("N0", CultureInfo.CurrentCulture);
            ln.Text = d.Zones.Select(z => z.LedCount).Distinct().Count() == 1 ? $"{d.Zones[0].LedCount} on each" : $"On {d.Zones.Count} strips";
            AutomationProperties.SetName(lights, $"{total} lights, {ln.Text}");
            blocks.Add(lights);
        }
        var (playing, pv, pn) = DevicePage.Fact("PLAYING");
        _factPlaying = (pv, pn);
        blocks.Add(playing);
        for (var i = 0; i < blocks.Count; i++)
        {
            Facts.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Grid.SetColumn(blocks[i], i);
            Facts.Children.Add(blocks[i]);
        }
    }

    private void UpdateFacts()
    {
        if (_board is null || _factPlaying.Value is null || _factStrips.Value is null)
        {
            return;
        }
        var zones = _board.Zones;
        var on = zones.Where(z => DevicePreview.IsZoneLit(zones, _board.Source, z.Name)).ToList();
        if (zones.Count == 1)
        {
            _factStrips.Value.Text = on.Count == 1 ? "On" : "Off";
            _factStrips.Note!.Text = LightCount(zones[0].LedCount);
        }
        else
        {
            _factStrips.Value.Text = $"{on.Count} of {zones.Count}";
            var off = zones.Where(z => !on.Contains(z)).ToList();
            _factStrips.Note!.Text = off.Count == 0 ? "All on"
                : on.Count == 0 ? "All off"
                : off.Count == 1 ? $"{ZoneTitle(off[0].Name)} is off"
                : $"{off.Count} are off";
        }
        var lit = _board.Source is not (null or OffSource) && on.Count > 0;
        _factPlaying.Value.Text = lit ? PlayingName(_board.Source) : "Off";
        _factPlaying.Note!.Text = lit ? $"{Math.Round(_board.Brightness * 100)}% bright" : "";
        if (_factStrips.Value.Parent is FrameworkElement sb)
        {
            AutomationProperties.SetName(sb, $"Strips {_factStrips.Value.Text}, {_factStrips.Note.Text}");
        }
        if (_factPlaying.Value.Parent is FrameworkElement pb)
        {
            AutomationProperties.SetName(pb, lit ? $"Playing {_factPlaying.Value.Text}, {_factPlaying.Note.Text}" : "Lights off");
        }
    }

    /// <summary>The look in a word or two: the colour's name for a solid colour, else the effect's plain name.</summary>
    private static string PlayingName(Source? source) => source switch
    {
        EffectSource e when e.EffectId != EffectPreview.StaticId && DevicePage.StripEffectWords(e.EffectId) is { } words => words.Name,
        _ => DevicePreview.Describe(source, App.Store.Effects),
    };

    // ------------------------------------------------------------------ strips

    private FrameworkElement BuildStripList(DeviceSummary d)
    {
        var list = new StackPanel { Spacing = 18 };
        foreach (var zone in d.Zones)
        {
            var name = ZoneTitle(zone.Name);
            var title = new TextBlock { Text = name, Style = DevicePage.S("LsBodyStrongTextStyle"), TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center };
            var count = new TextBlock { Text = name == zone.Name ? LightCount(zone.LedCount) : $"{zone.Name}  ·  {LightCount(zone.LedCount)}", Style = DevicePage.S("LsCaptionTextStyle"), VerticalAlignment = VerticalAlignment.Center };
            ThemeBrushes.Bind(count, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
            var toggle = new ToggleSwitch { OnContent = "", OffContent = "", MinWidth = 0, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, -12, 0) };
            AutomationProperties.SetName(toggle, $"{name} lights");
            var zoneName = zone.Name;
            toggle.Toggled += (_, _) => OnStripToggled(zoneName, toggle.IsOn).SafeFireAndForget("OnStripToggled");
            var head = new Grid { ColumnSpacing = 12 };
            head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            head.Children.Add(title);
            Grid.SetColumn(count, 1);
            head.Children.Add(count);
            Grid.SetColumn(toggle, 2);
            head.Children.Add(toggle);
            var view = new StripView(compact: true) { Margin = new Thickness(0, 4, 0, 0) };
            var block = new StackPanel();
            block.Children.Add(head);
            block.Children.Add(view);
            AutomationProperties.SetName(block, $"{name}, {LightCount(zone.LedCount)}");
            list.Children.Add(block);
            _rows.Add((zone, view, toggle));
        }
        var wrong = new HyperlinkButton { Content = "Wrong number of lights?", Padding = new Thickness(0), Margin = new Thickness(0, -6, 0, 0) };
        wrong.Click += OnWrongCountClicked;
        list.Children.Add(wrong);
        var card = DevicePage.Surface(list, new Thickness(20, 16, 20, 14));
        AutomationProperties.SetName(card, "Light strips");
        return card;
    }

    // ------------------------------------------------------------------ effects

    /// <summary>One tile per effect, played on the whole board at once (the board's own effects when Orlum can't play its own).</summary>
    private FrameworkElement? BuildEffectTiles(DeviceSummary d)
    {
        var tiles = new List<Button>();
        if (d.Caps.Direct)
        {
            var order = new[] { EffectPreview.StaticId, EffectPreview.BreathingId, EffectPreview.RainbowWaveId, EffectPreview.SpectrumCycleId, EffectPreview.GradientId };
            var effects = App.Store.Effects.Where(e => Array.IndexOf(order, e.Id) >= 0).OrderBy(e => Array.IndexOf(order, e.Id)).ToList();
            if (effects.All(e => e.Id != EffectPreview.StaticId))
            {
                tiles.Add(EffectTile(SolidTile, "Solid colour", "One colour", SolidTile));
            }
            foreach (var e in effects)
            {
                var words = DevicePage.StripEffectWords(e.Id);
                var key = e.Id == EffectPreview.StaticId ? SolidTile : e.Id;
                var name = e.Id == EffectPreview.StaticId ? "Solid colour" : words?.Name ?? e.Name;
                tiles.Add(EffectTile(key, name, words?.Caption ?? e.Description, key));
            }
        }
        else
        {
            foreach (var mode in d.Modes.Where(m => !string.Equals(m, "Direct", StringComparison.OrdinalIgnoreCase)))
            {
                tiles.Add(EffectTile("mode:" + mode, ParamEditor.FormatOptionLabel(mode), "Runs on the board by itself", null));
            }
        }
        if (tiles.Count == 0)
        {
            return null;
        }
        var grid = new Grid { ColumnSpacing = 10, RowSpacing = 10, Margin = new Thickness(0, 12, 0, 0) };
        var columns = 0;
        void Lay(double width)
        {
            var cols = width >= 520 ? 3 : width >= 340 ? 2 : 1;
            if (cols == columns)
            {
                return;
            }
            columns = cols;
            grid.ColumnDefinitions.Clear();
            grid.RowDefinitions.Clear();
            for (var c = 0; c < cols; c++)
            {
                grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            }
            for (var r = 0; r < (tiles.Count + cols - 1) / cols; r++)
            {
                grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            }
            for (var i = 0; i < tiles.Count; i++)
            {
                Grid.SetColumn(tiles[i], i % cols);
                Grid.SetRow(tiles[i], i / cols);
            }
        }
        foreach (var t in tiles)
        {
            grid.Children.Add(t);
        }
        grid.SizeChanged += (_, e) => Lay(e.NewSize.Width);
        Lay(600);
        var title = new TextBlock { Text = "Effects", Style = DevicePage.S("LsBodyStrongTextStyle") };
        AutomationProperties.SetHeadingLevel(title, Microsoft.UI.Xaml.Automation.Peers.AutomationHeadingLevel.Level2);
        var panel = new StackPanel();
        panel.Children.Add(title);
        panel.Children.Add(grid);
        var card = DevicePage.Surface(panel, new Thickness(20, 16, 20, 20));
        AutomationProperties.SetName(card, "Effects");
        return card;
    }

    private Button EffectTile(string key, string name, string caption, string? previewId)
    {
        var content = new StackPanel { Spacing = 1 };
        if (previewId is not null)
        {
            var preview = new LedStripPreview { Height = 18, Margin = new Thickness(0, 0, 0, 9) };
            AutomationProperties.SetAccessibilityView(preview, Microsoft.UI.Xaml.Automation.Peers.AccessibilityView.Raw);
            preview.SetColors(DevicePage.TilePreview(previewId));
            content.Children.Add(preview);
        }
        content.Children.Add(new TextBlock { Text = name, Style = DevicePage.S("LsBodyStrongTextStyle"), TextTrimming = TextTrimming.CharacterEllipsis });
        var cap = new TextBlock { Text = caption, Style = DevicePage.S("LsCaptionTextStyle"), TextTrimming = TextTrimming.CharacterEllipsis };
        ThemeBrushes.Bind(cap, TextBlock.ForegroundProperty, "LsTextSecondaryBrush");
        content.Children.Add(cap);
        var tile = new Button
        {
            Content = content,
            Padding = new Thickness(12, 12, 12, 10),
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            VerticalAlignment = VerticalAlignment.Stretch,
            VerticalContentAlignment = VerticalAlignment.Top,
            CornerRadius = new CornerRadius(8),
        };
        AutomationProperties.SetName(tile, name);
        AutomationProperties.SetHelpText(tile, caption);
        tile.Click += (_, _) => Play(key, name);
        _tiles.Add((tile, key));
        return tile;
    }

    private string? CurrentTile() => _board?.Source switch
    {
        StaticSource s when s.Colors.Where(c => !IsBlack(c)).Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1 => SolidTile,
        EffectSource e => e.EffectId == EffectPreview.StaticId ? SolidTile : e.EffectId,
        HardwareModeSource h => "mode:" + h.ModeName,
        _ => null,
    };

    private float LitBrightness => _board is null || _board.Source is null or OffSource || _board.Brightness <= 0 ? 1f : _board.Brightness;

    /// <summary>The colour the board shows now (solid or the effect's colour), for the next look that takes one.</summary>
    private string? ShownColour() => _board?.Source switch
    {
        StaticSource s => s.Colors.FirstOrDefault(c => !IsBlack(c)),
        EffectSource e when e.Params.TryGetValue("color", out var c) && c.ValueKind == JsonValueKind.String => c.GetString(),
        EffectSource e when e.Params.TryGetValue("colors", out var cs) && cs.ValueKind == JsonValueKind.Array && cs.GetArrayLength() > 0 => cs[0].GetString(),
        _ => null,
    };

    private void Post(Func<OrlumClient, CancellationToken, Task<MutationResult>> work, string action)
    {
        _throttle?.Post(async ct => App.Shell.ReportMutation(await work(App.Connection.RequireClient(), ct), action));
    }

    private void Play(string key, string name)
    {
        if (_board is not { } board)
        {
            return;
        }
        var id = board.Id;
        var brightness = LitBrightness;
        var colour = ShownColour() ?? "#1f5bff";
        if (key.StartsWith("mode:", StringComparison.Ordinal))
        {
            Post((c, ct) => c.SetModeAsync(id, key[5..], ct: ct), name);
        }
        else if (key == SolidTile)
        {
            Post((c, ct) => c.SetColorAsync(id, colour, brightness, wait: false, ct: ct), name);
        }
        else
        {
            var p = EffectParams(key, colour);
            Post((c, ct) => c.SetEffectAsync(id, key, p, brightness, wait: false, ct: ct), name);
        }
        App.Shell.Announce($"Lights: {name}");
    }

    /// <summary>Settings for an effect: the current ones if it is already playing, else its defaults with the board's colour.</summary>
    private Dictionary<string, object?> EffectParams(string effectId, string colour)
    {
        if (_board?.Source is EffectSource e && e.EffectId == effectId)
        {
            return e.Params.ToDictionary(kv => kv.Key, kv => (object?)kv.Value, StringComparer.Ordinal);
        }
        var p = new Dictionary<string, object?>(StringComparer.Ordinal);
        if (effectId == EffectPreview.BreathingId)
        {
            p["color"] = colour;
        }
        else if (effectId == EffectPreview.GradientId)
        {
            p["colors"] = new[] { colour, string.Equals(colour, "#ff7a00", StringComparison.OrdinalIgnoreCase) ? "#1f5bff" : "#ff7a00" };
            p["speed"] = 0.1;
        }
        return p;
    }

    /// <summary>A new colour: the solid colour, or the playing effect's colour.</summary>
    private void UseColour(string hex, string name)
    {
        if (_board is not { } board)
        {
            return;
        }
        var id = board.Id;
        var brightness = LitBrightness;
        if (board.Source is EffectSource e && e.EffectId != EffectPreview.StaticId && (e.Params.ContainsKey("color") || e.Params.ContainsKey("colors")))
        {
            var p = e.Params.ToDictionary(kv => kv.Key, kv => (object?)kv.Value, StringComparer.Ordinal);
            if (p.ContainsKey("color"))
            {
                p["color"] = hex;
            }
            else
            {
                var list = e.Params["colors"].ValueKind == JsonValueKind.Array
                    ? e.Params["colors"].EnumerateArray().Select(c => c.GetString() ?? hex).ToArray()
                    : [hex];
                if (list.Length > 0)
                {
                    list[0] = hex;
                }
                p["colors"] = list;
            }
            Post((c, ct) => c.SetEffectAsync(id, e.EffectId, p, brightness, wait: false, ct: ct), "Colour");
        }
        else
        {
            Post((c, ct) => c.SetColorAsync(id, hex, brightness, wait: false, ct: ct), "Colour");
        }
        App.Shell.Announce($"Lights {name}");
    }

    /// <summary>The same look again at a new brightness.</summary>
    private void UseBrightness(float brightness)
    {
        if (_board is not { Source: { } source } board || source is OffSource)
        {
            return;
        }
        var id = board.Id;
        switch (source)
        {
            case StaticSource s when s.Colors.Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1:
                Post((c, ct) => c.SetColorAsync(id, s.Colors[0], brightness, wait: false, ct: ct), "Brightness");
                break;
            case EffectSource e:
                var p = e.Params.ToDictionary(kv => kv.Key, kv => (object?)kv.Value, StringComparer.Ordinal);
                Post((c, ct) => c.SetEffectAsync(id, e.EffectId, p, brightness, wait: false, ct: ct), "Brightness");
                break;
        }
    }

    // ------------------------------------------------------------------ side panel

    private FrameworkElement BuildSide(DeviceSummary d)
    {
        var panel = new StackPanel();
        if (d.Zones.Count > 0)
        {
            panel.Children.Add(Label("COLOUR"));
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, Margin = new Thickness(-4, 8, 0, 12) };
            foreach (var (name, hex) in DevicePage.MouseColours)
            {
                var b = DevicePage.Swatch(name, hex, () => UseColour(hex, name.ToLowerInvariant()));
                _swatches.Add(b);
                row.Children.Add(b);
            }
            panel.Children.Add(row);

            _brightness = new Slider { Minimum = 0, Maximum = 100, StepFrequency = 1, MinWidth = 0, VerticalAlignment = VerticalAlignment.Center };
            AutomationProperties.SetName(_brightness, "Brightness");
            _brightness.ValueChanged += (_, e) =>
            {
                if (!_updating && _brightnessText is not null)
                {
                    _brightnessText.Text = $"{e.NewValue:0}%";
                    UseBrightness((float)(e.NewValue / 100.0));
                }
            };
            var bLabel = new TextBlock { Text = "Brightness", Style = DevicePage.S("LsCaptionTextStyle"), VerticalAlignment = VerticalAlignment.Center };
            _brightnessText = new TextBlock { Style = DevicePage.S("LsCaptionTextStyle"), VerticalAlignment = VerticalAlignment.Center, MinWidth = 34, TextAlignment = TextAlignment.Right };
            var bRow = new Grid { ColumnSpacing = 10 };
            bRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            bRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            bRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            bRow.Children.Add(bLabel);
            Grid.SetColumn(_brightness, 1);
            bRow.Children.Add(_brightness);
            Grid.SetColumn(_brightnessText, 2);
            bRow.Children.Add(_brightnessText);
            panel.Children.Add(bRow);
        }
        var card = DevicePage.Surface(panel, new Thickness(20, 18, 20, 16));
        AutomationProperties.SetName(card, "Colour and brightness");
        return card;
    }

    private static TextBlock Label(string text)
    {
        var label = new TextBlock { Text = text, Style = DevicePage.S("LsSmallTextStyle"), FontWeight = Microsoft.UI.Text.FontWeights.SemiBold };
        ThemeBrushes.Bind(label, TextBlock.ForegroundProperty, "LsTextTertiaryBrush");
        return label;
    }

    // ------------------------------------------------------------------ cooling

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

    // ------------------------------------------------------------------ live state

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

    /// <summary>The ringed tile and colour, and the brightness slider, from the board's current look.</summary>
    private void UpdateLook()
    {
        if (_board is null)
        {
            return;
        }
        var current = CurrentTile();
        foreach (var (tile, key) in _tiles)
        {
            var on = key == current;
            tile.BorderBrush = on ? ThemeBrushes.Resolve(this, "LsAccentBrush") : ThemeBrushes.Resolve(this, "LsCardStrokeBrush");
            tile.BorderThickness = new Thickness(on ? 2 : 1);
            AutomationProperties.SetItemStatus(tile, on ? "Playing" : "");
        }
        var lit = _board.Source is not (null or OffSource);
        var colour = lit ? ShownColour() : null;
        foreach (var b in _swatches)
        {
            var on = colour is not null && string.Equals((string)b.Tag, colour, StringComparison.OrdinalIgnoreCase);
            b.BorderBrush = on ? ThemeBrushes.Resolve(this, "LsTextPrimaryBrush") : new SolidColorBrush(Microsoft.UI.Colors.Transparent);
            AutomationProperties.SetItemStatus(b, on ? "In use" : "");
        }
        if (_brightness is not null && _brightnessText is not null)
        {
            _updating = true;
            _brightness.Value = Math.Round(LitBrightness * 100);
            _brightnessText.Text = $"{_brightness.Value:0}%";
            _brightness.IsEnabled = lit;
            _updating = false;
        }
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
        catch (OrlumException ex)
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
        foreach (var (zone, view, _) in _rows)
        {
            if (frame.TryGetValue(zone.Name, out var colors))
            {
                view.SetColors(colors);
            }
            var text = DevicePreview.PreviewText(zone.LedCount, _board.Source, App.Store.Effects);
            if (view.Description != text)
            {
                view.Description = text;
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

    // ------------------------------------------------------------------ "Wrong number of lights?"

    /// <summary>The copyable resize command for one zone, with a placeholder for the count.</summary>
    public static string ResizeCommand(string deviceId, string zone) => $"orlum zone resize \"{deviceId}\" \"{zone}\" <number of lights>";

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
            Text = "Light strips can't tell your PC how many lights they have, so Orlum starts with a typical number. "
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
                var name = ZoneTitle(zone.Name);
                var command = ResizeCommand(_board.Id, zone.Name);
                var box = new TextBox
                {
                    Text = command,
                    IsReadOnly = true,
                    FontFamily = new FontFamily("Cascadia Mono, Consolas"),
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
                Text = "The Orlum service on this PC is too old to change light counts. Update Orlum first.",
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
        try
        {
            await dialog.ShowAsync();
        }
        catch (Exception ex)
        {
            AppLog.Error("Showing the light-count help", ex); // e.g. another dialog is already open
        }
    }
}
