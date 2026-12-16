// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>How a device's entry in the Devices list should look.</summary>
public enum DeviceRowTone
{
    /// <summary>Working: nothing to say beyond what it is.</summary>
    Normal,

    /// <summary>Asleep, switched off or not connected: a calm state, not a problem.</summary>
    Resting,

    /// <summary>Something is wrong and the person can fix it.</summary>
    Problem,
}

/// <summary>The line under a device's name in the Devices list, and its tone.</summary>
public sealed record DeviceRowWords(string? Line, DeviceRowTone Tone);

/// <summary>What is wrong with a device and what to do about it, in plain words.</summary>
public sealed record DeviceTrouble(string What, string Fix)
{
    /// <summary>"Not responding. Unplug it and plug it back in."</summary>
    public string Sentence => $"{What}. {Fix}";
}

/// <summary>
/// Words for the Devices list and Add a device, like Windows Settings' Bluetooth &amp; devices: a working device says
/// only what it is, a resting one says how to wake it, and one with a problem says what is wrong and what to do.
/// </summary>
public static class DeviceListWording
{
    /// <summary>The label of a device whose driver nobody has confirmed on real hardware.</summary>
    public const string ExperimentalLabel = "Experimental";

    /// <summary>What <see cref="ExperimentalLabel"/> means, on the device's page.</summary>
    public const string ExperimentalText =
        "Orlum's support for this device is new and nobody has confirmed it yet. Some things may not work or look wrong.";

    /// <summary>The title of the switch on the page of a device with an untested driver.</summary>
    public const string ExperimentalSwitch = "Experimental support";

    /// <summary>The line of a device whose driver the person switched off.</summary>
    public const string SwitchedOff = "Switched off";

    /// <summary>
    /// The line under the switch: what it means that the support is new, or what happens while it is off.
    /// <paramref name="lightsOnly"/> is a graphics card, whose readings go on; <paramref name="others"/> are the names
    /// of other devices that the same switch controls.
    /// </summary>
    public static string SwitchLine(bool on, bool lightsOnly, IReadOnlyList<string> others)
    {
        var line = on ? ExperimentalText
            : lightsOnly ? "Switched off. Orlum leaves its lights alone."
            : "Switched off. Orlum leaves this device alone.";
        return others.Count == 0 ? line : $"{line} This switch is also for {string.Join(", ", others)}.";
    }

    /// <summary>Kinds that sit inside the PC, which nobody can unplug and plug back in.</summary>
    public static bool IsInsidePc(string kind) => kind is DeviceKinds.Motherboard or DeviceKinds.Dram or DeviceKinds.Gpu
        or DeviceKinds.Cooler or DeviceKinds.FanHub or DeviceKinds.System;

    /// <summary>
    /// The line for one entry. <paramref name="receiverOnly"/> is a wireless device whose receiver answers while the
    /// device itself is off; <paramref name="canControl"/> is false for a device Orlum sees but has nothing to offer
    /// for; <paramref name="count"/> is how many devices share the entry (memory sticks); <paramref name="switchedOff"/>
    /// is a device whose driver the person switched off.
    /// </summary>
    public static DeviceRowWords Row(string name, string kind, DeviceStatus status, string deviceId,
        bool receiverOnly = false, bool canControl = true, int count = 1, bool switchedOff = false)
    {
        if (switchedOff && status == DeviceStatus.Unsupported)
        {
            return new(SwitchedOff, DeviceRowTone.Resting);
        }
        if (DeviceWording.IsAsleep(status, kind, deviceId))
        {
            return new(DeviceWording.AsleepWords(kind), DeviceRowTone.Resting);
        }
        if (status == DeviceStatus.Unsupported || (status == DeviceStatus.Ok && !canControl))
        {
            return new("Orlum can't control it yet", DeviceRowTone.Resting);
        }
        if (status != DeviceStatus.Ok)
        {
            var trouble = Trouble(kind, status);
            return new(trouble.Sentence, status == DeviceStatus.Offline ? DeviceRowTone.Resting : DeviceRowTone.Problem);
        }
        if (receiverOnly)
        {
            return new(DeviceWording.OffWords(kind), DeviceRowTone.Resting);
        }
        if (kind == DeviceKinds.Dram)
        {
            return new(count > 1 ? $"{count} sticks" : null, DeviceRowTone.Normal);
        }
        // A product name ("Aula F75") gets what it is; a name that says it already ("Desk strip") needs nothing.
        var noun = NavigationModel.KindNoun(kind);
        var saysKind = name.Contains(noun, StringComparison.OrdinalIgnoreCase)
            || name.Contains(NavigationModel.KindTitle(kind), StringComparison.OrdinalIgnoreCase)
            || (kind == DeviceKinds.LedStrip && name.Contains("strip", StringComparison.OrdinalIgnoreCase));
        return new(saysKind ? null : NavigationModel.KindTitle(kind), DeviceRowTone.Normal);
    }

    /// <summary>What is wrong with a device in <paramref name="status"/> and what to do; null when nothing is.</summary>
    public static DeviceTrouble? TroubleOrNull(string kind, DeviceStatus status) =>
        status == DeviceStatus.Ok ? null : Trouble(kind, status);

    /// <summary>What is wrong with a device in <paramref name="status"/> and what to do.</summary>
    public static DeviceTrouble Trouble(string kind, DeviceStatus status)
    {
        var inside = IsInsidePc(kind);
        return status switch
        {
            DeviceStatus.Offline => new("Not connected",
                inside ? "Restart your PC if it stays like this." : "Check its cable or receiver, and that it's switched on."),
            DeviceStatus.Busy => new("Another app is using it", "Close other lighting apps, then look again."),
            DeviceStatus.AccessDenied => new("Orlum couldn't open it",
                "Close other lighting apps, then look again. If that doesn't help, restart your PC."),
            DeviceStatus.Unsupported => new("Orlum can't control it yet",
                "Support for it can be added: see \"My device isn't listed\"."),
            DeviceStatus.Ok => new("Working", "Nothing to do."),
            _ => new("Not responding", inside ? "Restart your PC to try again." : "Unplug it and plug it back in."),
        };
    }

    /// <summary>The result of looking again, in one sentence.</summary>
    /// <param name="needsHelp">How many devices need the person's help; "everything is listed" isn't said then.</param>
    public static string RescanResult(int added, int opening, int removed, int total, int needsHelp = 0)
    {
        var parts = new List<string>();
        if (added > 0)
        {
            parts.Add(added == 1 ? "found 1 new device" : $"found {added} new devices");
        }
        if (opening > 0)
        {
            parts.Add(opening == 1 ? "1 device is still starting up" : $"{opening} devices are still starting up");
        }
        if (removed > 0)
        {
            parts.Add(removed == 1 ? "1 device is no longer connected" : $"{removed} devices are no longer connected");
        }
        if (parts.Count == 0)
        {
            return total == 0 || needsHelp > 0 ? "Nothing new was found." : "Nothing new was found. Everything connected is listed.";
        }
        var text = string.Join(", ", parts);
        return $"{char.ToUpperInvariant(text[0])}{text[1..]}.";
    }

    /// <summary>"Found 5 devices".</summary>
    public static string FoundCount(int total) => total switch
    {
        0 => "No devices found yet",
        1 => "Found 1 device",
        _ => $"Found {total} devices",
    };
}
