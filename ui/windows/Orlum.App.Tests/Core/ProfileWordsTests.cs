// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;

namespace Orlum.App.Tests.Core;

public sealed class ProfileWordsTests
{
    private static readonly string[] Four = ["work", "evening", "gaming", "off"];

    [Fact]
    public void Move_OnePlace_KeepsTheOthersInOrder()
    {
        Assert.Equal(["evening", "work", "gaming", "off"], ProfileWords.Move(Four, "evening", -1));
        Assert.Equal(["work", "gaming", "evening", "off"], ProfileWords.Move(Four, "evening", +1));
    }

    [Fact]
    public void Move_PastAnEnd_OrUnknown_IsNull()
    {
        Assert.Null(ProfileWords.Move(Four, "work", -1));
        Assert.Null(ProfileWords.Move(Four, "off", +1));
        Assert.Null(ProfileWords.Move(Four, "party", +1));
    }

    [Fact]
    public void OrderChanges_WritesOnlyWhatDiffers()
    {
        var current = new Dictionary<string, int?> { ["work"] = 10, ["evening"] = 30, ["gaming"] = null, ["off"] = 40 };
        var changes = ProfileWords.OrderChanges(Four, current);
        Assert.Equal([("evening", 20), ("gaming", 30)], changes);
    }

    [Fact]
    public void SameName_IgnoresCaseAndSpaces_AndTheProfileBeingRenamed()
    {
        (string, string)[] profiles = [("work", "Work"), ("movie-night", "Movie night")];
        Assert.Equal("movie-night", ProfileWords.SameName("  movie NIGHT ", profiles));
        Assert.Null(ProfileWords.SameName("Movie night", profiles, except: "movie-night"));
        Assert.Null(ProfileWords.SameName("Party", profiles));
        Assert.Null(ProfileWords.SameName("   ", profiles));
    }

    [Fact]
    public void NotOn_NamesOneOrTwoDevices_ThenCounts()
    {
        Assert.Equal("", ProfileWords.NotOn([]));
        Assert.Equal("Not on Aula F75", ProfileWords.NotOn(["Aula F75"]));
        Assert.Equal("Not on Aula F75 or Desk strip", ProfileWords.NotOn(["Aula F75", "Desk strip"]));
        Assert.Equal("Not on 3 devices", ProfileWords.NotOn(["a", "b", "c"]));
    }

    [Fact]
    public void Devices_CountsInWords()
    {
        Assert.Null(ProfileWords.Devices(null));
        Assert.Equal("1 device", ProfileWords.Devices(1));
        Assert.Equal("4 devices", ProfileWords.Devices(4));
    }
}
