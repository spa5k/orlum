// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>
/// Words for a device somebody added to this PC with a protocol pack (<c>orlum pack try</c>), on Add a device.
/// </summary>
public static class PackWords
{
    /// <summary>The connected device it runs on, or the pack's own name while none is connected.</summary>
    public static string Title(PackEntry pack) =>
        pack.Devices.Count > 0 && !string.IsNullOrWhiteSpace(pack.Devices[0].Name) ? pack.Devices[0].Name : pack.Name;

    /// <summary>The line under the name: how long a trial still runs and what to look at, or what a kept one does.</summary>
    public static string Line(PackEntry pack)
    {
        if (pack.IsTrial)
        {
            return $"Being tried out, {TimeLeft(pack.SecondsLeft)}. Set a colour and look at the device before you keep it.";
        }
        if (!pack.Enabled)
        {
            return "Switched off";
        }
        return pack.Devices.Count > 0 ? "Orlum uses it whenever the device is connected." : "Not connected";
    }

    /// <summary>"ends in about 9 minutes", "ends in less than a minute".</summary>
    public static string TimeLeft(long? seconds) => seconds switch
    {
        null => "ends by itself",
        < 60 => "ends in less than a minute",
        < 120 => "ends in about 1 minute",
        _ => $"ends in about {seconds / 60} minutes",
    };

    /// <summary>What goes to the device, and what Orlum can't know.</summary>
    public static string WhatItSends(PackEntry pack) => "The messages that its file describes, with your colours in them."
        + (pack.IsTrial ? " Orlum can't tell what the device does with them, so this is not tested until you've looked." : "");

    /// <summary>Where the author says the messages come from. Orlum doesn't check it, and the words say so.</summary>
    public static string Source(PackEntry pack) => string.IsNullOrWhiteSpace(pack.Notes)
        ? "Its author didn't say. Think twice before you keep it."
        : $"Its author says: {pack.Notes.Trim()}";

    /// <summary>
    /// Whether <paramref name="id"/> has the form of a pack id or driver name (lower-case letters, digits and <c>_</c>). Checked before
    /// the id goes on the command line of a program that runs as administrator.
    /// </summary>
    public static bool IsPackId(string id) =>
        id.Length is > 0 and <= 64 && char.IsAsciiLetterLower(id[0])
        && id.All(c => char.IsAsciiLetterLower(c) || char.IsAsciiDigit(c) || c == '_');
}
