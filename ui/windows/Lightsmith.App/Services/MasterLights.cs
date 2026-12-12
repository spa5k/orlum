// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using Lightsmith.Client;

namespace Lightsmith.App.Services;

/// <summary>
/// The master lights switch (design D4; Home task 4.1, reused by the Lighting page 4.7). Off remembers every lit
/// device's source and brightness (and the current scene) in the UI settings, then calls <c>state.off</c> for
/// <c>all</c>. On loads the remembered scene when there was one, otherwise puts each device's remembered source back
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

    /// <summary>On when any lighting device is not off (a device Lightsmith never set shows its own lights).</summary>
    public static bool IsOn => LightingDevices.Any(d => d.Source is not OffSource);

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
        catch (LightsmithException ex)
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
            if (remembered?.ActiveProfile is { } scene && App.Store.Profiles.Any(p => p.Name == scene))
            {
                App.Shell.ReportMutation(await client.LoadProfileAsync(scene), "Lights on");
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
        catch (LightsmithException ex)
        {
            App.Shell.ShowError("Couldn't turn the lights on", ex);
        }
    }

    private static async Task RestoreAsync(LightsmithClient client, DeviceItem device, RememberedDeviceLighting look)
    {
        MutationResult? r = null;
        switch (look.Source)
        {
            case StaticSource s when s.Colors.Count > 0:
                if (s.Colors.Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1)
                {
                    r = await client.SetColorAsync(device.Id, s.Colors[0], look.Brightness);
                }
                else
                {
                    // Per-light colours: give each zone its first colour (set_color has one colour per call).
                    foreach (var z in device.Zones)
                    {
                        if (DevicePreview.StaticZoneColors(device.Zones, s, z.Name) is { Count: > 0 } zc)
                        {
                            r = await client.SetColorAsync($"zone:{device.Id}/{z.Name}", zc[0], look.Brightness);
                        }
                    }
                }
                break;
            case EffectSource e:
                r = await client.SetEffectAsync(device.Id, e.EffectId,
                    e.Params.ToDictionary(kv => kv.Key, kv => (object?)kv.Value, StringComparer.Ordinal), look.Brightness);
                break;
            case HardwareModeSource h:
                r = await client.SetModeAsync(device.Id, h.ModeName, h.Params);
                break;
        }
        if (r is not null)
        {
            App.Shell.ReportMutation(r, "Lights on");
        }
    }
}
