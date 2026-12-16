// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;

namespace Orlum.App.Tests.Core;

public sealed class LightGroupWordsTests
{
    [Fact]
    public void Lights_IsSingularForOne()
    {
        Assert.Equal("1 light", LightGroupWords.Lights(1));
        Assert.Equal("300 lights", LightGroupWords.Lights(300));
    }

    [Fact]
    public void Sticks_SaysTheLightCountOnceWhenEqual()
    {
        Assert.Equal("1 stick with 8 lights", LightGroupWords.Sticks([8]));
        Assert.Equal("4 sticks, 8 lights each", LightGroupWords.Sticks([8, 8, 8, 8]));
        Assert.Equal("3 sticks, 8, 8 and 10 lights", LightGroupWords.Sticks([8, 8, 10]));
    }

    [Fact]
    public void Merge_SaysEqualFactsOnceAndNamesTheSticksWhenTheyDiffer()
    {
        var merged = LightGroupWords.Merge(
        [
            [("Maker", "Kingston"), ("Model", "Fury"), ("Device id", "a")],
            [("Maker", "Kingston"), ("Model", "Fury RGB"), ("Device id", "b")],
        ]);
        Assert.Equal(
            [("Maker", "Kingston"), ("Model", "Stick 1: Fury\nStick 2: Fury RGB"), ("Device id", "Stick 1: a\nStick 2: b")],
            merged);
    }

    [Fact]
    public void Merge_LeavesOutBlankFactsAndKeepsOneKnownValue()
    {
        var merged = LightGroupWords.Merge(
        [
            [("Firmware", null), ("Maker", "")],
            [("Firmware", "1.2"), ("Maker", null)],
        ]);
        Assert.Equal([("Firmware", "1.2")], merged);
    }
}
