// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using Orlum.App.Models;
using Orlum.Client;
using Microsoft.UI;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace Orlum.App.Services;

/// <summary>
/// Observable view of one device for binding: summary fields, current desired state, and computed display
/// values. Owned and updated by <see cref="LightingStore"/> on the UI thread only.
/// </summary>
public sealed partial class DeviceItem : ObservableObject
{
    /// <summary>Neutral swatch for unmanaged / off / effects without a fixed colour.</summary>
    public static readonly Color NeutralSwatch = Color.FromArgb(255, 0x80, 0x80, 0x80);

    private DeviceSummary? _namedSummary;
    private string _name = "";

    public DeviceItem(DeviceSummary summary)
    {
        Id = summary.Id;
        Summary = summary;
        SwatchBrush = new SolidColorBrush(NeutralSwatch);
        UpdateSource(null, 1f);
    }

    /// <summary>Device id, e.g. <c>virtual:0000:0002:kbd0</c>. Stable for the item's lifetime.</summary>
    public string Id { get; }

    /// <summary>Latest summary from <c>devices.list</c> / <c>device.added</c> / <c>device.changed</c>.</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(Name), nameof(Kind), nameof(Vendor), nameof(Status), nameof(Hint), nameof(HasHint), nameof(Zones), nameof(Modes))]
    public partial DeviceSummary Summary { get; private set; }

    /// <summary>The name shown everywhere (<see cref="DeviceWording.FriendlyName"/>).</summary>
    public string Name
    {
        get
        {
            if (!ReferenceEquals(_namedSummary, Summary))
            {
                var known = CatalogService.Shared.ResolveDevice(Id, Summary.Model, Summary.Kind);
                var product = known.MatchedBy is CatalogMatchKind.Model or CatalogMatchKind.VidPid ? known.DisplayName : null;
                _name = DeviceWording.FriendlyName(DeviceWording.DisplayName(Summary.Name, Summary.Kind), product);
                _namedSummary = Summary;
            }
            return _name;
        }
    }

    public string Kind => Summary.Kind;
    public string Vendor => Summary.Vendor;
    public DeviceStatus Status => Summary.Status;
    public string? Hint => Summary.Hint;
    public bool HasHint => !string.IsNullOrEmpty(Summary.Hint);
    public IReadOnlyList<ZoneSummary> Zones => Summary.Zones;
    public IReadOnlyList<string> Modes => Summary.Modes;

    /// <summary>Desired source, null when the device is unmanaged (never targeted).</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsManaged))]
    public partial Source? Source { get; private set; }

    /// <summary>Desired brightness 0.0–1.0.</summary>
    [ObservableProperty]
    public partial float Brightness { get; private set; }

    /// <summary>Human-readable source, e.g. "Static #ff0000", "Effect rainbow-wave", "Off", "Not managed".</summary>
    [ObservableProperty]
    public partial string SourceText { get; private set; } = "";

    /// <summary>Representative colour of the current source (first static/mode/effect colour, black when off).</summary>
    [ObservableProperty]
    public partial Color SwatchColor { get; private set; }

    /// <summary>Same as <see cref="SwatchColor"/> as a brush (updated in place).</summary>
    public SolidColorBrush SwatchBrush { get; }

    /// <summary>True when the swatch is only indicative (animated effect or hardware mode without a fixed colour).</summary>
    [ObservableProperty]
    public partial bool SwatchIsDynamic { get; private set; }

    public bool IsManaged => Source is not null;

    internal void UpdateSummary(DeviceSummary summary) => Summary = summary;

    internal void UpdateStatus(DeviceStatus status)
    {
        if (Summary.Status != status)
        {
            Summary = Summary with { Status = status };
        }
    }

    internal void UpdateSource(Source? source, float brightness)
    {
        Source = source;
        Brightness = brightness;
        SourceText = source?.Describe() ?? "Not managed";
        var (color, dynamic) = ComputeSwatch(source);
        SwatchColor = color;
        SwatchIsDynamic = dynamic;
        SwatchBrush.Color = color;
    }

    private static (Color Color, bool Dynamic) ComputeSwatch(Source? source)
    {
        switch (source)
        {
            case null:
                return (NeutralSwatch, false);
            case OffSource:
                return (Colors.Black, false);
            case StaticSource s when s.Colors.Count > 0 && TryColor(s.Colors[0], out var c):
                return (c, false);
            case HardwareModeSource h when h.Params.Colors is { Count: > 0 } hc && TryColor(hc[0], out var c):
                return (c, true);
            case EffectSource e:
                if (e.Params.TryGetValue("color", out var ce) && ce.ValueKind == JsonValueKind.String && TryColor(ce.GetString(), out var c1))
                {
                    return (c1, true);
                }
                if (e.Params.TryGetValue("colors", out var cl) && cl.ValueKind == JsonValueKind.Array && cl.GetArrayLength() > 0
                    && TryColor(cl[0].GetString(), out var c2))
                {
                    return (c2, true);
                }
                return (NeutralSwatch, true);
            default:
                return (NeutralSwatch, true);
        }
    }

    private static bool TryColor(string? hex, out Color color)
    {
        if (ColorUtil.TryParseHex(hex, out var r, out var g, out var b))
        {
            color = Color.FromArgb(255, r, g, b);
            return true;
        }
        color = NeutralSwatch;
        return false;
    }
}
