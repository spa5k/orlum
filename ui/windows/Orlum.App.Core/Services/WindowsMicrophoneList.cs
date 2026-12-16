// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text.RegularExpressions;
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>A recording device as Windows describes it.</summary>
/// <param name="EndpointId">Windows' id of the endpoint.</param>
/// <param name="Name">Windows' name ("Microphone (Razer Seiren V3 Mini)").</param>
/// <param name="HardwareId">Path of the device behind it (<c>{1}.USB\VID_1532&amp;PID_056A&amp;MI_00\…</c>).</param>
/// <param name="FormFactor">Windows' <c>EndpointFormFactor</c>.</param>
/// <param name="Container">The physical device it belongs to.</param>
public sealed record WindowsMicrophone(string EndpointId, string Name, string? HardwareId, uint FormFactor, Guid Container);

/// <summary>
/// Which Windows microphones Orlum lists as devices, and how. Volume and mute of a microphone belong to the signed-in
/// person's Windows session, so the app handles them itself; the service doesn't know these devices.
/// </summary>
public static partial class WindowsMicrophoneList
{
    /// <summary><c>EndpointFormFactor</c>: Microphone, Headset and Handset. Line in, S/PDIF and "Stereo Mix" are others.</summary>
    private static readonly uint[] Microphones = [4, 5, 6];

    /// <summary>The container of everything built into the PC, such as the motherboard's sound.</summary>
    private static readonly Guid ThisPc = new("00000000-0000-0000-ffff-ffffffffffff");

    /// <summary>What a Windows microphone can do. One list for all, so that equal devices compare equal.</summary>
    private static readonly IReadOnlyList<PropertySpec> Properties =
    [
        new()
        {
            Id = PropertyIds.MicMute,
            Group = PropertyGroup.Microphone,
            Label = "Microphone muted",
            Access = PropertyAccess.ReadWrite,
            Type = PropertyType.Bool,
        },
        new()
        {
            Id = PropertyIds.MicGain,
            Group = PropertyGroup.Microphone,
            Label = "Microphone level",
            Access = PropertyAccess.ReadWrite,
            Type = PropertyType.Number,
            Min = 0,
            Max = 100,
            Step = 1,
            Unit = PropertyUnit.Percent,
        },
    ];

    /// <summary>The same for a microphone that tells when its own mute button is used.</summary>
    private static readonly IReadOnlyList<PropertySpec> WithButton =
    [
        .. Properties,
        new()
        {
            Id = MuteButton.PropertyId,
            Group = PropertyGroup.Microphone,
            Label = "Muted on the microphone",
            Access = PropertyAccess.Read,
            Type = PropertyType.Bool,
        },
    ];

    /// <summary>
    /// The microphones to list: the ones plugged in by USB. Those built into the PC are left out, and so are those of a
    /// device the service lists already (<paramref name="serviceIds"/>), such as a headset with its own page. The id is
    /// made like the service's id of a device without a serial number.
    /// </summary>
    public static IReadOnlyList<(string EndpointId, DeviceSummary Device)> Build(
        IEnumerable<WindowsMicrophone> found, IEnumerable<string> serviceIds)
    {
        var taken = serviceIds
            .Select(id => id.Split(':'))
            .Where(p => p.Length >= 3)
            .Select(p => $"{p[1]}:{p[2]}")
            .ToHashSet(StringComparer.OrdinalIgnoreCase);
        var ids = new Dictionary<string, int>(StringComparer.Ordinal);
        var list = new List<(string, DeviceSummary)>();
        foreach (var mic in found.OrderBy(m => m.EndpointId, StringComparer.Ordinal))
        {
            if (!Microphones.Contains(mic.FormFactor) || mic.Container == ThisPc
                || UsbIdOf(mic) is not { } key || taken.Contains(key))
            {
                continue;
            }
            var id = $"hid:{key}:{mic.Container:D}";
            var nth = ids[id] = ids.GetValueOrDefault(id) + 1;
            list.Add((mic.EndpointId, new DeviceSummary
            {
                Id = nth == 1 ? id : $"{id}#{nth}",
                Kind = DeviceKinds.Microphone,
                Name = MicLevel.FriendlyName(mic.Name),
                Status = DeviceStatus.Ok,
                Properties = MuteButton.IsReported(key) ? WithButton : Properties,
            }));
        }
        return list;
    }

    /// <summary><c>vid:pid</c> of a microphone on USB, else null.</summary>
    public static string? UsbIdOf(WindowsMicrophone microphone) =>
        UsbId().Match(microphone.HardwareId ?? "") is { Success: true } m
            ? $"{m.Groups[1].Value}:{m.Groups[2].Value}".ToLowerInvariant()
            : null;

    [GeneratedRegex(@"USB\\VID_([0-9A-F]{4})&PID_([0-9A-F]{4})", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex UsbId();
}
