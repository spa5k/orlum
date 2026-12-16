// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;
using System.Text.RegularExpressions;

namespace Orlum.App.Services;

/// <summary>Keyboard form factors the Keyboard page can draw.</summary>
public enum KeyboardForm
{
    Full,
    Compact96,
    Tenkeyless,
    Compact75,
    Compact65,
    Compact60,
}

/// <summary>One key of a drawn keyboard, in key units (1 = one letter key) from the top-left corner.</summary>
/// <param name="Id">Normalised key name (<see cref="KeyboardLayouts.Normalize"/>); alternatives are separated by <c>|</c>.</param>
public sealed record KeyCap(string Id, double X, double Y, double W, double H)
{
    public IEnumerable<string> Ids => Id.Split('|');
}

/// <summary>
/// The keyboards the Keyboard page draws (add-per-key-lighting design D4): key geometry for each form factor,
/// a normalised key name for the many ways drivers name keys ("Key: Left Control", "LCtrl", "Number Pad 7"),
/// the form factor a device's key names indicate, plain legends and the selection groups.
/// </summary>
public static partial class KeyboardLayouts
{
    /// <summary>Fewer recognised keys than this and the page keeps the catalog picture.</summary>
    public const int MinRecognisedKeys = 30;

    private const double FRowGap = 0.25;

    public static string FormName(KeyboardForm form) => form switch
    {
        KeyboardForm.Full => "Full size",
        KeyboardForm.Compact96 => "96 %",
        KeyboardForm.Tenkeyless => "Tenkeyless",
        KeyboardForm.Compact75 => "75 %",
        KeyboardForm.Compact65 => "65 %",
        _ => "60 %",
    };

    // ------------------------------------------------------------------ geometry

    // Rows are "<x>: token token …", tokens "id", "id:w" or "id:w:h"; "~" stands for a space in an id and "_:w" is
    // a gap. Alternatives share a slot with "|" ("right win|fn").
    private static readonly string Number = "`:1 1 2 3 4 5 6 7 8 9 0 - = backspace:2";
    private static readonly string Qwerty = "tab:1.5 q w e r t y u i o p [ ] \\:1.5";
    private static readonly string Home = "caps~lock:1.75 a s d f g h j k l ; ' enter:2.25";
    private static readonly string Fn = "esc _:1 f1 f2 f3 f4 _:0.5 f5 f6 f7 f8 _:0.5 f9 f10 f11 f12";
    private static readonly string Bottom8 = "left~ctrl:1.25 left~win:1.25 left~alt:1.25 space:6.25 right~alt:1.25 right~win|fn:1.25 menu|fn:1.25 right~ctrl:1.25";
    private static readonly string Bottom7 = "left~ctrl:1.25 left~win:1.25 left~alt:1.25 space:6.25 right~alt fn|right~win right~ctrl";

    private static readonly Dictionary<KeyboardForm, (double Y, double X, string Tokens)[]> Rows = new()
    {
        [KeyboardForm.Full] = WithFRow(Fn, "15.25: print~screen scroll~lock pause",
        [
            (0, 0, Number), (0, 15.25, "insert home page~up"), (0, 18.5, "num~lock numpad~/ numpad~* numpad~-"),
            (1, 0, Qwerty), (1, 15.25, "delete end page~down"), (1, 18.5, "numpad~7 numpad~8 numpad~9 numpad~+:1:2"),
            (2, 0, Home), (2, 18.5, "numpad~4 numpad~5 numpad~6"),
            (3, 0, "left~shift:2.25 z x c v b n m , . / right~shift:2.75"), (3, 16.25, "up"), (3, 18.5, "numpad~1 numpad~2 numpad~3 numpad~enter:1:2"),
            (4, 0, Bottom8), (4, 15.25, "left down right"), (4, 18.5, "numpad~0:2 numpad~."),
        ]),
        [KeyboardForm.Tenkeyless] = WithFRow(Fn, "15.25: print~screen scroll~lock pause",
        [
            (0, 0, Number), (0, 15.25, "insert home page~up"),
            (1, 0, Qwerty), (1, 15.25, "delete end page~down"),
            (2, 0, Home),
            (3, 0, "left~shift:2.25 z x c v b n m , . / right~shift:2.75"), (3, 16.25, "up"),
            (4, 0, Bottom8), (4, 15.25, "left down right"),
        ]),
        [KeyboardForm.Compact96] = WithFRow("esc _:0.25 f1 f2 f3 f4 _:0.25 f5 f6 f7 f8 _:0.25 f9 f10 f11 f12", "15.25: delete home page~up page~down",
        [
            (0, 0, Number), (0, 15.25, "num~lock numpad~/ numpad~* numpad~-"),
            (1, 0, Qwerty), (1, 15.25, "numpad~7 numpad~8 numpad~9 numpad~+:1:2"),
            (2, 0, Home), (2, 15.25, "numpad~4 numpad~5 numpad~6"),
            (3, 0, "left~shift:2.25 z x c v b n m , . / right~shift:1.75"), (3, 14.25, "up"), (3, 15.25, "numpad~1 numpad~2 numpad~3 numpad~enter:1:2"),
            (4, 0, "left~ctrl:1.25 left~win:1.25 left~alt:1.25 space:6.25 right~alt fn|right~win right~ctrl"), (4, 13.25, "left down right numpad~0 numpad~."),
        ]),
        [KeyboardForm.Compact75] = WithFRow("esc _:0.5 f1 f2 f3 f4 _:0.5 f5 f6 f7 f8 _:0.5 f9 f10 f11 f12", "15: delete",
        [
            (0, 0, Number), (0, 15, "home"),
            (1, 0, Qwerty), (1, 15, "page~up"),
            (2, 0, Home), (2, 15, "page~down"),
            (3, 0, "left~shift:2.25 z x c v b n m , . / right~shift:1.75 up end"),
            (4, 0, Bottom7), (4, 13, "left down right"),
        ]),
        [KeyboardForm.Compact65] =
        [
            (0, 0, "esc 1 2 3 4 5 6 7 8 9 0 - = backspace:2 delete"),
            (1, 0, Qwerty + " page~up"),
            (2, 0, Home + " page~down"),
            (3, 0, "left~shift:2.25 z x c v b n m , . / right~shift:1.75 up"),
            (4, 0, Bottom7), (4, 13, "left down right"),
        ],
        [KeyboardForm.Compact60] =
        [
            (0, 0, "esc 1 2 3 4 5 6 7 8 9 0 - = backspace:2"),
            (1, 0, Qwerty),
            (2, 0, Home),
            (3, 0, "left~shift:2.25 z x c v b n m , . / right~shift:2.75"),
            (4, 0, Bottom8),
        ],
    };

    /// <summary>A function row on top, then the main rows pushed down below it.</summary>
    private static (double, double, string)[] WithFRow(string fRow, string fRight, (double Y, double X, string Tokens)[] rows)
    {
        var colon = fRight.IndexOf(':', StringComparison.Ordinal);
        var list = new List<(double, double, string)>
        {
            (0, 0, fRow),
            (0, double.Parse(fRight[..colon], CultureInfo.InvariantCulture), fRight[(colon + 1)..].Trim()),
        };
        list.AddRange(rows.Select(r => (r.Y + 1 + FRowGap, r.X, r.Tokens)));
        return [.. list];
    }

    private static readonly Dictionary<KeyboardForm, IReadOnlyList<KeyCap>> Cache = [];

    /// <summary>The keys of a form factor.</summary>
    public static IReadOnlyList<KeyCap> Layout(KeyboardForm form)
    {
        lock (Cache)
        {
            if (Cache.TryGetValue(form, out var cached))
            {
                return cached;
            }
            var keys = new List<KeyCap>();
            foreach (var (y, x0, tokens) in Rows[form])
            {
                var x = x0;
                foreach (var token in tokens.Split(' ', StringSplitOptions.RemoveEmptyEntries))
                {
                    var parts = token.Split(':');
                    var w = parts.Length > 1 ? double.Parse(parts[1], CultureInfo.InvariantCulture) : 1;
                    var h = parts.Length > 2 ? double.Parse(parts[2], CultureInfo.InvariantCulture) : 1;
                    if (parts[0] != "_")
                    {
                        keys.Add(new KeyCap(parts[0].Replace('~', ' '), x, y, w, h));
                    }
                    x += w;
                }
            }
            Cache[form] = keys;
            return keys;
        }
    }

    /// <summary>Width and height of a form factor in key units.</summary>
    public static (double Width, double Height) Size(KeyboardForm form)
    {
        var keys = Layout(form);
        return (keys.Max(k => k.X + k.W), keys.Max(k => k.Y + k.H));
    }

    // ------------------------------------------------------------------ names

    private static readonly Dictionary<string, string> Synonyms = new(StringComparer.Ordinal)
    {
        ["escape"] = "esc",
        ["grave"] = "`", ["tilde"] = "`", ["~"] = "`", ["grave accent"] = "`", ["backtick"] = "`",
        ["minus"] = "-", ["dash"] = "-", ["equals"] = "=", ["equal"] = "=",
        ["back space"] = "backspace", ["bksp"] = "backspace", ["bksp."] = "backspace",
        ["left bracket"] = "[", ["open bracket"] = "[", ["right bracket"] = "]", ["close bracket"] = "]",
        ["backslash"] = "\\", ["back slash"] = "\\", ["\\ (ansi)"] = "\\", ["pipe"] = "\\",
        ["caps"] = "caps lock", ["capslock"] = "caps lock",
        ["semicolon"] = ";", ["quote"] = "'", ["apostrophe"] = "'",
        ["return"] = "enter", ["enter (ansi)"] = "enter",
        ["shift"] = "left shift", ["lshift"] = "left shift", ["l shift"] = "left shift", ["rshift"] = "right shift", ["r shift"] = "right shift",
        ["comma"] = ",", ["period"] = ".", ["dot"] = ".", ["slash"] = "/", ["forward slash"] = "/",
        ["ctrl"] = "left ctrl", ["control"] = "left ctrl", ["left control"] = "left ctrl", ["lctrl"] = "left ctrl", ["l ctrl"] = "left ctrl",
        ["right control"] = "right ctrl", ["rctrl"] = "right ctrl", ["r ctrl"] = "right ctrl",
        ["win"] = "left win", ["windows"] = "left win", ["left windows"] = "left win", ["lwin"] = "left win", ["l win"] = "left win",
        ["left super"] = "left win", ["left gui"] = "left win", ["left meta"] = "left win", ["super"] = "left win", ["gui"] = "left win",
        ["right windows"] = "right win", ["rwin"] = "right win", ["r win"] = "right win", ["right super"] = "right win", ["right gui"] = "right win",
        ["alt"] = "left alt", ["lalt"] = "left alt", ["l alt"] = "left alt", ["left alternate"] = "left alt",
        ["ralt"] = "right alt", ["r alt"] = "right alt", ["altgr"] = "right alt", ["alt gr"] = "right alt", ["right alternate"] = "right alt",
        ["space bar"] = "space", ["spacebar"] = "space",
        ["right fn"] = "fn", ["left fn"] = "fn", ["function"] = "fn",
        ["application"] = "menu", ["apps"] = "menu", ["context menu"] = "menu", ["right menu"] = "menu",
        ["prtsc"] = "print screen", ["prt sc"] = "print screen", ["print scr"] = "print screen", ["print"] = "print screen", ["printscreen"] = "print screen", ["prtscn"] = "print screen",
        ["scrlk"] = "scroll lock", ["scroll"] = "scroll lock", ["scrolllock"] = "scroll lock",
        ["pause break"] = "pause", ["pause/break"] = "pause", ["break"] = "pause",
        ["ins"] = "insert", ["del"] = "delete",
        ["pgup"] = "page up", ["pageup"] = "page up", ["pg up"] = "page up",
        ["pgdn"] = "page down", ["pgdown"] = "page down", ["pagedown"] = "page down", ["pg dn"] = "page down",
        ["up arrow"] = "up", ["arrow up"] = "up", ["down arrow"] = "down", ["arrow down"] = "down",
        ["left arrow"] = "left", ["arrow left"] = "left", ["right arrow"] = "right", ["arrow right"] = "right",
        ["numlock"] = "num lock", ["numpad lock"] = "num lock",
    };

    private static readonly Dictionary<string, string> NumpadWords = new(StringComparer.Ordinal)
    {
        ["divide"] = "/", ["slash"] = "/", ["multiply"] = "*", ["star"] = "*", ["asterisk"] = "*",
        ["minus"] = "-", ["subtract"] = "-", ["plus"] = "+", ["add"] = "+",
        ["period"] = ".", ["dot"] = ".", ["del"] = ".", ["delete"] = ".", ["decimal"] = ".",
        ["return"] = "enter",
    };

    [GeneratedRegex(@"^(number pad|num pad|numpad|keypad|kp|num)\s*(?<k>.+)$", RegexOptions.CultureInvariant)]
    private static partial Regex NumpadRegex();

    /// <summary>A driver's light name as a key id ("Key: Left Control" → "left ctrl"), or the lower-case name.</summary>
    public static string Normalize(string ledName)
    {
        var s = ledName.Trim().ToLowerInvariant();
        foreach (var prefix in new[] { "key: ", "key:", "key " })
        {
            if (s.StartsWith(prefix, StringComparison.Ordinal) && s.Length > prefix.Length)
            {
                s = s[prefix.Length..].Trim();
                break;
            }
        }
        s = Regex.Replace(s, @"\s+", " ");
        if (s is not ("num lock" or "numlock") && NumpadRegex().Match(s) is { Success: true } m)
        {
            var k = m.Groups["k"].Value.Trim();
            return "numpad " + (NumpadWords.TryGetValue(k, out var w) ? w : k);
        }
        return Synonyms.TryGetValue(s, out var syn) ? syn : s;
    }

    /// <summary>The form factor a set of key ids indicates (design D4).</summary>
    public static KeyboardForm Detect(IReadOnlySet<string> ids)
    {
        var numpad = ids.Contains("numpad 5");
        var system = ids.Contains("print screen") || ids.Contains("insert") || ids.Contains("scroll lock");
        if (numpad)
        {
            return system ? KeyboardForm.Full : KeyboardForm.Compact96;
        }
        if (system)
        {
            return KeyboardForm.Tenkeyless;
        }
        if (ids.Contains("f1"))
        {
            return KeyboardForm.Compact75;
        }
        return ids.Contains("up") ? KeyboardForm.Compact65 : KeyboardForm.Compact60;
    }

    /// <summary>What is printed on a key ("PgUp", "Shift", "7"); empty for the space bar.</summary>
    public static string Legend(string id) => id switch
    {
        "esc" => "Esc",
        "print screen" => "PrtSc",
        "scroll lock" => "ScrLk",
        "pause" => "Pause",
        "backspace" => "Backspace",
        "tab" => "Tab",
        "caps lock" => "Caps",
        "enter" or "numpad enter" => "Enter",
        "left shift" or "right shift" => "Shift",
        "left ctrl" or "right ctrl" => "Ctrl",
        "left win" or "right win" => "Win",
        "left alt" or "right alt" => "Alt",
        "space" => "",
        "fn" => "Fn",
        "menu" => "Menu",
        "insert" => "Ins",
        "home" => "Home",
        "page up" => "PgUp",
        "delete" => "Del",
        "end" => "End",
        "page down" => "PgDn",
        "up" => "↑",
        "down" => "↓",
        "left" => "←",
        "right" => "→",
        "num lock" => "Num",
        _ when id.StartsWith("numpad ", StringComparison.Ordinal) => id[7..],
        _ when id.Length == 1 => id.ToUpperInvariant(),
        _ when id.Length <= 3 && id[0] == 'f' => id.ToUpperInvariant(),
        _ => CultureInfo.InvariantCulture.TextInfo.ToTitleCase(id),
    };

    /// <summary>What a screen reader says for a key ("W", "Left Shift", "Numpad 7", "Up arrow").</summary>
    public static string SpokenName(string id) => id switch
    {
        "up" or "down" or "left" or "right" => $"{char.ToUpperInvariant(id[0])}{id[1..]} arrow",
        "`" => "Grave accent",
        "-" => "Minus",
        "=" => "Equals",
        "[" => "Left bracket",
        "]" => "Right bracket",
        "\\" => "Backslash",
        ";" => "Semicolon",
        "'" => "Quote",
        "," => "Comma",
        "." => "Period",
        "/" => "Slash",
        "esc" => "Escape",
        _ when id.StartsWith("numpad ", StringComparison.Ordinal) => $"Numpad {SpokenName(id[7..])}",
        _ when id.Length == 1 => id.ToUpperInvariant(),
        _ when id.Length <= 3 && id[0] == 'f' => id.ToUpperInvariant(),
        _ => CultureInfo.InvariantCulture.TextInfo.ToTitleCase(id),
    };

    // ------------------------------------------------------------------ groups

    private static readonly HashSet<string> NavIds = ["insert", "home", "page up", "delete", "end", "page down", "print screen", "scroll lock", "pause"];
    private static readonly HashSet<string> ModifierIds = ["left shift", "right shift", "left ctrl", "right ctrl", "left alt", "right alt", "left win", "right win", "fn", "menu", "caps lock", "tab"];

    /// <summary>Selection groups, in the order the page shows them.</summary>
    public static readonly IReadOnlyList<(string Name, Func<string, bool> Contains)> Groups =
    [
        ("All keys", _ => true),
        ("Letters", id => id.Length == 1 && id[0] is >= 'a' and <= 'z'),
        ("Numbers", id => id.Length == 1 && char.IsAsciiDigit(id[0])),
        ("F-keys", id => id.Length is 2 or 3 && id[0] == 'f' && char.IsAsciiDigit(id[1])),
        ("WASD", id => id is "w" or "a" or "s" or "d"),
        ("Arrows", id => id is "up" or "down" or "left" or "right"),
        ("Navigation", NavIds.Contains),
        ("Modifiers", ModifierIds.Contains),
        ("Number pad", id => id.StartsWith("numpad ", StringComparison.Ordinal) || id == "num lock"),
    ];
}
