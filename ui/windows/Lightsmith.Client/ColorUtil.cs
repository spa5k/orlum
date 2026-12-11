// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
using System.Globalization;

namespace Lightsmith.Client;

/// <summary>Helpers for the wire colour format <c>#rrggbb</c>.</summary>
public static class ColorUtil
{
    /// <summary>Parse <c>#rrggbb</c> or <c>rrggbb</c>.</summary>
    public static bool TryParseHex(string? s, out byte r, out byte g, out byte b)
    {
        r = g = b = 0;
        if (s is null)
        {
            return false;
        }
        var span = s.AsSpan().Trim();
        if (span.StartsWith("#"))
        {
            span = span[1..];
        }
        if (span.Length != 6 || !uint.TryParse(span, NumberStyles.HexNumber, CultureInfo.InvariantCulture, out var v))
        {
            return false;
        }
        r = (byte)(v >> 16);
        g = (byte)(v >> 8);
        b = (byte)v;
        return true;
    }

    /// <summary>Format as lowercase <c>#rrggbb</c>.</summary>
    public static string ToHex(byte r, byte g, byte b) => $"#{r:x2}{g:x2}{b:x2}";
}
