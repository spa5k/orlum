// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;
using Microsoft.UI.Dispatching;

namespace Orlum.App.Views.DevicePanels;

/// <summary>One key's light: its zone, the light's name and its index in the zone.</summary>
internal sealed record KeyLight(string Zone, string Led, int ZoneIndex);

/// <summary>
/// Keyboards' lights by key id (add-per-key-lighting), from <c>devices.get</c> once per device and zone set. Null for a
/// keyboard whose light names are not known yet (they are fetched, then <c>onKnown</c> runs) or too few of which are keys.
/// </summary>
internal sealed class KeyboardKeyNames
{
    private sealed record Known(string Signature, Dictionary<string, KeyLight>? Keys);

    private readonly Dictionary<string, Known> _known = new(StringComparer.Ordinal);
    private readonly HashSet<string> _fetching = new(StringComparer.Ordinal);
    private readonly DispatcherQueue _dispatcher;
    private readonly Action<string> _onKnown;
    private readonly Func<CancellationToken> _token;

    /// <param name="onKnown">Called on the UI thread with the device id when a keyboard's keys became known.</param>
    /// <param name="token">The page's cancellation token, for the fetch.</param>
    public KeyboardKeyNames(DispatcherQueue dispatcher, Action<string> onKnown, Func<CancellationToken> token)
    {
        _dispatcher = dispatcher;
        _onKnown = onKnown;
        _token = token;
    }

    /// <summary>The keyboard's lights by key id, or null (not known yet, or not enough of them are keys).</summary>
    public Dictionary<string, KeyLight>? Get(DeviceItem device)
    {
        if (device.Zones.Count == 0)
        {
            return null;
        }
        var signature = string.Join(",", device.Zones.Select(z => $"{z.Name}:{z.LedCount}"));
        if (_known.TryGetValue(device.Id, out var known) && known.Signature == signature)
        {
            return known.Keys;
        }
        if (_fetching.Add(device.Id))
        {
            FetchAsync(device.Id, signature, device.Zones.ToList(), _token()).SafeFireAndForget("FetchKeyNames");
        }
        return null;
    }

    private async Task FetchAsync(string id, string signature, List<ZoneSummary> zones, CancellationToken ct)
    {
        Dictionary<string, KeyLight>? keys = null;
        try
        {
            var detail = await App.Connection.RequireClient().GetDeviceAsync(id, ct);
            keys = KeyMap(detail, zones);
        }
        catch (OperationCanceledException) when (ct.IsCancellationRequested)
        {
            _dispatcher.TryEnqueue(() => _fetching.Remove(id));
            return;
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"Keyboard key names for {id}: {ex.Message}");
        }
        _dispatcher.TryEnqueue(() =>
        {
            _fetching.Remove(id);
            _known[id] = new Known(signature, keys);
            if (keys is not null)
            {
                _onKnown(id);
            }
        });
    }

    private static Dictionary<string, KeyLight>? KeyMap(DeviceDetail detail, List<ZoneSummary> zones)
    {
        var drawable = Enum.GetValues<KeyboardForm>().SelectMany(KeyboardLayouts.Layout).SelectMany(k => k.Ids).ToHashSet(StringComparer.Ordinal);
        var map = new Dictionary<string, KeyLight>(StringComparer.Ordinal);
        foreach (var zone in zones)
        {
            if (detail.ZoneLeds.FirstOrDefault(z => z.Zone == zone.Name) is not { } leds)
            {
                continue;
            }
            for (var i = 0; i < leds.Leds.Count; i++)
            {
                map.TryAdd(KeyboardLayouts.Normalize(leds.Leds[i].Name), new KeyLight(zone.Name, leds.Leds[i].Name, i));
            }
        }
        return map.Keys.Count(drawable.Contains) >= KeyboardLayouts.MinRecognisedKeys ? map : null;
    }
}
