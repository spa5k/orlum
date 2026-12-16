// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;

namespace Orlum.App.Tests.Core;

public sealed class SceneWordsTests
{
    private static readonly string[] Four = ["work", "evening", "gaming", "off"];

    [Fact]
    public void Move_OnePlace_KeepsTheOthersInOrder()
    {
        Assert.Equal(["evening", "work", "gaming", "off"], SceneWords.Move(Four, "evening", -1));
        Assert.Equal(["work", "gaming", "evening", "off"], SceneWords.Move(Four, "evening", +1));
    }

    [Fact]
    public void Move_PastAnEnd_OrUnknown_IsNull()
    {
        Assert.Null(SceneWords.Move(Four, "work", -1));
        Assert.Null(SceneWords.Move(Four, "off", +1));
        Assert.Null(SceneWords.Move(Four, "party", +1));
    }

    [Fact]
    public void OrderChanges_WritesOnlyWhatDiffers()
    {
        var current = new Dictionary<string, int?> { ["work"] = 10, ["evening"] = 30, ["gaming"] = null, ["off"] = 40 };
        var changes = SceneWords.OrderChanges(Four, current);
        Assert.Equal([("evening", 20), ("gaming", 30)], changes);
    }

    [Fact]
    public void SameName_IgnoresCaseAndSpaces_AndTheSceneBeingRenamed()
    {
        (string, string)[] scenes = [("work", "Work"), ("movie-night", "Movie night")];
        Assert.Equal("movie-night", SceneWords.SameName("  movie NIGHT ", scenes));
        Assert.Null(SceneWords.SameName("Movie night", scenes, except: "movie-night"));
        Assert.Null(SceneWords.SameName("Party", scenes));
        Assert.Null(SceneWords.SameName("   ", scenes));
    }

    [Fact]
    public void NotOn_NamesOneOrTwoDevices_ThenCounts()
    {
        Assert.Equal("", SceneWords.NotOn([]));
        Assert.Equal("Not on Aula F75", SceneWords.NotOn(["Aula F75"]));
        Assert.Equal("Not on Aula F75 or Desk strip", SceneWords.NotOn(["Aula F75", "Desk strip"]));
        Assert.Equal("Not on 3 devices", SceneWords.NotOn(["a", "b", "c"]));
    }

    [Fact]
    public void Devices_CountsInWords()
    {
        Assert.Null(SceneWords.Devices(null));
        Assert.Equal("1 device", SceneWords.Devices(1));
        Assert.Equal("4 devices", SceneWords.Devices(4));
    }
}
