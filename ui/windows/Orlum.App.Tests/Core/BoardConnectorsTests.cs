// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text.Json;
using Orlum.App.Services;
using Orlum.Client;
using static Orlum.App.Tests.Core.TestData;

namespace Orlum.App.Tests.Core;

public sealed class BoardConnectorsTests
{
    private static readonly ZoneSummary[] TwoHeaders = [Zone("JARGB 1", 2), Zone("JAF", 3)];

    [Theory]
    [InlineData(1, "1 light")]
    [InlineData(0, "0 lights")]
    [InlineData(60, "60 lights")]
    public void LightCount_Words(int count, string expected) => Assert.Equal(expected, BoardConnectors.LightCount(count));

    [Theory]
    [InlineData("JARGB 1", "Processor cooler", 60, "JARGB 1 connector · 60 lights")]
    [InlineData("JARGB 1", "jargb 1", 60, "60 lights")]
    [InlineData(null, "Main", 1, "1 light")]
    [InlineData(" ", "Main", 2, "2 lights")]
    public void Description_NamesTheConnectorOnlyWhenTheNameDoesNot(string? label, string name, int lights, string expected) =>
        Assert.Equal(expected, BoardConnectors.Description(label, name, lights));

    [Theory]
    [InlineData("JARGB 1", "zone:hid:1/JARGB 1")]
    [InlineData("a/b", "zone:hid:1/\"a/b\"")]
    [InlineData("a,b", "zone:hid:1/\"a,b\"")]
    public void ZoneSelector_QuotesWhenNeeded(string zone, string expected) =>
        Assert.Equal(expected, BoardConnectors.ZoneSelector("hid:1", zone));

    [Fact]
    public void CanSetAlone_OnlyForColoursAndOff()
    {
        Assert.True(BoardConnectors.CanSetAlone(new StaticSource(["#ff0000"])));
        Assert.True(BoardConnectors.CanSetAlone(new OffSource()));
        Assert.False(BoardConnectors.CanSetAlone(null));
        Assert.False(BoardConnectors.CanSetAlone(new ExternalSource()));
        Assert.False(BoardConnectors.CanSetAlone(Effect("rainbow-wave")));
        Assert.False(BoardConnectors.CanSetAlone(new HardwareModeSource("Rainbow", new ModeSettings())));
    }

    [Fact]
    public void ColourPerZone_SplitsAListByZone()
    {
        var source = new StaticSource(["#ff0000", "#FF0000", "#00ff00", "#00ff00", "#00ff00"]);
        var colours = BoardConnectors.ColourPerZone(TwoHeaders, source);
        Assert.NotNull(colours);
        Assert.Equal("#ff0000", colours["JARGB 1"]);
        Assert.Equal("#00ff00", colours["JAF"]);
    }

    [Fact]
    public void ColourPerZone_OneColourForAll()
    {
        var colours = BoardConnectors.ColourPerZone(TwoHeaders, new StaticSource(["#123456"]));
        Assert.NotNull(colours);
        Assert.All(colours.Values, c => Assert.Equal("#123456", c));
    }

    [Fact]
    public void ColourPerZone_NullWhenAZoneHasSeveralColours()
    {
        var source = new StaticSource(["#ff0000", "#0000ff", "#00ff00", "#00ff00", "#00ff00"]);
        Assert.Null(BoardConnectors.ColourPerZone(TwoHeaders, source));
        Assert.Null(BoardConnectors.ColourPerZone(TwoHeaders, Effect("breathing")));
    }

    [Fact]
    public void CanRestore_KnownLooksOnly()
    {
        Assert.True(BoardConnectors.CanRestore(TwoHeaders, new OffSource()));
        Assert.True(BoardConnectors.CanRestore(TwoHeaders, Effect("breathing", ("color", "#ff0000"))));
        Assert.True(BoardConnectors.CanRestore(TwoHeaders, new HardwareModeSource("Rainbow", new ModeSettings())));
        Assert.True(BoardConnectors.CanRestore(TwoHeaders, new StaticSource(["#ff0000"])));
        Assert.False(BoardConnectors.CanRestore(TwoHeaders, new StaticSource(["#ff0000", "#0000ff", "#00ff00", "#00ff00", "#00ff00"])));
        Assert.False(BoardConnectors.CanRestore(TwoHeaders, null));
        Assert.False(BoardConnectors.CanRestore(TwoHeaders, new ExternalSource()));
        Assert.False(BoardConnectors.CanRestore(TwoHeaders, new UnknownSource("x", JsonDocument.Parse("{}").RootElement)));
    }
}
