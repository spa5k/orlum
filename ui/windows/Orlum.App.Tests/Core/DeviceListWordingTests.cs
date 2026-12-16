// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;

namespace Orlum.App.Tests.Core;

public sealed class DeviceListWordingTests
{
    [Fact]
    public void WorkingProductSaysOnlyWhatItIs()
    {
        var w = DeviceListWording.Row("Aula F75", DeviceKinds.Keyboard, DeviceStatus.Ok, "hid:1");
        Assert.Equal("Keyboard", w.Line);
        Assert.Equal(DeviceRowTone.Normal, w.Tone);
    }

    [Theory]
    [InlineData("Desk strip", DeviceKinds.LedStrip)]
    [InlineData("Gaming mouse", DeviceKinds.Mouse)]
    [InlineData("Front case lights", DeviceKinds.Light)]
    public void NameThatSaysTheKindNeedsNoLine(string name, string kind) =>
        Assert.Null(DeviceListWording.Row(name, kind, DeviceStatus.Ok, "virtual:1").Line);

    [Fact]
    public void SwitchedOffIsNotTheSameAsUnsupported()
    {
        var off = DeviceListWording.Row("Aula F75", DeviceKinds.Keyboard, DeviceStatus.Unsupported, "hid:1", switchedOff: true);
        Assert.Equal(DeviceListWording.SwitchedOff, off.Line);
        Assert.Equal(DeviceRowTone.Resting, off.Tone);
        // Only a graphics card's lights are off: the card itself goes on.
        Assert.Equal("Graphics card", DeviceListWording.Row("RTX", DeviceKinds.Gpu, DeviceStatus.Ok, "os:1", switchedOff: true).Line);
    }

    [Fact]
    public void TheSwitchNamesTheOtherDevicesItIsFor()
    {
        Assert.Equal(DeviceListWording.ExperimentalText, DeviceListWording.SwitchLine(on: true, lightsOnly: false, []));
        Assert.Contains("lights alone", DeviceListWording.SwitchLine(on: false, lightsOnly: true, []), StringComparison.Ordinal);
        Assert.EndsWith("also for K70, M65.", DeviceListWording.SwitchLine(on: false, lightsOnly: false, ["K70", "M65"]), StringComparison.Ordinal);
    }

    [Fact]
    public void NeverSaysConnected()
    {
        foreach (var kind in DeviceKinds.All)
        {
            var w = DeviceListWording.Row("Thing", kind, DeviceStatus.Ok, "hid:1");
            Assert.DoesNotContain("Connected", w.Line ?? "", StringComparison.OrdinalIgnoreCase);
        }
    }

    [Theory]
    [InlineData(2, "2 sticks")]
    [InlineData(4, "4 sticks")]
    [InlineData(1, null)]
    public void MemoryCountsSticks(int count, string? line) =>
        Assert.Equal(line, DeviceListWording.Row("Memory", DeviceKinds.Dram, DeviceStatus.Ok, "smbus:1", count: count).Line);

    [Fact]
    public void AsleepKeyboardIsCalmAndSaysHowToWakeIt()
    {
        var w = DeviceListWording.Row("Aula F75", DeviceKinds.Keyboard, DeviceStatus.Offline, "hid:1");
        Assert.Equal("Asleep, press a key", w.Line);
        Assert.Equal(DeviceRowTone.Resting, w.Tone);
    }

    [Fact]
    public void HeadsetWithOnlyItsReceiverIsOff()
    {
        var w = DeviceListWording.Row("HyperX Cloud Alpha Wireless", DeviceKinds.Headset, DeviceStatus.Ok, "hid:1", receiverOnly: true);
        Assert.Equal("Headset off", w.Line);
        Assert.Equal(DeviceRowTone.Resting, w.Tone);
    }

    [Fact]
    public void FailedDeviceSaysWhatIsWrongAndWhatToDo()
    {
        var strip = DeviceListWording.Row("Desk strip", DeviceKinds.LedStrip, DeviceStatus.Error, "virtual:1");
        Assert.Equal("Not responding. Unplug it and plug it back in.", strip.Line);
        Assert.Equal(DeviceRowTone.Problem, strip.Tone);

        // Nobody unplugs a graphics card.
        var gpu = DeviceListWording.Row("RTX", DeviceKinds.Gpu, DeviceStatus.Error, "pci:1");
        Assert.Equal("Not responding. Restart your PC to try again.", gpu.Line);
    }

    [Theory]
    [InlineData(DeviceStatus.Busy, DeviceRowTone.Problem)]
    [InlineData(DeviceStatus.AccessDenied, DeviceRowTone.Problem)]
    [InlineData(DeviceStatus.Unsupported, DeviceRowTone.Resting)]
    [InlineData(DeviceStatus.Offline, DeviceRowTone.Resting)]
    public void EveryStateHasWordsAndATone(DeviceStatus status, DeviceRowTone tone)
    {
        var w = DeviceListWording.Row("Desk strip", DeviceKinds.LedStrip, status, "virtual:1");
        Assert.False(string.IsNullOrWhiteSpace(w.Line));
        Assert.Equal(tone, w.Tone);
    }

    [Fact]
    public void SeenButNotControllable()
    {
        var w = DeviceListWording.Row("Thing", DeviceKinds.Other, DeviceStatus.Ok, "hid:1", canControl: false);
        Assert.Equal("Orlum can't control it yet", w.Line);
        Assert.Null(DeviceListWording.TroubleOrNull(DeviceKinds.Other, DeviceStatus.Ok));
    }

    [Theory]
    [InlineData(0, 0, 0, 5, "Nothing new was found. Everything connected is listed.")]
    [InlineData(0, 0, 0, 0, "Nothing new was found.")]
    [InlineData(1, 0, 0, 5, "Found 1 new device.")]
    [InlineData(2, 1, 1, 5, "Found 2 new devices, 1 device is still starting up, 1 device is no longer connected.")]
    [InlineData(0, 0, 2, 3, "2 devices are no longer connected.")]
    public void RescanResultIsOneSentence(int added, int opening, int removed, int total, string expected) =>
        Assert.Equal(expected, DeviceListWording.RescanResult(added, opening, removed, total));

    [Fact]
    public void RescanResultDoesNotSayAllIsWellWhenSomethingNeedsHelp() =>
        Assert.Equal("Nothing new was found.", DeviceListWording.RescanResult(0, 0, 0, 2, needsHelp: 1));

    [Theory]
    [InlineData(0, "No devices found yet")]
    [InlineData(1, "Found 1 device")]
    [InlineData(6, "Found 6 devices")]
    public void FoundCount(int total, string expected) => Assert.Equal(expected, DeviceListWording.FoundCount(total));
}
