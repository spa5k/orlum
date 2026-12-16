// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;

namespace Orlum.App.Tests.Core;

public sealed class KeyPaintingTests
{
    [Fact]
    public void Plan_SendsTheCommonestColourFirst()
    {
        var look = new Dictionary<string, string>
        {
            ["w"] = "#FF0000", ["a"] = "#ff0000", ["s"] = "#ff0000", ["d"] = "#ff0000",
            ["q"] = "#ffffff", ["e"] = "#ffffff", ["r"] = "#ffffff", ["t"] = "#ffffff", ["y"] = "#ffffff",
            ["up"] = "#0000ff",
        };
        var (baseColour, others) = KeyPainting.Plan(look);
        Assert.Equal("#ffffff", baseColour);
        Assert.Equal(2, others.Count);
        Assert.Equal("#ff0000", others[0].Hex);
        Assert.Equal(["a", "d", "s", "w"], others[0].Keys);
        Assert.Equal("#0000ff", others[1].Hex);
    }

    [Fact]
    public void Plan_RefusesAnEmptyLook() =>
        Assert.Throws<ArgumentException>(() => KeyPainting.Plan(new Dictionary<string, string>()));

    [Fact]
    public void Painted_ChangesOnlyTheChosenKeys()
    {
        var look = new Dictionary<string, string> { ["a"] = "#111111", ["b"] = "#111111" };
        var painted = KeyPainting.Painted(look, ["a"], "#FF0000", ["a", "b"]);
        Assert.Equal("#ff0000", painted["a"]);
        Assert.Equal("#111111", painted["b"]);
        Assert.Equal("#111111", look["a"]);
    }

    [Fact]
    public void Painted_WithNoKeysChosen_PaintsEveryKey()
    {
        var painted = KeyPainting.Painted(new Dictionary<string, string>(), [], "#00ff00", ["a", "b"]);
        Assert.Equal(2, painted.Count);
        Assert.All(painted.Values, v => Assert.Equal("#00ff00", v));
    }

    [Fact]
    public void Same_ComparesColoursWithoutCase()
    {
        var a = new Dictionary<string, string> { ["a"] = "#FF0000" };
        var b = new Dictionary<string, string> { ["a"] = "#ff0000" };
        Assert.True(KeyPainting.Same(a, b));
        Assert.False(KeyPainting.Same(a, new Dictionary<string, string> { ["a"] = "#00ff00" }));
        Assert.False(KeyPainting.Same(a, null));
    }

    [Theory]
    [InlineData(255, 255, 255, true)]
    [InlineData(255, 241, 220, true)]
    [InlineData(255, 255, 0, true)]
    [InlineData(0, 208, 74, true)]
    [InlineData(0, 0, 0, false)]
    [InlineData(31, 91, 255, false)]
    [InlineData(138, 43, 226, false)]
    public void DarkInk_PicksTheTextThatReadsBetter(byte r, byte g, byte b, bool dark) =>
        Assert.Equal(dark, KeyPainting.DarkInk(r, g, b));

    [Fact]
    public void UndoHistory_GivesBackTheNewestStepAndForgetsPastItsLimit()
    {
        var history = new UndoHistory<int>(limit: 2);
        Assert.False(history.CanUndo);
        history.Push(1);
        history.Push(2);
        history.Push(3);
        Assert.Equal(2, history.Count);
        Assert.True(history.TryPop(out var step));
        Assert.Equal(3, step);
        Assert.True(history.TryPop(out step));
        Assert.Equal(2, step);
        Assert.False(history.TryPop(out _));
    }

    [Theory]
    [InlineData("Number row", "`", true)]
    [InlineData("Number row", "7", true)]
    [InlineData("Number row", "q", false)]
    [InlineData("Function row", "esc", true)]
    [InlineData("Function row", "f12", true)]
    [InlineData("Function row", "fn", false)]
    [InlineData("WASD", "w", true)]
    [InlineData("Arrows", "left", true)]
    [InlineData("Letters", "z", true)]
    [InlineData("Letters", "f1", false)]
    public void QuickSelections_ContainTheirKeys(string group, string id, bool contains) =>
        Assert.Equal(contains, KeyboardLayouts.Groups.Single(g => g.Name == group).Contains(id));

    [Fact]
    public void QuickSelections_AreInPageOrder() =>
        Assert.Equal(["All", "WASD", "Arrows", "Letters", "Number row", "Function row"], KeyboardLayouts.Groups.Select(g => g.Name));
}
