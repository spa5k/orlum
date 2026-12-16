// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;

namespace Orlum.App.Tests.Core;

public sealed class MicLevelTests
{
    [Theory]
    [InlineData(0, 0)]
    [InlineData(-1, 0)]
    [InlineData(1, 1)]
    [InlineData(2, 1)]
    [InlineData(0.001, 0)] // -60 dB is below the floor
    public void FromPeak_MapsDecibelsOntoZeroToOne(double peak, double expected) =>
        Assert.Equal(expected, MicLevel.FromPeak(peak), 3);

    [Fact]
    public void FromPeak_HalfwayIsMinus27Decibels() =>
        Assert.Equal(0.5, MicLevel.FromPeak(Math.Pow(10, -27.0 / 20)), 3);

    [Fact]
    public void Smooth_RisesAtOnceAndFallsSlowly()
    {
        Assert.Equal(0.8, MicLevel.Smooth(0.2, 0.8), 6);
        Assert.Equal(0.76, MicLevel.Smooth(0.8, 0.1), 6);
    }

    [Theory]
    [InlineData(0.0, 0)]
    [InlineData(0.5, 12)]
    [InlineData(1.0, 24)]
    [InlineData(1.5, 24)]
    public void LitBars_WhileTesting(double level, int expected) => Assert.Equal(expected, MicLevel.LitBars(level, 24, running: true));

    [Theory]
    [InlineData(0.0)]
    [InlineData(0.7)]
    [InlineData(1.0)]
    public void LitBars_NoneWhileNoTestRuns(double level) => Assert.Equal(0, MicLevel.LitBars(level, 24, running: false));

    [Theory]
    [InlineData(0.05, "Can't hear you yet")]
    [InlineData(0.3, "Quiet")]
    [InlineData(0.6, "Good level")]
    [InlineData(0.95, "Too loud")]
    public void Words_GiveAdvice(double level, string start) => Assert.StartsWith(start, MicLevel.Words(level), StringComparison.Ordinal);

    [Theory]
    [InlineData("Microphone (2- Razer Seiren V3 Mini)", "Razer Seiren V3 Mini")]
    [InlineData("Microphone (HyperX Cloud Alpha Wireless)", "HyperX Cloud Alpha Wireless")]
    [InlineData("Headset Microphone", "Headset Microphone")]
    public void FriendlyName_DropsTheWindowsWrapping(string windows, string expected) => Assert.Equal(expected, MicLevel.FriendlyName(windows));
}
