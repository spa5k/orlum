// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Models;
using Orlum.App.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using Windows.System;
using Windows.UI;

namespace Orlum.App.Controls;

/// <summary>What a <see cref="DeviceArt"/> label stands for.</summary>
public enum DeviceArtItemKind
{
    Callout,
    Connector,
}

/// <summary>Raised when the user invokes a callout or connector label (click, Enter, Space or UIA Invoke).</summary>
public sealed class DeviceArtItemEventArgs(DeviceArtItemKind kind, string id, string? binds, string? zone) : EventArgs
{
    public DeviceArtItemKind Kind { get; } = kind;

    /// <summary>The callout or connector id from the catalog.</summary>
    public string Id { get; } = id;

    /// <summary>The callout's <c>binds</c> (property id/prefix or <c>zone:&lt;name&gt;</c>).</summary>
    public string? Binds { get; } = binds;

    /// <summary>The connector's zone.</summary>
    public string? Zone { get; } = zone;
}

/// <summary>
/// The device illustration (redesign D4, D7, D11; task 2.3): the catalog image for the device, labels with leader
/// lines (callouts bound to values, and connectors), and a light preview drawn over the catalog's zone layouts.
/// All data comes in through plain properties, so the control knows nothing about the daemon:
/// <list type="bullet">
/// <item><see cref="Device"/>: from <see cref="CatalogService.Resolve"/>.</item>
/// <item><see cref="CalloutValues"/>: <c>binds</c> → text to show ("Forward", "1600 DPI"; null for no value). A callout
/// whose <c>binds</c> is not a key is not drawn (the device lacks it); callouts without <c>binds</c> always are.</item>
/// <item><see cref="ConnectorValues"/>: zone name → text ("60 lights"). A connector with a zone is drawn only when
/// its zone is a key here or in <see cref="ZoneColors"/>.</item>
/// <item><see cref="ZoneColors"/>: daemon zone name → one colour per light (the caller computes the preview frame,
/// and stops updating it when motion is reduced). Zones the entry does not name use its <c>*</c> layout.</item>
/// <item><see cref="ZoneNames"/>: optional zone name → user's name, shown on connector labels.</item>
/// </list>
/// Accessibility: the control is a group named after the device; every label is a focusable button (Invoke) whose
/// value is readable (Value pattern) — "Back button, Forward". Tab enters the picture once; arrow keys, Home and End
/// move between labels. The preview is an image whose name is <see cref="PreviewDescription"/>.
/// </summary>
[System.Diagnostics.CodeAnalysis.SuppressMessage("Design", "CA1001", Justification = "WinUI never disposes controls; each image load disposes its own CancellationTokenSource when it finishes.")]
public sealed partial class DeviceArt : UserControl
{
    private const double Gap = 12;
    private const double LabelHeight = 40;
    private const double MinLabelSpacing = 6;

    public static readonly DependencyProperty DeviceProperty = Register(nameof(Device), typeof(CatalogDevice), null, image: true);
    public static readonly DependencyProperty CatalogProperty = Register(nameof(Catalog), typeof(CatalogService), null, image: true);
    public static readonly DependencyProperty RoleProperty = Register(nameof(Role), typeof(CatalogImageRole), CatalogImageRole.Hero, image: true);
    public static readonly DependencyProperty ArtHeightProperty = Register(nameof(ArtHeight), typeof(double), 280.0, image: true);
    public static readonly DependencyProperty LabelWidthProperty = Register(nameof(LabelWidth), typeof(double), 170.0);
    public static readonly DependencyProperty CalloutValuesProperty = Register(nameof(CalloutValues), typeof(IReadOnlyDictionary<string, string?>), null);
    public static readonly DependencyProperty ConnectorValuesProperty = Register(nameof(ConnectorValues), typeof(IReadOnlyDictionary<string, string?>), null);
    public static readonly DependencyProperty ZoneColorsProperty = Register(nameof(ZoneColors), typeof(IReadOnlyDictionary<string, IReadOnlyList<Color>>), null, previewOnly: true);
    public static readonly DependencyProperty ZoneNamesProperty = Register(nameof(ZoneNames), typeof(IReadOnlyDictionary<string, string>), null);
    public static readonly DependencyProperty ShowCalloutsProperty = Register(nameof(ShowCallouts), typeof(bool), true);
    public static readonly DependencyProperty ShowConnectorsProperty = Register(nameof(ShowConnectors), typeof(bool), true);
    public static readonly DependencyProperty ShowPreviewProperty = Register(nameof(ShowPreview), typeof(bool), true, previewOnly: true);
    public static readonly DependencyProperty SelectedItemIdProperty = Register(nameof(SelectedItemId), typeof(string), null, selectionOnly: true);
    public static readonly DependencyProperty PreviewDescriptionProperty = Register(nameof(PreviewDescription), typeof(string), null, previewOnly: true);

    private readonly Viewbox _viewbox;

    // What PaintPreview drew last, for RefreshPreview: each light's brush (index -1: a zone's area) and each zone's light count.
    private readonly List<(string Zone, int Index, SolidColorBrush Brush)> _previewBrushes = [];
    private readonly Dictionary<string, int> _paintedCounts = new(StringComparer.Ordinal);
    private bool _previewPainted;
    private readonly Canvas _stage;
    private readonly Image _image;
    private readonly PreviewLayer _preview;
    private readonly Canvas _labels;
    private readonly List<(DeviceArtLabel Label, Polyline Leader, Ellipse Dot)> _items = [];
    private Rect _artRect;
    private CancellationTokenSource? _imageCts;
    private bool _loaded;

    public DeviceArt()
    {
        IsTabStop = false;
        _image = new Image { Stretch = Stretch.Uniform };
        AutomationProperties.SetAccessibilityView(_image, AccessibilityView.Raw);
        _preview = new PreviewLayer { IsHitTestVisible = false };
        _labels = new Canvas();
        _stage = new Canvas();
        _stage.Children.Add(_image);
        _stage.Children.Add(_preview);
        _stage.Children.Add(_labels);
        // One tab stop into the picture; arrows move between labels (OnStageKeyDown).
        _stage.TabFocusNavigation = KeyboardNavigationMode.Once;
        _stage.KeyDown += OnStageKeyDown;
        _viewbox = new Viewbox { Child = _stage, Stretch = Stretch.Uniform, StretchDirection = StretchDirection.DownOnly };
        Content = _viewbox;

        Loaded += (_, _) =>
        {
            _loaded = true;
            if (XamlRoot is not null)
            {
                XamlRoot.Changed += OnXamlRootChanged;
            }
            Rebuild();
            LoadImage();
        };
        Unloaded += (_, _) =>
        {
            _loaded = false;
            if (XamlRoot is not null)
            {
                XamlRoot.Changed -= OnXamlRootChanged;
            }
            _imageCts?.Cancel();
        };
        ActualThemeChanged += (_, _) =>
        {
            Rebuild();
            LoadImage();
        };
    }

    /// <summary>Raised when a label is invoked. The page usually selects the matching row and moves focus to it.</summary>
    public event EventHandler<DeviceArtItemEventArgs>? ItemInvoked;

    public CatalogDevice? Device { get => (CatalogDevice?)GetValue(DeviceProperty); set => SetValue(DeviceProperty, value); }

    /// <summary>The catalog to draw from; <see cref="CatalogService.Shared"/> when null.</summary>
    public CatalogService? Catalog { get => (CatalogService?)GetValue(CatalogProperty); set => SetValue(CatalogProperty, value); }

    public CatalogImageRole Role { get => (CatalogImageRole)GetValue(RoleProperty); set => SetValue(RoleProperty, value); }

    /// <summary>Height of the image box in DIPs (the control scales down, never up, to fit its width).</summary>
    public double ArtHeight { get => (double)GetValue(ArtHeightProperty); set => SetValue(ArtHeightProperty, value); }

    /// <summary>Width of the label column on each side that has labels.</summary>
    public double LabelWidth { get => (double)GetValue(LabelWidthProperty); set => SetValue(LabelWidthProperty, value); }

    public IReadOnlyDictionary<string, string?>? CalloutValues { get => (IReadOnlyDictionary<string, string?>?)GetValue(CalloutValuesProperty); set => SetValue(CalloutValuesProperty, value); }

    public IReadOnlyDictionary<string, string?>? ConnectorValues { get => (IReadOnlyDictionary<string, string?>?)GetValue(ConnectorValuesProperty); set => SetValue(ConnectorValuesProperty, value); }

    public IReadOnlyDictionary<string, IReadOnlyList<Color>>? ZoneColors { get => (IReadOnlyDictionary<string, IReadOnlyList<Color>>?)GetValue(ZoneColorsProperty); set => SetValue(ZoneColorsProperty, value); }

    public IReadOnlyDictionary<string, string>? ZoneNames { get => (IReadOnlyDictionary<string, string>?)GetValue(ZoneNamesProperty); set => SetValue(ZoneNamesProperty, value); }

    public bool ShowCallouts { get => (bool)GetValue(ShowCalloutsProperty); set => SetValue(ShowCalloutsProperty, value); }

    public bool ShowConnectors { get => (bool)GetValue(ShowConnectorsProperty); set => SetValue(ShowConnectorsProperty, value); }

    public bool ShowPreview { get => (bool)GetValue(ShowPreviewProperty); set => SetValue(ShowPreviewProperty, value); }

    /// <summary>The highlighted label (callout or connector id); its leader is drawn in the accent colour.</summary>
    public string? SelectedItemId { get => (string?)GetValue(SelectedItemIdProperty); set => SetValue(SelectedItemIdProperty, value); }

    /// <summary>Text alternative for the light preview ("60 lights, soft white"); the preview is skipped by screen readers without one.</summary>
    public string? PreviewDescription { get => (string?)GetValue(PreviewDescriptionProperty); set => SetValue(PreviewDescriptionProperty, value); }

    /// <summary>The visible labels in keyboard order (for tests and pages that move focus into the picture).</summary>
    public IReadOnlyList<DeviceArtLabel> Labels => _items.Select(i => i.Label).ToList();

    /// <summary>Move keyboard focus to the label with <paramref name="id"/>.</summary>
    public bool FocusItem(string id) =>
        _items.FirstOrDefault(i => i.Label.ItemId == id).Label?.Focus(FocusState.Programmatic) ?? false;

    private CatalogService ActiveCatalog => Catalog ?? CatalogService.Shared;

    private static DependencyProperty Register(string name, Type type, object? def, bool image = false, bool previewOnly = false, bool selectionOnly = false) =>
        DependencyProperty.Register(name, type, typeof(DeviceArt), new PropertyMetadata(def, (d, _) =>
        {
            var art = (DeviceArt)d;
            if (!art._loaded)
            {
                return;
            }
            if (selectionOnly)
            {
                art.PaintSelection();
            }
            else if (previewOnly)
            {
                art.PaintPreview();
            }
            else
            {
                art.Rebuild();
            }
            if (image)
            {
                art.LoadImage();
            }
        }));

    private void OnXamlRootChanged(XamlRoot sender, XamlRootChangedEventArgs args)
    {
        // Display scale changed (moved to another monitor): fetch the image at the new pixel size.
        if (Math.Abs(sender.RasterizationScale - _lastScale) > 0.01)
        {
            LoadImage();
        }
    }

    private double _lastScale;

    private async void LoadImage()
    {
        _imageCts?.Cancel();
        if (Device is not { } device || !_loaded)
        {
            _image.Source = null;
            return;
        }
        var cts = _imageCts = new CancellationTokenSource();
        _lastScale = XamlRoot?.RasterizationScale ?? 1;
        try
        {
            var source = await ActiveCatalog.GetImageAsync(device, Role, ArtStyles.For(this), ArtHeight, _lastScale, cts.Token);
            if (!cts.IsCancellationRequested)
            {
                _image.Source = source;
            }
        }
        catch (OperationCanceledException)
        {
        }
        catch (Exception ex)
        {
            AppLog.Error("Loading a device picture", ex);
        }
        finally
        {
            if (ReferenceEquals(_imageCts, cts))
            {
                _imageCts = null;
            }
            cts.Dispose();
        }
    }

    /// <summary>Lay out the stage: image box, label columns, leaders, preview.</summary>
    private void Rebuild()
    {
        _labels.Children.Clear();
        _items.Clear();
        var device = Device;
        if (device is null)
        {
            _stage.Width = _stage.Height = 0;
            _preview.Children.Clear();
            return;
        }

        var aspect = device.AspectFor(Role);
        var artH = Math.Max(16, ArtHeight);
        var artW = artH * aspect;
        var specs = VisibleItems(device).ToList();
        var leftW = specs.Any(s => s.Side == "left") ? LabelWidth + Gap : 0;
        var rightW = specs.Any(s => s.Side == "right") ? LabelWidth + Gap : 0;
        var topH = specs.Any(s => s.Side == "top") ? LabelHeight + Gap : 0;
        var bottomH = specs.Any(s => s.Side == "bottom") ? LabelHeight + Gap : 0;
        _artRect = new Rect(leftW, topH, artW, artH);
        _stage.Width = leftW + artW + rightW;
        _stage.Height = topH + artH + bottomH;
        Place(_image, _artRect);
        _image.Width = artW;
        _image.Height = artH;
        Place(_preview, _artRect);
        _preview.Width = artW;
        _preview.Height = artH;

        var leaderBrush = Brush(Res.Brush.Leader);
        var dotBrush = Brush(Res.Brush.TextSecondary);
        var placed = new List<(Spec Spec, DeviceArtLabel Label, Point Anchor)>();
        foreach (var spec in specs)
        {
            var label = new DeviceArtLabel(spec.Kind, spec.Id, spec.Title, spec.Value, spec.Binds, spec.Zone)
            {
                Width = spec.Side is "left" or "right" ? LabelWidth : double.NaN,
                MaxWidth = LabelWidth,
                TextAlignmentRight = spec.Side == "left",
            };
            label.Click += (_, _) => OnLabelInvoked(label);
            label.GotFocus += (_, _) => SetValue(SelectedItemIdProperty, label.ItemId);
            label.Measure(new Size(LabelWidth, double.PositiveInfinity));
            var anchor = new Point(_artRect.X + spec.Anchor.X * artW, _artRect.Y + spec.Anchor.Y * artH);
            placed.Add((spec, label, anchor));
        }

        // Left and right columns: labels at their anchor's height, pushed apart so they never overlap.
        foreach (var side in new[] { "left", "right" })
        {
            var column = placed.Where(p => p.Spec.Side == side).OrderBy(p => p.Anchor.Y).ToList();
            var tops = SpreadAlong(column.Select(p => p.Anchor.Y - p.Label.DesiredSize.Height / 2).ToList(),
                column.Select(p => p.Label.DesiredSize.Height).ToList(), 0, _stage.Height);
            for (var i = 0; i < column.Count; i++)
            {
                var (_, label, anchor) = column[i];
                var x = side == "left" ? 0 : _artRect.Right + Gap;
                var y = tops[i];
                Canvas.SetLeft(label, x);
                Canvas.SetTop(label, y);
                var edgeX = side == "left" ? LabelWidth + 2 : _artRect.Right + Gap - 2;
                AddItem(label, anchor, [anchor, new Point(edgeX, y + label.DesiredSize.Height / 2)], leaderBrush, dotBrush);
            }
        }
        // Top and bottom rows: labels centred on their anchor, pushed apart horizontally.
        foreach (var side in new[] { "top", "bottom" })
        {
            var row = placed.Where(p => p.Spec.Side == side).OrderBy(p => p.Anchor.X).ToList();
            var lefts = SpreadAlong(row.Select(p => p.Anchor.X - p.Label.DesiredSize.Width / 2).ToList(),
                row.Select(p => p.Label.DesiredSize.Width).ToList(), 0, _stage.Width);
            for (var i = 0; i < row.Count; i++)
            {
                var (_, label, anchor) = row[i];
                var h = label.DesiredSize.Height;
                var y = side == "top" ? Math.Max(0, LabelHeight - h) : _artRect.Bottom + Gap;
                Canvas.SetLeft(label, lefts[i]);
                Canvas.SetTop(label, y);
                var edgeY = side == "top" ? y + h + 2 : y - 2;
                AddItem(label, anchor, [anchor, new Point(lefts[i] + label.DesiredSize.Width / 2, edgeY)], leaderBrush, dotBrush);
            }
        }

        // Keyboard order: reading order of the labels (top to bottom, then left to right).
        _items.Sort((a, b) =>
        {
            var ay = Canvas.GetTop(a.Label);
            var by = Canvas.GetTop(b.Label);
            return Math.Abs(ay - by) > 4 ? ay.CompareTo(by) : Canvas.GetLeft(a.Label).CompareTo(Canvas.GetLeft(b.Label));
        });
        // UI Automation reads children in tree order, so put the labels in the canvas in keyboard order too.
        foreach (var (label, _, _) in _items)
        {
            _labels.Children.Remove(label);
            _labels.Children.Add(label);
        }
        for (var i = 0; i < _items.Count; i++)
        {
            _items[i].Label.TabIndex = i;
            AutomationProperties.SetPositionInSet(_items[i].Label, i + 1);
            AutomationProperties.SetSizeOfSet(_items[i].Label, _items.Count);
        }
        PaintSelection();
        PaintPreview();
    }

    private void AddItem(DeviceArtLabel label, Point anchor, Point[] leaderPoints, Brush leader, Brush dot)
    {
        var line = new Polyline { Stroke = leader, StrokeThickness = 1, IsHitTestVisible = false };
        foreach (var p in leaderPoints)
        {
            line.Points.Add(p);
        }
        var marker = new Ellipse { Width = 5, Height = 5, Fill = dot, IsHitTestVisible = false };
        Canvas.SetLeft(marker, anchor.X - 2.5);
        Canvas.SetTop(marker, anchor.Y - 2.5);
        _labels.Children.Add(line);
        _labels.Children.Add(marker);
        _labels.Children.Add(label);
        _items.Add((label, line, marker));
    }

    /// <summary>Start positions for items of the given sizes, as close to the wanted ones as possible without overlap.</summary>
    private static List<double> SpreadAlong(List<double> wanted, List<double> sizes, double min, double max)
    {
        var pos = new List<double>(wanted);
        for (var i = 0; i < pos.Count; i++)
        {
            var floor = i == 0 ? min : pos[i - 1] + sizes[i - 1] + MinLabelSpacing;
            pos[i] = Math.Max(pos[i], floor);
        }
        // Pull back from the far end if the last one overflowed.
        for (var i = pos.Count - 1; i >= 0; i--)
        {
            var ceiling = i == pos.Count - 1 ? max - sizes[i] : pos[i + 1] - sizes[i] - MinLabelSpacing;
            pos[i] = Math.Max(min, Math.Min(pos[i], ceiling));
        }
        return pos;
    }

    private sealed record Spec(DeviceArtItemKind Kind, string Id, string Title, string? Value, Point Anchor, string Side, string? Binds, string? Zone);

    private IEnumerable<Spec> VisibleItems(CatalogDevice device)
    {
        if (ShowCallouts)
        {
            var values = CalloutValues;
            foreach (var c in device.Callouts)
            {
                string? value = null;
                if (c.Binds is { } binds)
                {
                    if (values is null || !values.TryGetValue(binds, out value))
                    {
                        continue; // the device does not have it
                    }
                }
                yield return new Spec(DeviceArtItemKind.Callout, c.Id, c.Label, value, ToPoint(c.Anchor), NormSide(c.Side), c.Binds, null);
            }
        }
        if (ShowConnectors)
        {
            foreach (var c in device.Connectors)
            {
                string? value = null;
                string title = c.Label;
                if (c.Zone is { } zone)
                {
                    var hasValue = TryGetCI<string?>(ConnectorValues, zone, out value);
                    var hasZone = hasValue || (ZoneColors?.Keys.Any(k => string.Equals(k, zone, StringComparison.OrdinalIgnoreCase)) ?? false);
                    if (!hasZone)
                    {
                        continue;
                    }
                    string? friendly = TryGetCI<string>(ZoneNames, zone, out var user) ? user : device.FriendlyZoneName(zone);
                    if (!string.IsNullOrEmpty(friendly))
                    {
                        title = friendly;
                        value = value is null ? $"{c.Label} connector" : $"{c.Label} connector · {value}";
                    }
                }
                yield return new Spec(DeviceArtItemKind.Connector, c.Id, title, value, ToPoint(c.Anchor), NormSide(c.Side), null, c.Zone);
            }
        }
    }

    private static bool TryGetCI<T>(IReadOnlyDictionary<string, T>? dict, string key, out T? value)
    {
        value = default;
        if (dict is null)
        {
            return false;
        }
        if (dict.TryGetValue(key, out value))
        {
            return true;
        }
        foreach (var kv in dict)
        {
            if (string.Equals(kv.Key, key, StringComparison.OrdinalIgnoreCase))
            {
                value = kv.Value;
                return true;
            }
        }
        return false;
    }

    private static string NormSide(string side) => side is "left" or "right" or "top" or "bottom" ? side : "right";

    private static Point ToPoint(double[] a) => a.Length >= 2
        ? new Point(double.IsFinite(a[0]) ? Math.Clamp(a[0], 0, 1) : 0, double.IsFinite(a[1]) ? Math.Clamp(a[1], 0, 1) : 0)
        : new Point(0, 0);

    private static void Place(FrameworkElement el, Rect r)
    {
        Canvas.SetLeft(el, r.X);
        Canvas.SetTop(el, r.Y);
    }

    private void PaintSelection()
    {
        var accent = Brush(Res.Brush.Accent);
        var leader = Brush(Res.Brush.Leader);
        foreach (var (label, line, _) in _items)
        {
            var on = label.ItemId == SelectedItemId;
            line.Stroke = on ? accent : leader;
            line.StrokeThickness = on ? 1.5 : 1;
            label.IsHighlighted = on;
        }
    }

    /// <summary>
    /// Repaint the lights after the caller changed the colours inside the current <see cref="ZoneColors"/> (a frame
    /// whose arrays are reused, which a property change cannot see). When the zones and light counts are the ones last
    /// drawn, only the colours change; otherwise the lights are drawn again.
    /// </summary>
    public void RefreshPreview()
    {
        if (!_loaded)
        {
            return;
        }
        var zones = ZoneColors;
        if (!_previewPainted || zones is null || !SameZones(zones))
        {
            PaintPreview();
            return;
        }
        foreach (var (zone, index, brush) in _previewBrushes)
        {
            var colors = zones[zone];
            brush.Color = index < 0 ? Average(colors) : colors[Math.Min(index, colors.Count - 1)];
        }
    }

    private bool SameZones(IReadOnlyDictionary<string, IReadOnlyList<Color>> zones)
    {
        if (zones.Count != _paintedCounts.Count)
        {
            return false;
        }
        foreach (var (zone, colors) in zones)
        {
            if (!_paintedCounts.TryGetValue(zone, out var count) || count != (colors?.Count ?? 0))
            {
                return false;
            }
        }
        return true;
    }

    /// <summary>Draw the lights: dots for <c>points</c>/<c>path</c> layouts, a soft rectangle for <c>area</c>.</summary>
    private void PaintPreview()
    {
        _preview.Children.Clear();
        _previewBrushes.Clear();
        _paintedCounts.Clear();
        _previewPainted = false;
        var device = Device;
        var zones = ZoneColors;
        ToolTipService.SetToolTip(_image, null);
        _preview.Description = null;
        if (device is null || zones is null || zones.Count == 0 || !ShowPreview || _artRect.Width <= 0)
        {
            return;
        }
        foreach (var (zoneName, colors) in zones)
        {
            _paintedCounts[zoneName] = colors?.Count ?? 0;
        }
        _previewPainted = true;
        var w = _artRect.Width;
        var h = _artRect.Height;
        var aspect = w / h;
        var stroke = Brush(Res.Brush.LedStroke);
        foreach (var (zoneName, colors) in zones)
        {
            if (colors is null || colors.Count == 0 || device.LayoutFor(zoneName)?.Layout is not { } layout)
            {
                continue;
            }
            if (DeviceArtLayout.Area(layout) is { } area)
            {
                var fill = new SolidColorBrush(Average(colors));
                _previewBrushes.Add((zoneName, -1, fill));
                var rect = new Rectangle
                {
                    Width = Math.Max(2, area.Width * w),
                    Height = Math.Max(2, area.Height * h),
                    RadiusX = Math.Min(area.Width * w, area.Height * h) / 2,
                    RadiusY = Math.Min(area.Width * w, area.Height * h) / 2,
                    Fill = fill,
                    Stroke = stroke,
                    StrokeThickness = 1,
                };
                Canvas.SetLeft(rect, area.X * w);
                Canvas.SetTop(rect, area.Y * h);
                _preview.Children.Add(rect);
                continue;
            }
            var points = DeviceArtLayout.LedPositions(layout, colors.Count);
            if (points.Count == 0)
            {
                continue;
            }
            var pitch = DeviceArtLayout.Pitch(points, aspect) * h;
            var size = Math.Clamp(pitch * 0.8, 2.5, 9);
            for (var i = 0; i < points.Count; i++)
            {
                var fill = new SolidColorBrush(colors[Math.Min(i, colors.Count - 1)]);
                _previewBrushes.Add((zoneName, i, fill));
                var dot = new Ellipse
                {
                    Width = size,
                    Height = size,
                    Fill = fill,
                    Stroke = stroke,
                    StrokeThickness = size > 4 ? 1 : 0,
                };
                Canvas.SetLeft(dot, points[i].X * w - size / 2);
                Canvas.SetTop(dot, points[i].Y * h - size / 2);
                _preview.Children.Add(dot);
            }
        }
        if (_preview.Children.Count > 0)
        {
            // An approximation drawn by the app from the desired state, not a read-back (design D7).
            ToolTipService.SetToolTip(_image, "Preview");
            _preview.Description = PreviewDescription;
        }
    }

    private static Color Average(IReadOnlyList<Color> colors)
    {
        double r = 0, g = 0, b = 0;
        foreach (var c in colors)
        {
            r += c.R;
            g += c.G;
            b += c.B;
        }
        var n = colors.Count;
        return Color.FromArgb(255, (byte)(r / n), (byte)(g / n), (byte)(b / n));
    }

    private void OnLabelInvoked(DeviceArtLabel label)
    {
        SelectedItemId = label.ItemId;
        ItemInvoked?.Invoke(this, new DeviceArtItemEventArgs(label.Kind, label.ItemId, label.Binds, label.Zone));
    }

    private void OnStageKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (_items.Count == 0)
        {
            return;
        }
        var focused = FocusManager.GetFocusedElement(XamlRoot) as DeviceArtLabel;
        var index = focused is null ? -1 : _items.FindIndex(i => ReferenceEquals(i.Label, focused));
        int? next = e.Key switch
        {
            VirtualKey.Down or VirtualKey.Right => Math.Min(index + 1, _items.Count - 1),
            VirtualKey.Up or VirtualKey.Left => Math.Max(index - 1, 0),
            VirtualKey.Home => 0,
            VirtualKey.End => _items.Count - 1,
            _ => null,
        };
        if (next is { } n)
        {
            _items[n].Label.Focus(FocusState.Keyboard);
            e.Handled = true;
        }
    }

    /// <summary>A theme brush resolved for this element's current theme (high contrast first).</summary>
    private Brush Brush(string key)
    {
        var resources = Application.Current.Resources;
        var theme = ArtStyles.HighContrast ? "HighContrast" : ActualTheme == ElementTheme.Dark ? "Dark" : "Light";
        foreach (var dict in resources.MergedDictionaries.Append(resources))
        {
            if (dict.ThemeDictionaries.TryGetValue(theme, out var td) && td is ResourceDictionary rd && rd.TryGetValue(key, out var v) && v is Brush b)
            {
                return b;
            }
        }
        return resources.TryGetValue(key, out var any) && any is Brush fallback ? fallback : new SolidColorBrush(Microsoft.UI.Colors.Gray);
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new DeviceArtPeer(this);

    private sealed partial class DeviceArtPeer(DeviceArt owner) : FrameworkElementAutomationPeer(owner)
    {
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Group;

        protected override string GetClassNameCore() => nameof(DeviceArt);

        protected override string GetLocalizedControlTypeCore() => "device picture";

        protected override string GetNameCore() =>
            base.GetNameCore() is { Length: > 0 } n ? n : ((DeviceArt)Owner).Device?.DisplayName ?? "";
    }

    /// <summary>The preview canvas; an image for UI Automation when it has a description.</summary>
    private sealed partial class PreviewLayer : Canvas
    {
        private string? _description;

        public string? Description
        {
            get => _description;
            set
            {
                _description = value;
                AutomationProperties.SetName(this, value ?? "");
                AutomationProperties.SetAccessibilityView(this, string.IsNullOrEmpty(value) ? AccessibilityView.Raw : AccessibilityView.Content);
            }
        }

        protected override AutomationPeer OnCreateAutomationPeer() => new PreviewPeer(this);

        private sealed partial class PreviewPeer(PreviewLayer owner) : FrameworkElementAutomationPeer(owner)
        {
            protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Image;

            protected override string GetClassNameCore() => "DeviceArtPreview";

            // No "preview" control type: the name already starts with "Preview: …" (Axe rule
            // NameExcludesLocalizedControlType), so it stays a plain image.

            protected override IList<AutomationPeer>? GetChildrenCore() => null;
        }
    }
}

/// <summary>
/// One label on a <see cref="DeviceArt"/>: a flat button with a title and an optional value line. UI Automation sees
/// a button (Invoke) named "<c>Title, Value</c>" that also exposes the value through the Value pattern (read-only).
/// </summary>
public sealed partial class DeviceArtLabel : Button
{
    private readonly TextBlock _title;
    private readonly TextBlock _value;
    private readonly Border _shell;

    internal DeviceArtLabel(DeviceArtItemKind kind, string id, string title, string? value, string? binds, string? zone)
    {
        Kind = kind;
        ItemId = id;
        Title = title;
        Value = value;
        Binds = binds;
        Zone = zone;
        _title = new TextBlock { Text = title, FontSize = 13, TextWrapping = TextWrapping.Wrap };
        _value = new TextBlock { Text = value ?? "", FontSize = 12, TextWrapping = TextWrapping.Wrap, Visibility = string.IsNullOrEmpty(value) ? Visibility.Collapsed : Visibility.Visible };
        var stack = new StackPanel { Spacing = 0 };
        stack.Children.Add(_title);
        stack.Children.Add(_value);
        _shell = new Border { Child = stack, CornerRadius = new CornerRadius(5), Padding = new Thickness(6, 3, 6, 4) };
        Content = _shell;
        Padding = new Thickness(0);
        MinHeight = 0;
        MinWidth = 0;
        BorderThickness = new Thickness(0);
        Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent);
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        UseSystemFocusVisuals = true;
        AutomationProperties.SetName(this, string.IsNullOrEmpty(value) ? title : $"{title}, {value}");
        ToolTipService.SetToolTip(this, AutomationProperties.GetName(this));
        // Plain look: no button chrome; the template still gives focus visuals and pointer states.
        Style = Application.Current.Resources.TryGetValue(Res.Style.DeviceArtLabel, out var s) ? s as Style : null;
        ActualThemeChanged += (_, _) => Paint();
        Loaded += (_, _) => Paint();
    }

    public DeviceArtItemKind Kind { get; }
    public string ItemId { get; }
    public string Title { get; }
    public string? Value { get; }
    public string? Binds { get; }
    public string? Zone { get; }

    internal bool TextAlignmentRight
    {
        set
        {
            var a = value ? TextAlignment.Right : TextAlignment.Left;
            _title.TextAlignment = a;
            _value.TextAlignment = a;
        }
    }

    private bool _highlighted;

    /// <summary>The selected label gets the soft accent background, like the design sample.</summary>
    internal bool IsHighlighted
    {
        get => _highlighted;
        set
        {
            _highlighted = value;
            Paint();
        }
    }

    private void Paint()
    {
        _shell.Background = _highlighted ? Lookup(Res.Brush.AccentSoft) : null;
        _title.Foreground = Lookup(_highlighted ? Res.Brush.TextPrimary : Res.Brush.TextSecondary);
        _value.Foreground = Lookup(Res.Brush.TextTertiary);
        if (ArtStyles.HighContrast && _highlighted)
        {
            _shell.BorderBrush = Lookup(Res.Brush.Accent);
            _shell.BorderThickness = new Thickness(1);
        }
        else
        {
            _shell.BorderThickness = new Thickness(0);
        }
    }

    private Brush? Lookup(string key)
    {
        var resources = Application.Current.Resources;
        var theme = ArtStyles.HighContrast ? "HighContrast" : ActualTheme == ElementTheme.Dark ? "Dark" : "Light";
        foreach (var dict in resources.MergedDictionaries.Append(resources))
        {
            if (dict.ThemeDictionaries.TryGetValue(theme, out var td) && td is ResourceDictionary rd && rd.TryGetValue(key, out var v) && v is Brush b)
            {
                return b;
            }
        }
        return null;
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new LabelPeer(this);

    private sealed partial class LabelPeer(DeviceArtLabel owner) : ButtonAutomationPeer(owner), Microsoft.UI.Xaml.Automation.Provider.IValueProvider
    {
        private DeviceArtLabel Label => (DeviceArtLabel)Owner;

        protected override object? GetPatternCore(PatternInterface patternInterface) =>
            patternInterface == PatternInterface.Value && !string.IsNullOrEmpty(Label.Value) ? this : base.GetPatternCore(patternInterface);

        protected override string GetClassNameCore() => nameof(DeviceArtLabel);

        protected override string GetLocalizedControlTypeCore() =>
            Label.Kind == DeviceArtItemKind.Connector ? "connector" : "button";

        public bool IsReadOnly => true;

        string Microsoft.UI.Xaml.Automation.Provider.IValueProvider.Value => Label.Value ?? "";

        public void SetValue(string value) => throw new InvalidOperationException("The value is read-only here.");
    }
}
