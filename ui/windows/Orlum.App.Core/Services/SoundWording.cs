// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;
using Orlum.Client;

namespace Orlum.App.Services;

/// <summary>
/// Words for the headset, microphone and speaker pages: what a battery level means, the "Turn off when not used"
/// choices, and the lines under "Hear my voice" and the microphone volume.
/// </summary>
public static class SoundWording
{
    /// <summary>The most choices "Turn off when not used" lists before it becomes a slider.</summary>
    public const int MaxAutoOffChoices = 24;

    /// <summary>
    /// What the battery card says: the level in big words and a line under it.
    /// </summary>
    /// <param name="level">The level now, or null when it isn't known now.</param>
    /// <param name="charging">Whether it charges now.</param>
    /// <param name="deviceOff">The receiver is there but the device is switched off.</param>
    /// <param name="lastLevel">The level last read, when the level isn't known now.</param>
    /// <param name="lastAge">How long ago that was, in words ("2 h ago").</param>
    /// <param name="noun">The device in words ("headset").</param>
    public static (string Level, string Meaning) Battery(double? level, bool charging, bool deviceOff, double? lastLevel, string? lastAge, string noun)
    {
        if (level is not { } v)
        {
            if (lastLevel is { } last)
            {
                var when = string.IsNullOrEmpty(lastAge) ? "" : $", {lastAge}";
                return (Percent(last), deviceOff
                    ? $"Last known level{when}. Turn the {noun} on to see it now."
                    : $"Last known level{when}.");
            }
            return ("Not known yet", deviceOff
                ? $"Turn the {noun} on to see its battery."
                : $"The {noun} hasn't reported its battery yet.");
        }
        var meaning = charging
            ? v >= 100 ? "Fully charged." : "Charging."
            : v >= 80 ? "Nearly full."
            : v >= 40 ? "Plenty of charge left."
            : v >= 15 ? "Getting low. Charge it when you can."
            : "Low. Charge it soon.";
        return (Percent(v), meaning);
    }

    /// <summary>"78%".</summary>
    public static string Percent(double value) =>
        string.Create(CultureInfo.InvariantCulture, $"{Math.Round(Math.Clamp(value, 0, 100)):0}%");

    /// <summary>
    /// The choices of "Turn off when not used" for a minutes setting from <paramref name="min"/> to
    /// <paramref name="max"/> in <paramref name="step"/>s: "Never" for 0, then "5 minutes", "1 hour", …; null when there
    /// would be more than <see cref="MaxAutoOffChoices"/>.
    /// </summary>
    public static IReadOnlyList<(double Minutes, string Label)>? AutoOffChoices(double min, double max, double step)
    {
        if (step <= 0 || max < min || (max - min) / step > MaxAutoOffChoices - 1)
        {
            return null;
        }
        var choices = new List<(double, string)>();
        for (var i = 0; ; i++)
        {
            var m = min + i * step;
            if (m > max + step / 1000)
            {
                break;
            }
            choices.Add((m, Minutes(m)));
        }
        return choices;
    }

    /// <summary>"Never", "1 minute", "20 minutes", "1 hour", "1 hour 30 minutes", "2 hours".</summary>
    public static string Minutes(double minutes)
    {
        var m = (int)Math.Round(minutes);
        if (m <= 0)
        {
            return "Never";
        }
        var hours = m / 60;
        var rest = m % 60;
        var h = hours switch { 0 => "", 1 => "1 hour", _ => string.Create(CultureInfo.CurrentCulture, $"{hours} hours") };
        var r = rest switch { 0 => "", 1 => "1 minute", _ => string.Create(CultureInfo.CurrentCulture, $"{rest} minutes") };
        return string.Join(" ", new[] { h, r }.Where(s => s.Length > 0));
    }

    /// <summary>The line under "Hear my voice".</summary>
    public static string HearMyVoice(string kind) => kind == DeviceKinds.Microphone
        ? "Play this microphone in your headphones while you talk"
        : $"Hear yourself in the {NavigationModel.KindNoun(kind)} while you talk";

    /// <summary>
    /// The line under a microphone's on/off switch. It never says that the person can be heard while the microphone's
    /// own button may have muted it.
    /// </summary>
    /// <param name="muted">Muted in Windows.</param>
    /// <param name="hasButton">The microphone tells when its own mute button is used.</param>
    /// <param name="button">Whether that button muted it; null while that isn't known.</param>
    public static string SwitchWords(bool muted, bool hasButton, bool? button) => (muted, button) switch
    {
        (true, true) => "Muted in Windows and on the microphone itself. Nobody can hear you.",
        (true, _) => "Muted. Nobody can hear you.",
        (false, true) => "Muted on the microphone itself. Tap it to be heard.",
        (false, false) => "On. Apps that use it can hear you.",
        (false, null) when hasButton => "On in Windows. Orlum sees a mute on the microphone itself from the next tap.",
        _ => "On in Windows. Orlum can't see a mute on the microphone itself.",
    };

    /// <summary>The line under the microphone volume: null unless it is muted.</summary>
    public static string? MuteWords(bool muted, bool canUnmute, string kind) => !muted ? null
        : canUnmute ? "Muted. Nobody can hear you."
        : $"Muted with the button on the {NavigationModel.KindNoun(kind)}. Nobody can hear you.";
}
