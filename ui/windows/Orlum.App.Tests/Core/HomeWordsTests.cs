// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;

namespace Orlum.App.Tests.Core;

public sealed class HomeWordsTests
{
    [Theory]
    [InlineData(4, "Good evening")]
    [InlineData(5, "Good morning")]
    [InlineData(12, "Good afternoon")]
    [InlineData(18, "Good evening")]
    public void Greeting_FollowsTheTimeOfDay(int hour, string expected) =>
        Assert.Equal(expected, HomeWords.Greeting(new DateTime(2026, 12, 16, hour, 0, 0, DateTimeKind.Local)));

    [Theory]
    [InlineData(0, 0, "Welcome to Orlum")]
    [InlineData(1, 0, "1 device · everything is working")]
    [InlineData(5, 1, "5 devices · 1 thing needs attention")]
    [InlineData(5, 3, "5 devices · 3 things need attention")]
    public void StatusLine_SaysHowManyAndWhatNeedsAttention(int devices, int attention, string expected) =>
        Assert.Equal(expected, HomeWords.StatusLine(devices, attention));

    [Fact]
    public void Lights_SayWhatIsOnAndWhere()
    {
        Assert.Equal(("Lights off", ""), HomeWords.Lights([], 3, "Evening"));
        Assert.Equal(("Rainbow wave", ""), HomeWords.Lights(["Rainbow wave"], 1, null));
        Assert.Equal(("Rainbow wave", "On both devices"), HomeWords.Lights(["Rainbow wave", "Rainbow wave"], 2, null));
        Assert.Equal(("Red", "On all 3 devices"), HomeWords.Lights(["Red", "Red", "Red"], 3, null));
        Assert.Equal(("Different looks", "On both devices"), HomeWords.Lights(["Red", "Blue"], 2, null));
        Assert.Equal(("Evening", "Breathing, orange on 2 of 3 devices"), HomeWords.Lights(["Breathing, orange", "Breathing, orange"], 3, "Evening"));
        Assert.Equal(("Work", "White"), HomeWords.Lights(["White"], 1, "Work"));
    }

    [Fact]
    public void DeviceLine_LeadsWithTheKindAndOneFact()
    {
        Assert.Equal("Mouse · Battery 78%", HomeWords.DeviceLine("Mouse", 1, null, "78%", null, "Red"));
        Assert.Equal("Graphics card · 51 °C", HomeWords.DeviceLine("Graphics card", 1, null, null, "51 °C", null));
        Assert.Equal("Keyboard · Rainbow wave", HomeWords.DeviceLine("Keyboard", 1, null, null, null, "Rainbow wave"));
        Assert.Equal("Keyboard · Not responding", HomeWords.DeviceLine("Keyboard", 1, "Not responding", null, null, "Red"));
        Assert.Equal("2 sticks · Red", HomeWords.DeviceLine("Memory", 2, null, null, null, "Red"));
        Assert.Equal("Microphone", HomeWords.DeviceLine("Microphone", 1, null, null, null, null));
    }

    [Theory]
    [InlineData(14.0, false, true)]
    [InlineData(14.0, true, false)]
    [InlineData(15.0, false, false)]
    [InlineData(null, false, false)]
    public void IsLowBattery_BelowFifteenAndNotCharging(double? level, bool charging, bool expected) =>
        Assert.Equal(expected, HomeWords.IsLowBattery(level, charging));

    [Fact]
    public void LowBatteryWords_SayWhatToDo()
    {
        var words = HomeWords.LowBatteryWords("Aula SC900 Pro", 12);
        Assert.Equal("Aula SC900 Pro battery is low (12%)", words.Title);
        Assert.Null(words.Action);
    }

    [Fact]
    public void DeviceWords_OnlyForDevicesThatNeedSomething()
    {
        Assert.Null(HomeWords.DeviceWords("Mouse", DeviceStatus.Ok, false));
        Assert.Null(HomeWords.DeviceWords("Mouse", DeviceStatus.Offline, true));
        Assert.Null(HomeWords.DeviceWords("Mouse", DeviceStatus.Unsupported, false));

        var broken = HomeWords.DeviceWords("Aula F75", DeviceStatus.Error, false)!;
        Assert.Equal("Aula F75 isn't responding", broken.Title);
        Assert.Equal("Try again", broken.Action);

        var denied = HomeWords.DeviceWords("Aula F75", DeviceStatus.AccessDenied, false)!;
        Assert.Equal("Aula F75 needs permission", denied.Title);
        Assert.Equal("Open", denied.Action);
    }

    [Fact]
    public void ConflictWords_NameTheApps()
    {
        Assert.Null(HomeWords.ConflictWords([]));
        Assert.Equal("OpenRGB is running", HomeWords.ConflictWords(["OpenRGB"])!.Title);
        Assert.Equal("OpenRGB and iCUE are running", HomeWords.ConflictWords(["OpenRGB", "iCUE"])!.Title);
        Assert.Equal("OpenRGB, iCUE and 1 more are running", HomeWords.ConflictWords(["OpenRGB", "iCUE", "SignalRGB"])!.Title);
    }
}
