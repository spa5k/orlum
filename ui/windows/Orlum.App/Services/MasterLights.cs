// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>
/// The master lights switch (design D4; Home task 4.1, reused by the Lighting page 4.7). Off remembers every lit
/// device's source and brightness (and the current profile) in the UI settings, then calls <c>state.off</c> for
/// <c>all</c>. On loads the remembered profile when there was one, otherwise puts each device's remembered source back
/// with <c>state.set_*</c>; with nothing remembered it turns the lights on in warm white.
/// </summary>
public static class MasterLights
{
    private const string DefaultColor = "#fff1dc";
    private const float DefaultBrightness = 0.7f;

    /// <summary>Devices with lights.</summary>
    public static IEnumerable<DeviceItem> LightingDevices => App.Store.Devices.Where(d => d.Zones.Count > 0);

    /// <summary>The switch is offered only when some device has lights.</summary>
    public static bool IsAvailable => LightingDevices.Any();

    /// <summary>On when any lighting device is not off (a device Orlum never set shows its own lights).</summary>
    public static bool IsOn => LightingDevices.Any(d => d.Source is not OffSource);

    /// <summary>
    /// What a page's master switch does: turn every light on or off. Daemon errors are shown by
    /// <see cref="TurnOnAsync"/>/<see cref="TurnOffAsync"/>; anything unexpected is logged and shown here, so the
    /// caller (an <c>async void</c> handler) only has to re-enable its switch in a <c>finally</c>.
    /// </summary>
    public static async Task SetAllAsync(bool on)
    {
        try
        {
            if (on)
            {
                await TurnOnAsync();
            }
            else
            {
                await TurnOffAsync();
            }
        }
        catch (Exception ex)
        {
            AppLog.Error(on ? "Lights on" : "Lights off", ex);
            App.Shell.ShowMessage(Microsoft.UI.Xaml.Controls.InfoBarSeverity.Error,
                on ? "Couldn't turn the lights on" : "Couldn't turn the lights off", ex.Message);
        }
    }

    /// <summary>Remember the lighting, then turn every light off.</summary>
    public static async Task TurnOffAsync()
    {
        var devices = LightingDevices
            .Where(d => d.Source is not null and not OffSource)
            .ToDictionary(d => d.Id, d => new RememberedDeviceLighting { Source = d.Source, Brightness = d.Brightness }, StringComparer.Ordinal);
        if (devices.Count > 0 || App.Store.ActiveProfile is not null)
        {
            App.Settings.SetRememberedLighting(new RememberedLighting { ActiveProfile = App.Store.ActiveProfile, Devices = devices });
        }
        try
        {
            var r = await App.Connection.RequireClient().OffAsync("all");
            App.Shell.ReportMutation(r, "Lights off");
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError("Couldn't turn the lights off", ex);
        }
    }

    /// <summary>Put the remembered lighting back (or warm white when nothing is remembered).</summary>
    public static async Task TurnOnAsync()
    {
        var remembered = App.Settings.Current.RememberedLighting;
        try
        {
            var client = App.Connection.RequireClient();
            if (remembered?.ActiveProfile is { } profile && App.Store.Profiles.Any(p => p.Name == profile))
            {
                App.Shell.ReportMutation(await client.LoadProfileAsync(profile), "Lights on");
            }
            else if (remembered is { Devices.Count: > 0 })
            {
                foreach (var (id, look) in remembered.Devices)
                {
                    if (App.Store.FindDevice(id) is not { } device)
                    {
                        continue;
                    }
                    await RestoreAsync(client, device, look);
                }
            }
            else
            {
                App.Shell.ReportMutation(await client.SetColorAsync("all", DefaultColor, DefaultBrightness), "Lights on");
            }
            App.Settings.SetRememberedLighting(null);
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError("Couldn't turn the lights on", ex);
        }
    }

    private static async Task RestoreAsync(OrlumClient client, DeviceItem device, RememberedDeviceLighting look)
    {
        if (await ApplyLookAsync(client, device, look.Source, look.Brightness) is { } r)
        {
            App.Shell.ReportMutation(r, "Lights on");
        }
    }

    /// <summary>
    /// Show <paramref name="source"/> on <paramref name="device"/> at <paramref name="brightness"/> (a colour, an effect
    /// with its settings, or a built-in effect). Null when there is nothing to apply.
    /// </summary>
    public static async Task<MutationResult?> ApplyLookAsync(OrlumClient client, DeviceItem device, Source? source, float brightness)
    {
        MutationResult? r = null;
        switch (source)
        {
            case StaticSource s when s.Colors.Count > 0:
                if (s.Colors.Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1)
                {
                    r = await client.SetColorAsync(device.Id, s.Colors[0], brightness);
                }
                else
                {
                    // One call sets one colour: each zone gets its most used one, then the lights that differ (by name).
                    var leds = (await client.GetDeviceAsync(device.Id)).ZoneLeds;
                    foreach (var z in device.Zones)
                    {
                        if (DevicePreview.StaticZoneColors(device.Zones, s, z.Name) is not { Count: > 0 } colors)
                        {
                            continue;
                        }
                        var byColour = colors.Select((hex, led) => (Hex: hex.ToLowerInvariant(), Led: led))
                            .GroupBy(c => c.Hex, c => c.Led).OrderByDescending(g => g.Count()).ToList();
                        r = await client.SetColorAsync($"zone:{device.Id}/{z.Name}", byColour[0].Key, brightness);
                        var names = leds.FirstOrDefault(l => l.Zone == z.Name)?.Leds ?? [];
                        foreach (var group in byColour.Skip(1).Where(g => g.All(led => led < names.Count)))
                        {
                            r = await client.SetColorAsync(string.Join(",", group.Select(led => LedSelectors.Led(device.Id, z.Name, names[led].Name))), group.Key, brightness);
                        }
                    }
                }
                break;
            case EffectSource e:
                r = await client.SetEffectAsync(device.Id, e.EffectId,
                    e.Params.ToDictionary(kv => kv.Key, kv => (object?)kv.Value, StringComparer.Ordinal), brightness);
                break;
            case HardwareModeSource h:
                r = await client.SetModeAsync(device.Id, h.ModeName, h.Params);
                break;
        }
        return r;
    }

    // Each device's look before its own switch turned it off (Home), for this app session.
    private static readonly Dictionary<string, (Source Source, float Brightness)> s_deviceBeforeOff = new(StringComparer.Ordinal);

    /// <summary>Turn one device's lights off (remembering its look) or back on (that look, else warm white).</summary>
    public static async Task SetDeviceOnAsync(DeviceItem device, bool on)
    {
        try
        {
            var client = App.Connection.RequireClient();
            MutationResult? r;
            if (!on)
            {
                if (device.Source is { } src and not OffSource)
                {
                    s_deviceBeforeOff[device.Id] = (src, device.Brightness);
                }
                r = await client.OffAsync(device.Id);
            }
            else if (s_deviceBeforeOff.Remove(device.Id, out var before))
            {
                r = await ApplyLookAsync(client, device, before.Source, before.Brightness)
                    ?? await client.SetColorAsync(device.Id, DefaultColor, DefaultBrightness);
            }
            else
            {
                r = await client.SetColorAsync(device.Id, DefaultColor, DefaultBrightness);
            }
            App.Shell.ReportMutation(r, on ? $"{device.Name} on" : $"{device.Name} off");
            App.Shell.Announce(on ? $"{device.Name} lights on" : $"{device.Name} lights off");
        }
        catch (OrlumException ex)
        {
            App.Shell.ShowError(on ? $"Couldn't turn on {device.Name}" : $"Couldn't turn off {device.Name}", ex);
        }
    }
}
