// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;

namespace Orlum.App.Services;

/// <summary>
/// Words and small decisions of the mouse page: which buttons get their own row and which go under "Side buttons",
/// what the side buttons' card says, the pointer and polling rate wording, and the "one button must click" rule.
/// </summary>
public static class MouseWording
{
    /// <summary>A mouse with more buttons than this keeps the first three in view and folds the rest away.</summary>
    public const int OpenButtonLimit = 5;

    /// <summary>The first button that goes under "Side buttons" on a mouse with many buttons.</summary>
    public const int FirstSideButton = 4;

    /// <summary>The action value of the main click.</summary>
    public const string Click = "click";

    /// <summary>The action value of a button that does nothing.</summary>
    public const string Nothing = "none";

    /// <summary>The number in a <c>buttons.&lt;n&gt;.action</c> or <c>buttons.&lt;n&gt;</c> id; 0 for any other id.</summary>
    public static int ButtonNumber(string id)
    {
        ArgumentNullException.ThrowIfNull(id);
        if (!id.StartsWith("buttons.", StringComparison.Ordinal))
        {
            return 0;
        }
        var rest = id["buttons.".Length..];
        var dot = rest.IndexOf('.', StringComparison.Ordinal);
        var digits = dot < 0 ? rest : rest[..dot];
        return int.TryParse(digits, NumberStyles.None, CultureInfo.InvariantCulture, out var n) ? n : 0;
    }

    /// <summary>
    /// Split button numbers into those with their own row and those under "Side buttons": a mouse with up to
    /// <see cref="OpenButtonLimit"/> buttons shows them all; one with more shows the first three (left, right,
    /// wheel) and folds the side grid away.
    /// </summary>
    public static (IReadOnlyList<int> Open, IReadOnlyList<int> Side) SplitButtons(IEnumerable<int> numbers)
    {
        var sorted = numbers.Where(n => n > 0).Distinct().Order().ToList();
        if (sorted.Count <= OpenButtonLimit)
        {
            return (sorted, []);
        }
        return (sorted.Where(n => n < FirstSideButton).ToList(), sorted.Where(n => n >= FirstSideButton).ToList());
    }

    /// <summary>What the "Side buttons" card says is set now: "12 buttons, none in use", "12 buttons, 3 in use".</summary>
    public static string SideSummary(IReadOnlyCollection<string?> actions)
    {
        ArgumentNullException.ThrowIfNull(actions);
        var count = actions.Count;
        var buttons = count == 1 ? "1 button" : $"{count} buttons";
        var used = actions.Count(a => a is not null && a != Nothing);
        return used switch
        {
            0 => $"{buttons}, none in use",
            _ when used == count && count > 1 => $"{buttons}, all in use",
            _ => $"{buttons}, {used} in use",
        };
    }

    /// <summary>
    /// True when <paramref name="button"/> is the only button set to click: changing it is refused, because the mouse
    /// could no longer click. <paramref name="actions"/> holds every button's action by number.
    /// </summary>
    public static bool IsOnlyClick(int button, IReadOnlyDictionary<int, string?> actions)
    {
        ArgumentNullException.ThrowIfNull(actions);
        return actions.TryGetValue(button, out var own) && own == Click
            && !actions.Any(a => a.Key != button && a.Value == Click);
    }

    /// <summary>Why a change to the only click button went back, in plain words.</summary>
    public const string OnlyClickReason = "One button has to stay Click, or the mouse can't click. Set another button to Click first.";

    /// <summary>"1600 DPI".</summary>
    public static string Dpi(double value) => $"{Math.Round(value).ToString("0", CultureInfo.CurrentCulture)} DPI";

    /// <summary>What the pointer speed row says under its title.</summary>
    public const string PointerSpeedDescription = "How far the pointer moves when you move the mouse";

    /// <summary>
    /// What the polling rate row says: what it is, and (when it can be changed) what changing it does. A mouse
    /// without a battery has nothing to save.
    /// </summary>
    public static string PollingRateDescription(bool canChange, bool hasBattery) =>
        !canChange ? "How often the mouse tells the PC where it is. More often is smoother."
        : hasBattery ? "How often the mouse tells the PC where it is. Higher is smoother, lower saves battery."
        : "How often the mouse tells the PC where it is. Higher is smoother.";

    private static readonly int[] SleepSteps = [1, 2, 3, 5, 10, 15, 20, 30, 45, 60, 90, 120];

    /// <summary>
    /// The choices of "Go to sleep after": round numbers of minutes the mouse allows, plus the one set now if it is
    /// not among them.
    /// </summary>
    public static IReadOnlyList<double> SleepChoices(double min, double max, double step, double? current)
    {
        step = step > 0 ? step : 1;
        var choices = SleepSteps
            .Select(s => (double)s)
            .Where(s => s >= min - 1e-9 && s <= max + 1e-9 && Math.Abs(Math.Round((s - min) / step) * step + min - s) < 1e-6)
            .ToList();
        if (choices.Count == 0 || choices[0] > min + 1e-9)
        {
            choices.Insert(0, min);
        }
        if (choices[^1] < max - 1e-9 && max <= SleepSteps[^1])
        {
            choices.Add(max);
        }
        if (current is { } c && !choices.Any(v => Math.Abs(v - c) < 1e-6))
        {
            choices.Add(c);
        }
        return choices.Distinct().Order().ToList();
    }

    /// <summary>"1 minute", "5 minutes", "1 hour", "90 minutes", "2 hours".</summary>
    public static string Minutes(double minutes)
    {
        var m = (int)Math.Round(minutes);
        return m switch
        {
            1 => "1 minute",
            60 => "1 hour",
            _ when m > 60 && m % 60 == 0 => $"{m / 60} hours",
            _ => $"{m} minutes",
        };
    }
}
