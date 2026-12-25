// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>
/// Words for the states wireless devices are in: asleep behind their receiver, a headset switched off while its
/// dongle stays plugged in, and readings that are only known from earlier.
/// </summary>
public static class DeviceWording
{
    /// <summary><c>connection.link</c> value of a receiver whose device is off.</summary>
    public const string LinkDown = "disconnected";

    /// <summary>
    /// True for a wireless peripheral that is only asleep or switched off. The service reports <c>offline</c> for a
    /// HID device when its receiver is there but the device does not answer; an unplugged device is removed instead.
    /// </summary>
    public static bool IsAsleep(DeviceStatus status, string kind, string deviceId) =>
        status == DeviceStatus.Offline
        && deviceId.StartsWith("hid:", StringComparison.Ordinal)
        && kind is DeviceKinds.Keyboard or DeviceKinds.Mouse or DeviceKinds.Headset;

    /// <summary>The badge of an asleep device, saying how to wake it.</summary>
    public static string AsleepWords(string kind) => kind switch
    {
        DeviceKinds.Keyboard => "Asleep, press a key",
        DeviceKinds.Mouse => "Asleep, move it",
        _ => OffWords(kind),
    };

    /// <summary>"Headset off".</summary>
    public static string OffWords(string kind)
    {
        var noun = NavigationModel.KindNoun(kind);
        return $"{char.ToUpperInvariant(noun[0])}{noun[1..]} off";
    }

    /// <summary>"Receiver connected · headset off".</summary>
    public static string ReceiverOnlyWords(string kind) => $"Receiver connected · {NavigationModel.KindNoun(kind)} off";

    /// <summary>
    /// A device name fit to show. A service that never opened a device may only know its id and bus location; those
    /// are not names.
    /// </summary>
    public static string DisplayName(string name, string kind) =>
        name.Contains("PCIROOT", StringComparison.OrdinalIgnoreCase)
        || name.Contains(@"\\?\", StringComparison.Ordinal)
        || name.StartsWith("hid:", StringComparison.Ordinal)
            ? (kind == DeviceKinds.Other ? "Unknown device" : NavigationModel.KindTitle(kind))
            : name;

    /// <summary>
    /// The one name the app uses for a device: the product's name when the exact model is known
    /// (<paramref name="product"/>), except that a device calling itself the same with the maker in front keeps its own
    /// name. Remarks in brackets at the end ("(2.4G receiver)") are left out either way.
    /// </summary>
    public static string FriendlyName(string own, string? product)
    {
        if (product is { Length: > 0 } && !own.Contains(product, StringComparison.OrdinalIgnoreCase))
        {
            return product;
        }
        var bracket = own.IndexOf(" (", StringComparison.Ordinal);
        return bracket > 0 && own.EndsWith(')', StringComparison.Ordinal) ? own[..bracket] : own;
    }

    /// <summary>How long ago a reading was taken, in words.</summary>
    public static string Age(DateTimeOffset at, DateTimeOffset now)
    {
        var age = now - at;
        return age.TotalMinutes < 1 ? "just now"
            : age.TotalHours < 1 ? $"{(int)age.TotalMinutes} min ago"
            : age.TotalDays < 1 ? $"{(int)age.TotalHours} h ago"
            : $"{(int)age.TotalDays} d ago";
    }
}
