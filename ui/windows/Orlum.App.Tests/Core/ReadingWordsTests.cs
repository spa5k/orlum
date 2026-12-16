// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;
using Orlum.App.Services;

namespace Orlum.App.Tests.Core;

public sealed class ReadingWordsTests
{
    private static readonly CultureInfo En = CultureInfo.GetCultureInfo("en-GB");

    [Fact]
    public void Verdict_CalmWhenNothingWorks()
    {
        var v = ReadingWords.Verdict([], [new("processor", 7), new("memory", 44)], fans: 3, spinning: 0);
        Assert.Equal("Cool and quiet", v.Title);
        Assert.Equal("Nothing is working hard, so the fans are resting.", v.Detail);
        Assert.Equal(ReadingMood.Calm, v.Mood);
        Assert.Equal("Nothing is working hard right now.", ReadingWords.Verdict([], [], 0, 0).Detail);
    }

    [Fact]
    public void Verdict_HotBeatsBusy()
    {
        var v = ReadingWords.Verdict([new("graphics card", 84), new("processor", 81)], [new("processor", 95)], 2, 2);
        Assert.Equal("Running hot", v.Title);
        Assert.StartsWith("The graphics card is at 84\u00A0°C and the processor is at 81\u00A0°C.", v.Detail, StringComparison.Ordinal);
        Assert.Equal(ReadingMood.Hot, v.Mood);
    }

    [Fact]
    public void Verdict_BusyNamesTheParts()
    {
        var v = ReadingWords.Verdict([new("graphics card", 70)], [new("processor", 90), new("graphics card", 99)], 0, 0);
        Assert.Equal("Working hard", v.Title);
        Assert.StartsWith("The processor and graphics card are busy.", v.Detail, StringComparison.Ordinal);
        Assert.Equal("Doing some work", ReadingWords.Verdict([new("processor", 65)], [], 0, 0).Title);
    }

    [Fact]
    public void Fans_OneLine()
    {
        Assert.Equal(("Resting", "All 3 resting"), ReadingWords.Fans([(0, 0), (0, 0), (0, 0)], En));
        Assert.Equal(("1,200 rpm", "All 2 spinning"), ReadingWords.Fans([(1190, 40), (1214, 40)], En));
        Assert.Equal(("900 rpm", "1 of 3 spinning"), ReadingWords.Fans([(900, 30), (0, 0), (0, null)], En));
        Assert.Equal(("40%", "Spinning"), ReadingWords.Fans([(null, 40)], En));
        Assert.Equal(("Resting", "Not spinning"), ReadingWords.Fans([(0, null)], En));
        Assert.Equal(("", ""), ReadingWords.Fans([], En));
    }

    [Theory]
    [InlineData(570, 600, 30)]   // 30 s of history
    [InlineData(470, 600, 130)]  // just over 2 minutes
    [InlineData(0, 600, 600)]    // full window
    [InlineData(600, 600, 20)]   // only the live point: the shortest span
    public void ChartSpan_FitsTheHistory(double first, double window, double expected) =>
        Assert.Equal(expected, ReadingWords.ChartSpan(first, window));

    [Fact]
    public void Words()
    {
        Assert.Equal("Last minute", ReadingWords.SpanTitle(60));
        Assert.Equal("Last 10 minutes", ReadingWords.SpanTitle(600));
        Assert.Equal("Nearly idle", ReadingWords.Load(3));
        Assert.Equal("Working hard", ReadingWords.Load(90));
        Assert.Equal("Cool", ReadingWords.Temperature(40));
        Assert.Equal("Plenty free", ReadingWords.MemoryUse(44));
        Assert.Equal("Nearly full", ReadingWords.MemoryUse(95));
    }
}
