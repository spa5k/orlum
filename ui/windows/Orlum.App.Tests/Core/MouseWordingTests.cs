// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;

namespace Orlum.App.Tests.Core;

public sealed class MouseWordingTests
{
    [Theory]
    [InlineData("buttons.1.action", 1)]
    [InlineData("buttons.12", 12)]
    [InlineData("buttons.x.action", 0)]
    [InlineData("pointer.dpi", 0)]
    [InlineData("buttons.", 0)]
    public void ButtonNumber_ReadsTheNumber(string id, int expected) =>
        Assert.Equal(expected, MouseWording.ButtonNumber(id));

    [Fact]
    public void FiveButtons_AllHaveTheirOwnRow()
    {
        var (open, side) = MouseWording.SplitButtons([5, 1, 2, 3, 4]);
        Assert.Equal([1, 2, 3, 4, 5], open);
        Assert.Empty(side);
    }

    [Fact]
    public void MmoMouse_FoldsTheSideGridAway()
    {
        var (open, side) = MouseWording.SplitButtons(Enumerable.Range(1, 15));
        Assert.Equal([1, 2, 3], open);
        Assert.Equal(Enumerable.Range(4, 12), side);
    }

    [Fact]
    public void NoButtons_NothingToShow()
    {
        var (open, side) = MouseWording.SplitButtons([]);
        Assert.Empty(open);
        Assert.Empty(side);
    }

    [Fact]
    public void SideSummary_SaysWhatIsInUse()
    {
        Assert.Equal("12 buttons, none in use", MouseWording.SideSummary(Enumerable.Repeat<string?>("none", 12).ToList()));
        Assert.Equal("3 buttons, 1 in use", MouseWording.SideSummary(["back", "none", "none"]));
        Assert.Equal("2 buttons, all in use", MouseWording.SideSummary(["back", "forward"]));
        Assert.Equal("1 button, 1 in use", MouseWording.SideSummary(["back"]));
        Assert.Equal("2 buttons, none in use", MouseWording.SideSummary([null, "none"]));
    }

    [Fact]
    public void OnlyClick_WhenNoOtherButtonClicks()
    {
        var actions = new Dictionary<int, string?> { [1] = "click", [2] = "right_click", [3] = "middle_click" };
        Assert.True(MouseWording.IsOnlyClick(1, actions));
        Assert.False(MouseWording.IsOnlyClick(2, actions));
        actions[4] = "click";
        Assert.False(MouseWording.IsOnlyClick(1, actions));
    }

    [Fact]
    public void PollingRate_WordsFitWhatCanBeChanged()
    {
        Assert.DoesNotContain("battery", MouseWording.PollingRateDescription(canChange: false, hasBattery: true), StringComparison.Ordinal);
        Assert.Contains("battery", MouseWording.PollingRateDescription(canChange: true, hasBattery: true), StringComparison.Ordinal);
        Assert.DoesNotContain("battery", MouseWording.PollingRateDescription(canChange: true, hasBattery: false), StringComparison.Ordinal);
    }

    [Fact]
    public void SleepChoices_RoundMinutesInRange()
    {
        Assert.Equal([1d, 2, 3, 5, 10, 15, 20, 30], MouseWording.SleepChoices(1, 30, 1, 5));
        Assert.Equal([1d, 2, 3, 5, 7, 10, 15, 20, 30], MouseWording.SleepChoices(1, 30, 1, 7));
        Assert.Equal([5d, 10, 15, 20, 30, 45, 60], MouseWording.SleepChoices(5, 60, 5, null));
        Assert.Equal([2d, 3, 4], MouseWording.SleepChoices(2, 4, 1, null));
    }

    [Theory]
    [InlineData(1, "1 minute")]
    [InlineData(5, "5 minutes")]
    [InlineData(60, "1 hour")]
    [InlineData(90, "90 minutes")]
    [InlineData(120, "2 hours")]
    public void Minutes_ReadNaturally(double minutes, string expected) =>
        Assert.Equal(expected, MouseWording.Minutes(minutes));
}
