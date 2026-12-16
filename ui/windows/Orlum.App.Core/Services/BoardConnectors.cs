// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>
/// What the motherboard page says and may do for one light connector (a zone of a motherboard, cooler or fan
/// controller). The service takes a colour for one zone but plays effects and built-in effects only on whole devices,
/// and a colour for one zone turns the other zones black unless the device already shows colours. So a connector gets
/// its own switch and colour only while the whole device shows colours (or is off).
/// </summary>
public static class BoardConnectors
{
    /// <summary>"60 lights", "1 light".</summary>
    public static string LightCount(int count) =>
        count == 1 ? "1 light" : string.Create(CultureInfo.CurrentCulture, $"{count} lights");

    /// <summary>
    /// The line under a connector's name: where it is on the board when its name doesn't say so already, and how many
    /// lights it drives ("JARGB 1 connector · 60 lights", or just "60 lights").
    /// </summary>
    /// <param name="label">The catalog's printed connector name, null when the board is not known.</param>
    /// <param name="name">The name shown for the connector.</param>
    /// <param name="lights">Its light count.</param>
    public static string Description(string? label, string name, int lights) =>
        string.IsNullOrWhiteSpace(label) || string.Equals(label, name, StringComparison.OrdinalIgnoreCase)
            ? LightCount(lights)
            : $"{label} connector · {LightCount(lights)}";

    /// <summary><c>zone:&lt;id&gt;/&lt;zone&gt;</c> with the selector grammar's quoting.</summary>
    public static string ZoneSelector(string deviceId, string zone) => $"zone:{deviceId}/{LedSelectors.Quote(zone, slash: true)}";

    /// <summary>
    /// True when one connector can be switched or coloured without changing the others: the device shows colours or
    /// is off. While an effect plays (Orlum's or the device's own), or another app or nobody set the lights, a colour
    /// for one zone would turn the other zones off.
    /// </summary>
    public static bool CanSetAlone(Source? source) => source is StaticSource or OffSource;

    /// <summary>
    /// One colour per zone of a look made of colours, for putting it back zone by zone (after lighting up one
    /// connector to find it). Null when the look can't be put back that way: not colours, or a zone with several.
    /// </summary>
    public static Dictionary<string, string>? ColourPerZone(IReadOnlyList<ZoneSummary> zones, Source? source)
    {
        if (source is not StaticSource)
        {
            return null;
        }
        var result = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var z in zones)
        {
            var colours = DevicePreview.StaticZoneColors(zones, source, z.Name);
            if (colours is null || colours.Count == 0)
            {
                return null;
            }
            if (colours.Distinct(StringComparer.OrdinalIgnoreCase).Count() != 1)
            {
                return null;
            }
            result[z.Name] = colours[0];
        }
        return result;
    }

    /// <summary>
    /// True when the look can be put back exactly after a connector was lit up alone: off, an effect, a built-in
    /// effect, or one colour per zone. Not when another app or nobody set the lights (Orlum can't know that look).
    /// </summary>
    public static bool CanRestore(IReadOnlyList<ZoneSummary> zones, Source? source) => source switch
    {
        OffSource or EffectSource or HardwareModeSource => true,
        StaticSource => ColourPerZone(zones, source) is not null,
        _ => false,
    };
}
