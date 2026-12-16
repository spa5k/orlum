// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Diagnostics;
using System.Globalization;
using System.Text;
using Orlum.App.Controls;
using Orlum.App.Models;
using Orlum.App.Services;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Xaml.Navigation;
using Windows.UI;
using Windows.UI.ViewManagement;

namespace Orlum.App.Views;

/// <summary>
/// Developer page for the catalog and the shared controls (tasks 2.1, 2.3, 3.1). Shown only when
/// <c>ORLUM_UI_DEV=1</c>. The sample values on this page exist only here, to exercise the controls; real pages
/// take their values from the service.
/// </summary>
public sealed partial class CatalogTestPage : Page
{
    /// <summary>
    /// Environment variable that shows the developer navigation item: <c>1</c> shows it, <c>catalog</c> also opens
    /// this page at start.
    /// </summary>
    public const string DevEnv = "ORLUM_UI_DEV";

    public static bool IsDevEnabled => Environment.GetEnvironmentVariable(DevEnv) is "1" or "catalog";

    public static bool OpenAtStart => Environment.GetEnvironmentVariable(DevEnv) == "catalog";

    private readonly CatalogService _catalog = CatalogService.Shared;
    private bool _ready;

    public CatalogTestPage()
    {
        InitializeComponent();
    }

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        try
        {
            var spike = await SvgSpikeAsync();
            SummaryText.Text = Summary(spike);

            ArtEntryBox.Items.Clear();
            foreach (var root in _catalog.Roots)
            {
                foreach (var entry in root.Index.Entries)
                {
                    ArtEntryBox.Items.Add(entry.Id);
                }
            }
            ArtEntryBox.SelectedItem = "categories/mouse";
            _ready = true;
            UpdateArt();
            OnResolve(this, new RoutedEventArgs());
            BuildLive();
            if (App.Store is { } store)
            {
                store.Refreshed += OnStoreRefreshed;
            }
            await BuildCategoriesAsync();
        }
        catch (Exception ex)
        {
            AppLog.Error("Opening the catalog test page", ex);
        }
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        if (App.Store is { } store)
        {
            store.Refreshed -= OnStoreRefreshed;
        }
    }

    private void OnStoreRefreshed(object? sender, EventArgs e) => BuildLive();

    /// <summary>Task 2.1: render one token SVG through Win2D. On failure the app falls back to PNG-only art.</summary>
    private async Task<string> SvgSpikeAsync()
    {
        const string svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\" fill=\"none\"><rect x=\"1\" y=\"1\" width=\"8\" height=\"8\" fill=\"#020202\" stroke=\"#010101\"/></svg>";
        try
        {
            var sw = Stopwatch.StartNew();
            var png = await Task.Run(() => CatalogService.RasterizeSvg(CatalogSvg.ApplyPalette(svg, ArtPalette.Light), 64, 64));
            return $"Win2D SVG rendering works ({png.Length} byte PNG in {sw.ElapsedMilliseconds} ms).";
        }
        catch (Exception ex)
        {
            _catalog.SvgEnabled = false;
            return $"Win2D SVG rendering FAILED, using PNG variants only: {ex.GetType().Name}: {ex.Message}";
        }
    }

    private string Summary(string spike)
    {
        var sb = new StringBuilder();
        sb.AppendLine(spike);
        sb.AppendLine(CultureInfo.InvariantCulture, $"Built-in catalog: {_catalog.Locations.BuiltIn ?? "(none found)"}");
        sb.AppendLine(CultureInfo.InvariantCulture, $"Pack folders: {string.Join("; ", _catalog.Locations.PackRoots)}");
        sb.AppendLine(CultureInfo.InvariantCulture, $"Raster cache: {_catalog.Locations.CacheDir ?? "(memory only)"}");
        sb.AppendLine(CultureInfo.InvariantCulture, $"Loaded roots: {string.Join(", ", _catalog.Roots.Select(r => r.IsPack ? $"pack {r.PackId}" : "built-in"))}");
        sb.AppendLine(CultureInfo.InvariantCulture, $"High contrast: {ArtStyles.HighContrast}; animations: {ArtStyles.AnimationsEnabled}; display scale: {XamlRoot?.RasterizationScale ?? 1:0.##}");
        foreach (var p in _catalog.LoadProblems)
        {
            sb.AppendLine(CultureInfo.InvariantCulture, $"Problem: {p}");
        }
        return sb.ToString().TrimEnd();
    }

    private void OnArtOptionsChanged(object sender, RoutedEventArgs e) => UpdateArt();

    private void OnPageThemeChanged(object sender, SelectionChangedEventArgs e) =>
        RequestedTheme = PageThemeBox.SelectedIndex switch { 1 => ElementTheme.Light, 2 => ElementTheme.Dark, _ => ElementTheme.Default };

    private void UpdateArt()
    {
        if (!_ready || ArtEntryBox.SelectedItem is not string id)
        {
            return;
        }
        var root = _catalog.Roots.First(r => r.Get(id) is not null);
        var entry = root.Get(id)!;
        // Resolve as a live device would (so inherited art and categories apply).
        var match = entry.Match?.FirstOrDefault();
        var device = match is not null
            ? _catalog.Resolve(new CatalogQuery(match.Bus, match.Vid, match.Pid, match.Model, entry.Kind))
            : _catalog.ResolveKind(entry.Kind);

        Art.Device = device;
        Art.Role = ArtRoleBox.SelectedIndex == 1 ? CatalogImageRole.Tile : CatalogImageRole.Hero;
        Art.ArtHeight = Art.Role == CatalogImageRole.Hero ? 300 : 140;
        Art.ShowPreview = ArtPreviewBox.IsChecked == true;

        // Sample values: every callout gets one, so the developer can see all labels.
        Art.CalloutValues = ArtValuesBox.IsChecked == true
            ? device.Callouts.Where(c => c.Binds is not null).ToDictionary(c => c.Binds!, c => (string?)SampleValue(c.Binds!))
            : null;

        // Sample preview: a rainbow on every named zone, or on one generic zone.
        var zoneNames = device.Zones.Where(z => !z.IsGeneric).Select(z => z.Zone).ToList();
        if (zoneNames.Count == 0)
        {
            zoneNames.Add("Lights");
        }
        var colors = new Dictionary<string, IReadOnlyList<Color>>();
        for (var z = 0; z < zoneNames.Count; z++)
        {
            colors[zoneNames[z]] = Enumerable.Range(0, 16).Select(i => Hsv((z * 90 + i * 360.0 / 16) % 360)).ToList();
        }
        Art.ZoneColors = colors;
        Art.ConnectorValues = zoneNames.ToDictionary(z => z, _ => (string?)"16 lights");
        Art.PreviewDescription = $"Preview: {colors.Count} zones, rainbow colours";
        ArtStatus.Text = $"{device.DisplayName}: {device.EntryId}, matched by {MatchedByWire(device.MatchedBy)}; chain {string.Join(" → ", device.Chain.Select(s => s.Entry.Id))}";
    }

    private static string SampleValue(string binds) => binds switch
    {
        "buttons.1" => "Click",
        "buttons.2" => "Right-click",
        "buttons.3" => "Middle-click",
        "buttons.4" => "Back",
        "buttons.5" => "Forward",
        "pointer.dpi" => "1600 DPI",
        _ when binds.StartsWith("temp", StringComparison.Ordinal) => "54 °C",
        _ when binds.StartsWith("fan", StringComparison.Ordinal) => "1200 rpm",
        _ => "Sample value",
    };

    private void OnArtItemInvoked(object? sender, DeviceArtItemEventArgs e) =>
        ArtStatus.Text = $"Invoked {e.Kind} '{e.Id}' (binds {e.Binds ?? "-"}, zone {e.Zone ?? "-"})";

    private void OnResolve(object sender, RoutedEventArgs e)
    {
        var q = new CatalogQuery(ResolveBus.Text.Trim(), ResolveVid.Text.Trim(), ResolvePid.Text.Trim(),
            string.IsNullOrWhiteSpace(ResolveModel.Text) ? null : ResolveModel.Text,
            string.IsNullOrWhiteSpace(ResolveKind.Text) ? null : ResolveKind.Text.Trim());
        var d = _catalog.Resolve(q);
        var sb = new StringBuilder();
        sb.AppendLine(CultureInfo.InvariantCulture, $"{d.EntryId} ({d.DisplayName}) matched by {MatchedByWire(d.MatchedBy)}");
        sb.AppendLine("fallback chain:");
        for (var i = 0; i < d.Chain.Count; i++)
        {
            sb.AppendLine(CultureInfo.InvariantCulture, $"  {i + 1}. {d.Chain[i].Entry.Id} [{d.Chain[i].Reason}] {d.Chain[i].Root}");
        }
        ResolveResult.Text = sb.ToString().TrimEnd();
    }

    /// <summary>The CLI's spelling of <see cref="CatalogMatchKind"/>.</summary>
    public static string MatchedByWire(CatalogMatchKind k) => k switch
    {
        CatalogMatchKind.Model => "model",
        CatalogMatchKind.VidPid => "vid_pid",
        CatalogMatchKind.Kind => "kind",
        _ => "other",
    };

    private void BuildLive()
    {
        LivePanel.Children.Clear();
        var devices = App.Store?.Devices.ToList() ?? [];
        if (devices.Count == 0)
        {
            LivePanel.Children.Add(new TextBlock { Text = "No devices (is the service running?).", Style = (Style)Application.Current.Resources[Res.TextStyle.Label] });
            return;
        }
        foreach (var dev in devices)
        {
            var d = _catalog.ResolveDevice(dev.Id, dev.Summary.Model, dev.Kind);
            var art = new DeviceArt
            {
                Device = d,
                Role = CatalogImageRole.Tile,
                ArtHeight = 120,
                ShowCallouts = false,
                ZoneColors = dev.Zones.ToDictionary(z => z.Name, z => (IReadOnlyList<Color>)Enumerable.Repeat(dev.SwatchColor, Math.Max(1, z.LedCount)).ToList()),
                ConnectorValues = dev.Zones.ToDictionary(z => z.Name, z => (string?)$"{z.LedCount} lights"),
                PreviewDescription = $"{dev.Zones.Count} zones, {dev.SourceText}",
            };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(art, dev.Name);
            var text = new TextBlock
            {
                Text = $"{dev.Name}\n{dev.Id} ({dev.Kind})\n→ {d.EntryId} matched by {MatchedByWire(d.MatchedBy)}\nzones: {string.Join(", ", dev.Zones.Select(z => $"{z.Name} ({z.LedCount})"))}",
                Style = (Style)Application.Current.Resources[Res.TextStyle.Body],
                IsTextSelectionEnabled = true,
            };
            var grid = new Grid { ColumnSpacing = 16 };
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            grid.Children.Add(art);
            Grid.SetColumn(text, 1);
            grid.Children.Add(text);
            LivePanel.Children.Add(new Card { Content = grid });
        }
    }

    private async Task BuildCategoriesAsync()
    {
        CategoryPanel.Children.Clear();
        var ui = new UISettings();
        var hc = ArtPalette.HighContrast(ui.UIElementColor(UIElementType.WindowText).ToSrgb(), ui.UIElementColor(UIElementType.Window).ToSrgb(), ui.UIElementColor(UIElementType.GrayText).ToSrgb());
        var styles = new (string Name, CatalogArtStyle Style, ElementTheme Theme, Color Back)[]
        {
            ("Light", new CatalogArtStyle(false, ArtPalette.Light), ElementTheme.Light, Color.FromArgb(255, 0xF3, 0xF3, 0xF3)),
            ("Dark", new CatalogArtStyle(true, ArtPalette.Dark), ElementTheme.Dark, Color.FromArgb(255, 0x20, 0x20, 0x20)),
            ("Contrast colours", new CatalogArtStyle(false, hc), ElementTheme.Default, hc.Surface.ToColor()),
        };
        foreach (var kind in _catalog.CategoryKinds())
        {
            var device = _catalog.ResolveKind(kind);
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            foreach (var role in new[] { CatalogImageRole.Hero, CatalogImageRole.Tile })
            {
                foreach (var (name, style, theme, back) in styles)
                {
                    foreach (var scale in new[] { 1.0, 2.0 })
                    {
                        row.Children.Add(await CellAsync(device, role, style, theme, back, scale, $"{role} · {name} · {scale * 100:0} %"));
                    }
                }
            }
            var title = new TextBlock { Text = $"{device.DisplayName} (categories/{kind})", Style = (Style)Application.Current.Resources[Res.TextStyle.BodyStrong] };
            var scroller = new ScrollViewer { Content = row, HorizontalScrollBarVisibility = ScrollBarVisibility.Auto, VerticalScrollBarVisibility = ScrollBarVisibility.Disabled, HorizontalScrollMode = ScrollMode.Enabled, VerticalScrollMode = ScrollMode.Disabled };
            CategoryPanel.Children.Add(new Card { Content = new StackPanel { Spacing = 8, Children = { title, scroller } } });
        }
    }

    private async Task<FrameworkElement> CellAsync(CatalogDevice device, CatalogImageRole role, CatalogArtStyle style, ElementTheme theme, Color back, double scale, string caption)
    {
        const double heightDip = 110;
        var source = await _catalog.GetImageAsync(device, role, style, heightDip, scale);
        var image = new Image { Height = heightDip, Width = heightDip * device.AspectFor(role), Source = source, Stretch = Stretch.Uniform };
        var size = source is BitmapImage b ? $"{b.PixelWidth}×{b.PixelHeight} px" : "no image";
        var label = new TextBlock { Text = $"{caption}\n{size}", FontSize = 11, TextAlignment = TextAlignment.Center };
        var panel = new StackPanel { Spacing = 6, Children = { image, label } };
        var border = new Border
        {
            Background = new SolidColorBrush(back),
            CornerRadius = new CornerRadius(6),
            Padding = new Thickness(10),
            Child = panel,
            RequestedTheme = theme,
        };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(border, $"{device.DisplayName}, {caption}, {size}");
        return border;
    }

    private static Color Hsv(double h)
    {
        double c = 1, x = c * (1 - Math.Abs(h / 60 % 2 - 1));
        var (r, g, b) = h switch
        {
            < 60 => (c, x, 0d),
            < 120 => (x, c, 0d),
            < 180 => (0d, c, x),
            < 240 => (0d, x, c),
            < 300 => (x, 0d, c),
            _ => (c, 0d, x),
        };
        return Color.FromArgb(255, (byte)(r * 255), (byte)(g * 255), (byte)(b * 255));
    }
}
