// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text;

namespace Orlum.App.Services;

/// <summary>Selectors for single lights, in the selector grammar of <c>openspec/config.yaml</c>.</summary>
public static class LedSelectors
{
    /// <summary><c>led:&lt;id&gt;/&lt;zone&gt;/&lt;light&gt;</c> with the selector grammar's quoting.</summary>
    public static string Led(string deviceId, string zone, string led) =>
        $"led:{deviceId}/{Quote(zone, slash: true)}/{Quote(led, slash: false)}";

    /// <summary>
    /// A name as it may appear in a selector: quoted (with <c>\</c> before <c>"</c> and <c>\</c>) when it is empty,
    /// starts or ends with white space, or holds a comma, a quote, a backslash or (in a zone) a slash.
    /// </summary>
    public static string Quote(string value, bool slash)
    {
        var needs = value.Length == 0 || char.IsWhiteSpace(value[0]) || char.IsWhiteSpace(value[^1])
            || value.IndexOfAny(slash ? [',', '"', '\\', '/'] : [',', '"', '\\']) >= 0;
        if (!needs)
        {
            return value;
        }
        var sb = new StringBuilder("\"");
        foreach (var ch in value)
        {
            if (ch is '"' or '\\')
            {
                sb.Append('\\');
            }
            sb.Append(ch);
        }
        return sb.Append('"').ToString();
    }
}
