// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Collections.Specialized;
using System.ComponentModel;
using Orlum.App.Controls;
using Orlum.App.Services;
using Orlum.App.Views.Sections;
using Orlum.Client;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

namespace Orlum.App.Views;

/// <summary>
/// Lighting, like Windows' Personalisation › Dynamic Lighting: a row of tiles, "All devices" first and then every
/// device with lights, each device drawn with the colours its lights have now. Under the row, the chosen tile's
/// lighting (<see cref="LightingEditor"/>: Lights, Brightness, Effect with its settings), a link to the device's own
/// page, and "Save this look as a profile". With "All devices" chosen, the tiles say which device has a different
/// look and which one keeps its own look because it only has the effects built into it.
/// Sections for search and navigation: <c>devices</c> (the tiles) and <c>effects</c> (the cards).
/// </summary>
[System.Diagnostics.CodeAnalysis.SuppressMessage("Design", "CA1001", Justification = "WinUI never disposes pages; this page releases its disposables in OnNavigatedFrom.")]
public sealed partial class LightingPage : ShellPage
{
    private const string AllTile = "";
    private const double TileHeight = 136;

    // Kept for the app session, so the page shows the same choice when the user comes back. Null: all devices.
    private static string? s_selected;

    private readonly HashSet<DeviceItem> _watched = [];
    private readonly List<Tile> _tiles = [];
    private readonly SectionHeader _heading = new();
    private readonly StackPanel _cards = new();
    private readonly SettingsGroup _empty = new();
    private LightingEditor? _editor;
    private PreviewTimer? _preview;
    private string _tilesFor = "";
    private string _editorFor = "";
    private bool _updating;
    private bool _built;

    public LightingPage()
    {
        InitializeComponent();
        Tiles.SelectionChanged += OnTileSelected;
    }

    // ------------------------------------------------------------------ page lifetime

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        if (Request.DeviceId is { } id)
        {
            s_selected = id;
        }
        App.Store.Devices.CollectionChanged += OnDevicesChanged;
        App.Store.Refreshed += OnStoreRefreshed;
        _preview = new PreviewTimer(this, RenderFrame);
        Build();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        App.Store.Devices.CollectionChanged -= OnDevicesChanged;
        App.Store.Refreshed -= OnStoreRefreshed;
        foreach (var d in _watched)
        {
            d.PropertyChanged -= OnDeviceChanged;
        }
        _watched.Clear();
        _preview?.Dispose();
        _preview = null;
        _editor?.Dispose();
        _editor = null;
        _editorFor = "";
    }

    private void OnDevicesChanged(object? sender, NotifyCollectionChangedEventArgs e) => Build();

    private void OnStoreRefreshed(object? sender, EventArgs e) => Build();

    private void OnDeviceChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(DeviceItem.Summary))
        {
            Build();
        }
        else if (e.PropertyName is nameof(DeviceItem.Source) or nameof(DeviceItem.Brightness) or nameof(DeviceItem.Name))
        {
            UpdateTiles();
        }
    }

    private static List<DeviceItem> LightingDevices => MasterLights.LightingDevices.ToList();

    /// <summary>The chosen device, or null for all devices.</summary>
    private static DeviceItem? Selected => s_selected is null ? null : LightingDevices.FirstOrDefault(d => d.Id == s_selected);

    // ------------------------------------------------------------------ building

    private void Build()
    {
        var devices = LightingDevices;
        foreach (var gone in _watched.Where(d => !devices.Contains(d)).ToList())
        {
            gone.PropertyChanged -= OnDeviceChanged;
            _watched.Remove(gone);
        }
        foreach (var d in devices.Where(d => _watched.Add(d)))
        {
            d.PropertyChanged += OnDeviceChanged;
        }
        if (s_selected is not null && devices.All(d => d.Id != s_selected))
        {
            s_selected = null;
        }

        if (!_built)
        {
            _built = true;
            var add = new Button { Content = "Add a device" };
            add.Click += (_, _) => App.Shell.NavigateTo(new NavRequest(NavKeys.AddDevice));
            _empty.Items.Add(new SettingsRow
            {
                Header = "No device with lights is connected",
                Description = "Connect one, or look for it with Add a device.",
                Glyph = Glyphs.Lighting,
                Content = add,
            });
            AutomationProperties.SetName(_empty, "No device with lights");
            Sections.Children.Insert(0, _empty);
            Sections.Children.Add(_heading);
            Sections.Children.Add(_cards);
            PageLayout.RegisterSection("devices", "Devices", Tiles);
            PageLayout.RegisterSection("effects", "Effect", _cards);
        }

        var any = devices.Count > 0;
        _empty.Visibility = any ? Visibility.Collapsed : Visibility.Visible;
        Tiles.Visibility = _heading.Visibility = _cards.Visibility = any ? Visibility.Visible : Visibility.Collapsed;

        BuildTiles(devices);
        BuildEditor(devices);
        UpdateTiles();
    }

    // ------------------------------------------------------------------ tiles

    private sealed class Tile
    {
        public required ListViewItem Item { get; init; }
        public required TextBlock Name { get; init; }
        public required TextBlock Note { get; init; }
        public DeviceItem? Device { get; init; }
        public DeviceArt? Art { get; init; }
        public PreviewFrame Frame { get; } = new();
    }

    private void BuildTiles(List<DeviceItem> devices)
    {
        var signature = string.Join("|", devices.Select(d => d.Id + "/" + d.Summary.Model));
        if (signature != _tilesFor)
        {
            _tilesFor = signature;
            _updating = true;
            Tiles.Items.Clear();
            _tiles.Clear();
            // "All devices" only when there is more than one to choose from.
            if (devices.Count > 1)
            {
                AddTile(CreateTile(null));
            }
            foreach (var d in devices)
            {
                AddTile(CreateTile(d));
            }
            _updating = false;
        }
        if (devices.Count < 2)
        {
            s_selected = devices.FirstOrDefault()?.Id;
        }
        _updating = true;
        var selected = _tiles.FirstOrDefault(t => (t.Device?.Id ?? AllTile) == (s_selected ?? AllTile));
        Tiles.SelectedItem = selected?.Item;
        _updating = false;
    }

    private void AddTile(Tile tile)
    {
        _tiles.Add(tile);
        Tiles.Items.Add(tile.Item);
    }

    private static Tile CreateTile(DeviceItem? d)
    {
        FrameworkElement picture;
        DeviceArt? art = null;
        if (d is null)
        {
            picture = new FontIcon { Glyph = Glyphs.Lighting, FontSize = 32, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        }
        else
        {
            art = new DeviceArt
            {
                ArtHeight = 68,
                // The light drawings are too faint at this size; the dark ones read well on both themes.
                RequestedTheme = ElementTheme.Dark,
                ShowCallouts = false,
                ShowConnectors = false,
                MaxWidth = 180,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
                Device = App.Catalog.ResolveDevice(d.Id, d.Summary.Model, d.Kind),
            };
            picture = art;
        }
        AutomationProperties.SetAccessibilityView(picture, AccessibilityView.Raw);

        var name = new TextBlock
        {
            Text = d?.Name ?? "All devices",
            Style = UiFactory.S(Res.TextStyle.Body),
            TextTrimming = TextTrimming.CharacterEllipsis,
            TextWrapping = TextWrapping.NoWrap,
        };
        var note = UiFactory.Caption();
        note.TextTrimming = TextTrimming.CharacterEllipsis;
        note.TextWrapping = TextWrapping.NoWrap;
        AutomationProperties.SetAccessibilityView(name, AccessibilityView.Raw);
        AutomationProperties.SetAccessibilityView(note, AccessibilityView.Raw);

        var grid = new Grid { Padding = new Thickness(12, 10, 12, 10), Height = TileHeight, Width = d is null ? 128 : 208 };
        grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        grid.Children.Add(picture);
        Grid.SetRow(name, 1);
        grid.Children.Add(name);
        Grid.SetRow(note, 2);
        grid.Children.Add(note);

        var item = new ListViewItem { Content = grid };
        return new Tile { Item = item, Name = name, Note = note, Device = d, Art = art };
    }

    /// <summary>Names, notes and the selection outline of every tile; and the heading over the cards.</summary>
    private void UpdateTiles()
    {
        var all = s_selected is null;
        foreach (var tile in _tiles)
        {
            string note, help;
            if (tile.Device is not { } d)
            {
                note = AllLook();
                help = note == DifferentLooks ? "Not every device has the same look" : "";
            }
            else
            {
                tile.Name.Text = d.Name;
                (note, help) = DeviceNote(d, all);
            }
            tile.Note.Text = note;
            ToolTipService.SetToolTip(tile.Item, help.Length > 0 ? help : null);
            AutomationProperties.SetName(tile.Item, $"{tile.Name.Text}, {note}");
            AutomationProperties.SetHelpText(tile.Item, help);
            var selected = ReferenceEquals(Tiles.SelectedItem, tile.Item);
            tile.Item.BorderBrush = ThemeBrushes.Resolve(this, selected ? Res.Brush.Accent : Res.Brush.CardStroke);
            tile.Item.BorderThickness = new Thickness(selected ? 2 : 1);
            tile.Name.Style = UiFactory.S(selected ? Res.TextStyle.BodyStrong : Res.TextStyle.Body);
        }
        _heading.Title = Selected?.Name ?? "All devices";
        if (_preview is not null)
        {
            _preview.IsAnimated = LightingDevices.Any(d => EffectPreview.IsSourceAnimated(d.Source));
            _preview.Invalidate();
        }
    }

    private const string DifferentLooks = "Different looks";

    /// <summary>What every device shows together: one look's name, "Different looks", or "Off".</summary>
    private static string AllLook()
    {
        var lit = LightingDevices.Where(d => d.Status == DeviceStatus.Ok && !IsOff(d.Source)).ToList();
        if (lit.Count == 0)
        {
            return "Off";
        }
        var looks = lit.Select(d => DevicePreview.Describe(d.Source, App.Store.Effects)).Distinct(StringComparer.Ordinal).ToList();
        return looks.Count == 1 ? looks[0] : DifferentLooks;
    }

    /// <summary>A device tile's line under its name, and the longer words for its tooltip.</summary>
    private static (string Note, string Help) DeviceNote(DeviceItem d, bool all)
    {
        if (d.Status != DeviceStatus.Ok)
        {
            return (DeviceNotice.StatusWords(d.Status, d.Kind, d.Id), "");
        }
        var look = DevicePreview.Describe(d.Source, App.Store.Effects);
        // A device that only has the effects built into it can't show the app's effects: it keeps its look.
        if (all && !d.Summary.Caps.Direct && LightingDevices.Count > 1)
        {
            return ("Keeps its own look", $"{look}. Effects chosen for all devices don't change it, because it only has the effects built into it. Choose it above to change its look.");
        }
        return (look, "");
    }

    private static bool IsOff(Source? source) => source is OffSource || (source is StaticSource s && s.Colors.All(IsBlack));

    private static bool IsBlack(string hex) => ColorUtil.TryParseHex(hex, out var r, out var g, out var b) && r == 0 && g == 0 && b == 0;

    private void RenderFrame(double t)
    {
        // A still picture (animations off, window hidden) shows the start of the effect, where a breathing effect is
        // at its brightest: the colour the lights really use, not a random dark moment.
        if (_preview is not { IsRunning: true })
        {
            t = 0;
        }
        foreach (var tile in _tiles)
        {
            if (tile is not { Device: { } d, Art: { } art } || d.Zones.Count == 0)
            {
                continue;
            }
            tile.Frame.Render(d.Zones, d.Source, d.Brightness, t);
            if (ReferenceEquals(art.ZoneColors, tile.Frame.ByZone))
            {
                art.RefreshPreview();
            }
            else
            {
                art.ZoneColors = tile.Frame.ByZone;
            }
        }
    }

    private void OnTileSelected(object sender, SelectionChangedEventArgs e)
    {
        if (_updating || Tiles.SelectedItem is not ListViewItem item || _tiles.FirstOrDefault(t => ReferenceEquals(t.Item, item)) is not { } tile)
        {
            return;
        }
        s_selected = tile.Device?.Id;
        BuildEditor(LightingDevices);
        UpdateTiles();
        App.Shell.Announce(tile.Device is { } d ? $"Lighting of {d.Name}" : "Lighting of all devices");
    }

    // ------------------------------------------------------------------ the cards

    private void BuildEditor(List<DeviceItem> devices)
    {
        List<DeviceItem> chosen = Selected is { } one ? [one] : devices;
        var signature = (s_selected ?? AllTile) + "|" + string.Join(",", chosen.Select(d => d.Id + ":" + d.Status));
        if (signature == _editorFor)
        {
            return;
        }
        _editorFor = signature;
        _editor?.Dispose();
        _editor = null;
        _cards.Children.Clear();
        if (chosen.Count == 0)
        {
            return;
        }

        if (Selected is { } device)
        {
            _editor = new LightingEditor([device], device.Id, new LightingEditorOptions
            {
                Noun = NavigationModel.KindNoun(device.Kind),
                ZoneNames = ZoneNames(device),
            });
            var noun = NavigationModel.KindNoun(device.Kind);
            if (device.Status != DeviceStatus.Ok)
            {
                // Said once, above the cards: what is wrong, and that the cards still work.
                _editor.Group.Items.Insert(0, new SettingsRow
                {
                    Header = DeviceNotice.StatusWords(device.Status, device.Kind, device.Id),
                    Description = $"Changes you make here reach the {noun} once it responds again",
                    Glyph = Glyphs.Warning,
                });
            }
            _editor.Group.Items.Add(SettingsRow.Link($"More {noun} settings", null, NavigationModel.KindGlyph(device.Kind),
                () => App.Shell.OpenDevice(device)));
        }
        else
        {
            _editor = new LightingEditor(chosen, "all", new LightingEditorOptions
            {
                Noun = "devices",
                SetOn = MasterLights.SetAllAsync,
            });
        }

        var save = new Button { Content = "Save" };
        save.Click += (_, _) => App.Shell.SaveCurrentAsProfile();
        var saveRow = new SettingsRow
        {
            Header = "Save this look as a profile",
            Description = "Keeps how every device looks now, to switch back to later",
            Glyph = Glyphs.Save,
            Content = save,
        };
        AutomationProperties.SetName(save, "Save this look as a profile");
        _editor.Group.Items.Add(saveRow);
        _cards.Children.Add(_editor.Group);
    }

    /// <summary>The names the device's picture gives its parts ("Logo", "Underglow"), for "Apply to".</summary>
    private static Dictionary<string, string> ZoneNames(DeviceItem device)
    {
        var catalog = App.Catalog.ResolveDevice(device.Id, device.Summary.Model, device.Kind);
        var names = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var z in device.Zones)
        {
            if ((App.Settings.GetUserZoneName(device.Id, z.Name) ?? catalog.FriendlyZoneName(z.Name)) is { } name)
            {
                names[z.Name] = name;
            }
        }
        return names;
    }
}
