// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;
using static Orlum.App.Tests.Core.TestData;

namespace Orlum.App.Tests.Core;

public sealed class DevicePreviewTests
{
    private static readonly ZoneSummary[] StripAndLogo = [Zone("strip", 2), Zone("logo", 1, "single")];

    [Fact]
    public void ZoneFrame_SplitsOneFrameByZoneInDaemonOrder()
    {
        var frame = DevicePreview.ZoneFrame(StripAndLogo, new StaticSource(["#ff0000", "#00ff00", "#0000ff"]), 1f, 0);
        Assert.Equal([new SrgbColor(255, 0, 0), new SrgbColor(0, 255, 0)], frame["strip"]);
        Assert.Equal([new SrgbColor(0, 0, 255)], frame["logo"]);
        Assert.Empty(DevicePreview.ZoneFrame([], new StaticSource(["#ff0000"]), 1f, 0));
    }

    [Fact]
    public void StaticZoneColors_PicksTheZonesShareOfAPerLightList()
    {
        var source = new StaticSource(["#ff0000", "#00ff00", "#0000ff"]);
        Assert.Equal(["#0000ff"], DevicePreview.StaticZoneColors(StripAndLogo, source, "logo"));
        Assert.Equal(["#ff0000", "#00ff00"], DevicePreview.StaticZoneColors(StripAndLogo, source, "strip"));
        Assert.Null(DevicePreview.StaticZoneColors(StripAndLogo, source, "missing"));
        Assert.Null(DevicePreview.StaticZoneColors(StripAndLogo, new OffSource(), "strip"));
    }

    [Fact]
    public void IsZoneLit_TreatsAllBlackStaticZonesAndOffAsDark()
    {
        var zones = new[] { Zone("a", 1), Zone("b", 1) };
        var source = new StaticSource(["#ff0000", "#000000"]);
        Assert.True(DevicePreview.IsZoneLit(zones, source, "a"));
        Assert.False(DevicePreview.IsZoneLit(zones, source, "b"));
        Assert.False(DevicePreview.IsZoneLit(zones, new OffSource(), "a"));
        Assert.True(DevicePreview.IsZoneLit(zones, null, "a"));
    }

    [Fact]
    public void Describe_UsesPlainWords()
    {
        Assert.Equal("Not set by Orlum", DevicePreview.Describe(null));
        Assert.Equal("Off", DevicePreview.Describe(new OffSource()));
        Assert.Equal("Off", DevicePreview.Describe(new StaticSource(["#000000"])));
        Assert.Equal("Red", DevicePreview.Describe(new StaticSource(["#ff0000", "#FF0000"])));
        Assert.Equal("Several colours", DevicePreview.Describe(new StaticSource(["#ff0000", "#00ff00"])));
        Assert.Equal("Breathing, blue", DevicePreview.Describe(Effect("breathing", ("color", "#0000ff"))));
        Assert.Equal("Built-in effect: Color cycle", DevicePreview.Describe(new HardwareModeSource("color_cycle", new ModeSettings())));
    }

    [Fact]
    public void PreviewText_CountsLightsAndLowersTheLook()
    {
        Assert.Equal("Preview: 1 light, rainbow wave", DevicePreview.PreviewText(1, Effect("rainbow-wave")));
        Assert.Equal("Preview: 60 lights, red", DevicePreview.PreviewText(60, new StaticSource(["#ff0000"])));
    }

    [Theory]
    [InlineData("#000000", "Off")]
    [InlineData("#ffffff", "White")]
    [InlineData("#b0b0b0", "White")]
    [InlineData("#ff0000", "Red")]
    [InlineData("#0000ff", "Blue")]
    [InlineData("#00ff00", "Green")]
    [InlineData("#400000", "Dim red")]
    [InlineData("#ffe0c0", "Warm white")]
    [InlineData("not a colour", "not a colour")]
    public void ColorNames_GivesRoughNames(string hex, string expected) =>
        Assert.Equal(expected, ColorNames.Describe(hex));
}
