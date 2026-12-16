// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

namespace Orlum.App.Services;

/// <summary>
/// Microphones whose own mute button works inside the microphone, so Windows doesn't know about it, but which say over
/// USB that it was used. Only what was seen on real hardware is listed.
/// </summary>
public static class MuteButton
{
    /// <summary>
    /// The property of such a microphone: whether its own button muted it. It belongs to the app; the service doesn't
    /// know it. Without a value until the button is used, because the microphone can't be asked.
    /// </summary>
    public const string PropertyId = "mic.mute_button";

    /// <summary>Razer Seiren V3 Mini.</summary>
    private const string SeirenV3Mini = "1532:056a";

    /// <summary>Whether the microphone <paramref name="usbId"/> (<c>vid:pid</c>) tells when its button is used.</summary>
    public static bool IsReported(string? usbId) => string.Equals(usbId, SeirenV3Mini, StringComparison.OrdinalIgnoreCase);

    /// <summary>
    /// What an input report of such a microphone says: muted, not muted, or null when it is about something else. The
    /// Seiren V3 Mini sends <c>05 11 01</c> when a tap mutes it and <c>05 11 00</c> when a tap unmutes it.
    /// </summary>
    public static bool? Read(ReadOnlySpan<byte> report) => report switch
    {
        [0x05, 0x11, 0x01, ..] => true,
        [0x05, 0x11, 0x00, ..] => false,
        _ => null,
    };
}
