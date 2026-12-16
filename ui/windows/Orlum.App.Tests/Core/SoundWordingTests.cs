// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;

namespace Orlum.App.Tests.Core;

public sealed class SoundWordingTests
{
    [Theory]
    [InlineData(85, false, "85%", "Nearly full.")]
    [InlineData(78, false, "78%", "Plenty of charge left.")]
    [InlineData(20, false, "20%", "Getting low. Charge it when you can.")]
    [InlineData(9, false, "9%", "Low. Charge it soon.")]
    [InlineData(9, true, "9%", "Charging.")]
    [InlineData(100, true, "100%", "Fully charged.")]
    public void Battery_SaysWhatTheLevelMeans(double level, bool charging, string expectedLevel, string expectedMeaning)
    {
        var (shown, meaning) = SoundWording.Battery(level, charging, deviceOff: false, null, null, "headset");
        Assert.Equal(expectedLevel, shown);
        Assert.Equal(expectedMeaning, meaning);
    }

    [Fact]
    public void Battery_OfAHeadsetThatIsOff_ShowsTheLastKnownLevel()
    {
        var (shown, meaning) = SoundWording.Battery(null, false, deviceOff: true, 64, "2 h ago", "headset");
        Assert.Equal("64%", shown);
        Assert.Equal("Last known level, 2 h ago. Turn the headset on to see it now.", meaning);
    }

    [Fact]
    public void Battery_NeverRead_SaysSoWithoutMakingUpALevel()
    {
        Assert.Equal(("Not known yet", "Turn the headset on to see its battery."),
            SoundWording.Battery(null, false, deviceOff: true, null, null, "headset"));
        Assert.Equal(("Not known yet", "The headset hasn't reported its battery yet."),
            SoundWording.Battery(null, false, deviceOff: false, null, null, "headset"));
    }

    [Fact]
    public void AutoOffChoices_StartWithNeverAndCountInMinutesAndHours()
    {
        var choices = SoundWording.AutoOffChoices(0, 60, 5);
        Assert.NotNull(choices);
        Assert.Equal(13, choices.Count);
        Assert.Equal((0, "Never"), choices[0]);
        Assert.Equal((5, "5 minutes"), choices[1]);
        Assert.Equal((60, "1 hour"), choices[^1]);
    }

    [Fact]
    public void AutoOffChoices_TooManySteps_IsNull() => Assert.Null(SoundWording.AutoOffChoices(1, 120, 1));

    [Theory]
    [InlineData(1, "1 minute")]
    [InlineData(90, "1 hour 30 minutes")]
    [InlineData(120, "2 hours")]
    public void Minutes_InWords(double minutes, string expected) => Assert.Equal(expected, SoundWording.Minutes(minutes));

    [Fact]
    public void HearMyVoice_FitsTheDevice()
    {
        Assert.Equal("Hear yourself in the headset while you talk", SoundWording.HearMyVoice(DeviceKinds.Headset));
        Assert.Equal("Play this microphone in your headphones while you talk", SoundWording.HearMyVoice(DeviceKinds.Microphone));
    }

    [Fact]
    public void MuteWords_OnlyWhenMuted()
    {
        Assert.Null(SoundWording.MuteWords(false, true, DeviceKinds.Microphone));
        Assert.Equal("Muted. Nobody can hear you.", SoundWording.MuteWords(true, true, DeviceKinds.Microphone));
        Assert.Equal("Muted with the button on the headset. Nobody can hear you.", SoundWording.MuteWords(true, false, DeviceKinds.Headset));
    }
}
