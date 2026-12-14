// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
namespace Orlum.App.Models;

/// <summary>What the daemon reports about a device, for catalog resolution.</summary>
/// <param name="Bus">Bus from the device id (<c>hid</c>, <c>os</c>, <c>net</c>, <c>virtual</c>, …).</param>
/// <param name="Vid">4 hex digits.</param>
/// <param name="Pid">4 hex digits.</param>
/// <param name="Model">The device record's <c>model</c>, when the driver sets one.</param>
/// <param name="Kind">The daemon's device kind (wire name), when known.</param>
public sealed record CatalogQuery(string Bus, string Vid, string Pid, string? Model = null, string? Kind = null)
{
    /// <summary>
    /// Build a query from a device id <c>&lt;bus&gt;:&lt;vid&gt;:&lt;pid&gt;:&lt;discriminator&gt;</c>. An id that does not
    /// have that shape gives a query that can only match by kind.
    /// </summary>
    public static CatalogQuery FromDeviceId(string deviceId, string? model, string? kind)
    {
        var parts = deviceId.Split(':', 4);
        return parts.Length >= 3
            ? new CatalogQuery(parts[0], parts[1], parts[2], model, kind)
            : new CatalogQuery("", "", "", model, kind);
    }
}

/// <summary>One step of the fallback chain: the entry, the folder it came from, and why it is in the chain.</summary>
/// <param name="Reason"><c>entry</c>, <c>inherits</c>, <c>category</c> or <c>other</c> (as <c>dev catalog resolve</c> prints).</param>
public sealed record CatalogChainStep(CatalogEntry Entry, string EntryDir, string Root, string Reason);

/// <summary>
/// The catalog view of one live device: the chosen entry, the fallback chain (entry → inherited → category →
/// other), and the callouts, zones and connectors to draw. Produced by <c>CatalogService.Resolve</c>; pure data.
/// All positions are 0..1 in the hero image box.
/// </summary>
public sealed class CatalogDevice
{
    public CatalogDevice(CatalogMatchKind matchedBy, IReadOnlyList<CatalogChainStep> chain)
    {
        MatchedBy = matchedBy;
        Chain = chain;
        var first = chain.Count > 0 ? chain[0].Entry : new CatalogEntry { Id = "", DisplayName = "Device", Kind = "other" };
        // Fields the chosen entry leaves out come from the shape the app put in for its picture, else from the entry it
        // inherits (one level, docs/assets.md).
        var inherited = chain.Skip(1).FirstOrDefault(s => s.Reason == "shape")?.Entry
            ?? (chain.Count > 1 && chain[1].Reason == "inherits" ? chain[1].Entry : null);
        Entry = first;
        Callouts = first.Callouts ?? inherited?.Callouts ?? [];
        Connectors = first.Connectors ?? inherited?.Connectors ?? [];
        Zones = first.Zones ?? inherited?.Zones ?? [];
        Fans = first.Fans ?? inherited?.Fans;
        HeroAspect = ImageSet(CatalogImageRole.Hero)?.Set.Aspect is > 0 and var a ? a : 1;
        TileAspect = ImageSet(CatalogImageRole.Tile)?.Set.Aspect is > 0 and var t ? t : HeroAspect;
    }

    /// <summary>The chosen entry (<see cref="Chain"/>[0]).</summary>
    public CatalogEntry Entry { get; }

    public string EntryId => Entry.Id;
    public CatalogMatchKind MatchedBy { get; }
    public IReadOnlyList<CatalogChainStep> Chain { get; }

    public string DisplayName => Entry.DisplayName;
    public string ShortName => Entry.ShortName ?? Entry.DisplayName;
    public string? Vendor => Entry.Vendor;

    public IReadOnlyList<CatalogCallout> Callouts { get; }
    public IReadOnlyList<CatalogConnector> Connectors { get; }
    public IReadOnlyList<CatalogZone> Zones { get; }

    /// <summary>Number of fans, when the catalog knows it.</summary>
    public int? Fans { get; }

    /// <summary>
    /// The images of one chain step for <paramref name="role"/>: the drawing for this device's number of fans when the
    /// step has one, else its plain one.
    /// </summary>
    public CatalogImageSet? ImagesOf(CatalogChainStep step, CatalogImageRole role)
    {
        CatalogImages? byFans = null;
        if (Fans is { } n)
        {
            step.Entry.ImagesByFans?.TryGetValue(n.ToString(System.Globalization.CultureInfo.InvariantCulture), out byFans);
        }
        return Pick(byFans, role) ?? Pick(step.Entry.Images, role);

        static CatalogImageSet? Pick(CatalogImages? images, CatalogImageRole role) =>
            role == CatalogImageRole.Hero ? images?.Hero : images?.Tile;
    }

    /// <summary>Width / height of the hero image box (all coordinates are relative to it).</summary>
    public double HeroAspect { get; }
    public double TileAspect { get; }

    public double AspectFor(CatalogImageRole role) => role == CatalogImageRole.Hero ? HeroAspect : TileAspect;

    /// <summary>The first image set for <paramref name="role"/> along the chain, with the step that has it.</summary>
    public (CatalogImageSet Set, CatalogChainStep Step)? ImageSet(CatalogImageRole role)
    {
        foreach (var step in Chain)
        {
            if (ImagesOf(step, role) is { } set)
            {
                return (set, step);
            }
        }
        return null;
    }

    /// <summary>
    /// The layout for a daemon zone: a zone the entry names (case-insensitive), else the generic <c>*</c> layout,
    /// looked up along the chain so a preview always has somewhere to go.
    /// </summary>
    public CatalogZone? LayoutFor(string zoneName)
    {
        var named = Zones.FirstOrDefault(z => !z.IsGeneric && string.Equals(z.Zone, zoneName, StringComparison.OrdinalIgnoreCase));
        if (named?.Layout is not null)
        {
            return named;
        }
        if (Zones.FirstOrDefault(z => z.IsGeneric && z.Layout is not null) is { } own)
        {
            return own;
        }
        foreach (var step in Chain.Skip(1))
        {
            if (step.Entry.Zones?.FirstOrDefault(z => z.IsGeneric && z.Layout is not null) is { } g)
            {
                return g;
            }
        }
        return null;
    }

    /// <summary>The catalog's friendly name for a daemon zone, or null.</summary>
    public string? FriendlyZoneName(string zoneName) =>
        Zones.FirstOrDefault(z => !z.IsGeneric && string.Equals(z.Zone, zoneName, StringComparison.OrdinalIgnoreCase))?.FriendlyName;

    /// <summary>
    /// True when a callout's <c>binds</c> exists on the live device: <c>null</c> always; <c>zone:&lt;name&gt;</c> when
    /// the device has that zone; otherwise a property id equal to <c>binds</c> or starting with <c>binds.</c>.
    /// </summary>
    public static bool HasBinding(string? binds, IEnumerable<string> propertyIds, IEnumerable<string> zoneNames)
    {
        if (string.IsNullOrEmpty(binds))
        {
            return true;
        }
        if (binds.StartsWith("zone:", StringComparison.Ordinal))
        {
            var zone = binds[5..];
            return zoneNames.Any(z => string.Equals(z, zone, StringComparison.OrdinalIgnoreCase));
        }
        return propertyIds.Any(p => p == binds || p.StartsWith(binds + ".", StringComparison.Ordinal));
    }
}
