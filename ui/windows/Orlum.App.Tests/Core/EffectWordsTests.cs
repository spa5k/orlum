// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text.Json;
using Orlum.App.Services;
using Orlum.Client;

namespace Orlum.App.Tests.Core;

public sealed class EffectWordsTests
{
    private static ParamSpec Number(string key, double min, double max, double value) => new()
    {
        Key = key,
        Type = ParamTypes.Number,
        Min = min,
        Max = max,
        Default = JsonSerializer.SerializeToElement(value),
    };

    [Fact]
    public void Speed_OfAPeriod_IsTheDefaultInTheMiddleAndShorterWhenFaster()
    {
        var period = Number(EffectSpeed.PeriodKey, 0.5, 60, 5);
        Assert.Equal(5, EffectSpeed.ValueAt(period, 50));
        Assert.Equal(20, EffectSpeed.ValueAt(period, 0));
        Assert.Equal(1.25, EffectSpeed.ValueAt(period, 100));
        Assert.Equal("Medium", EffectSpeed.Describe(period, EffectSpeed.PositionOf(period, 5)));
    }

    [Fact]
    public void Speed_OfAFrequency_StandsStillAtZero()
    {
        var speed = Number(EffectSpeed.FrequencyKey, 0, 2, 0);
        Assert.Equal(0, EffectSpeed.ValueAt(speed, 0));
        Assert.Equal(0.5, EffectSpeed.ValueAt(speed, 100));
        Assert.Equal(0, EffectSpeed.PositionOf(speed, 0));
        Assert.Equal("Still", EffectSpeed.Describe(speed, 0));
    }

    [Theory]
    [InlineData(0)]
    [InlineData(25)]
    [InlineData(70)]
    [InlineData(100)]
    public void Speed_PositionsSurviveARoundTrip(double position)
    {
        foreach (var spec in new[]
        {
            Number(EffectSpeed.PeriodKey, 0.5, 30, 4),
            Number(EffectSpeed.PeriodKey, 1, 120, 10),
            Number(EffectSpeed.FrequencyKey, 0, 2, 0),
        })
        {
            Assert.Equal(position, EffectSpeed.PositionOf(spec, EffectSpeed.ValueAt(spec, position)));
        }
    }

    [Fact]
    public void Speed_StaysInsideWhatTheEffectAllows()
    {
        var spec = Number(EffectSpeed.PeriodKey, 3, 6, 5);
        Assert.Equal(6, EffectSpeed.ValueAt(spec, 0));
        Assert.Equal(3, EffectSpeed.ValueAt(spec, 100));
        Assert.Equal(0, EffectSpeed.PositionOf(spec, 600));
    }

    [Fact]
    public void Setting_UsesPlainWordsAndFallsBackToTheServicesLabel()
    {
        Assert.Equal("Speed", EffectWords.Setting(Number(EffectSpeed.PeriodKey, 1, 2, 1)).Title);
        Assert.Equal("Sparkle", EffectWords.Setting(new ParamSpec { Key = "sparkle_rate", Label = "Sparkle" }).Title);
        Assert.Equal("Sparkle rate", EffectWords.Setting(new ParamSpec { Key = "sparkle_rate" }).Title);
    }

    [Fact]
    public void Sorted_PutsTheBuiltInEffectsFirst()
    {
        EffectInfo[] effects = [new() { Id = "zap" }, new() { Id = EffectPreview.GradientId }, new() { Id = EffectPreview.StaticId }];
        Assert.Equal([EffectPreview.StaticId, EffectPreview.GradientId, "zap"], EffectWords.Sorted(effects).Select(e => e.Id));
    }
}
