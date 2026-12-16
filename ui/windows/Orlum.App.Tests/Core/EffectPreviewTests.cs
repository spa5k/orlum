// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;
using static Orlum.App.Tests.Core.TestData;

namespace Orlum.App.Tests.Core;

public sealed class EffectPreviewTests
{
    private static readonly SrgbColor Red = new(255, 0, 0);
    private static readonly SrgbColor Blue = new(0, 0, 255);
    private static readonly string[] RedToBlue = ["#ff0000", "#0000ff"];

    [Fact]
    public void RenderSource_OffAndUnmanaged_AreBlack()
    {
        var positions = EffectPreview.BuildLinearLayout(4);
        Assert.All(EffectPreview.RenderSource(new OffSource(), 1f, positions, 0), c => Assert.Equal(SrgbColor.Black, c));
        Assert.All(EffectPreview.RenderSource(null, 1f, positions, 0), c => Assert.Equal(SrgbColor.Black, c));
    }

    [Fact]
    public void RenderSource_StaticColourList_FillsPerLightAndRepeatsTheLastColour()
    {
        var positions = EffectPreview.BuildLinearLayout(4);
        var frame = EffectPreview.RenderSource(new StaticSource(["#ff0000", "#0000ff"]), 1f, positions, 0);
        Assert.Equal([Red, Blue, Blue, Blue], frame);
    }

    [Fact]
    public void RenderSource_ScalesBrightnessInLinearLight()
    {
        var positions = EffectPreview.BuildLinearLayout(1);
        var half = EffectPreview.RenderSource(new StaticSource(["#ff0000"]), 0.5f, positions, 0)[0];
        // Half the light is sRGB 188, not 128: brightness is applied before the sRGB transfer curve.
        Assert.Equal(new SrgbColor(188, 0, 0), half);
        Assert.Equal(SrgbColor.Black, EffectPreview.RenderSource(new StaticSource(["#ff0000"]), 0f, positions, 0)[0]);
    }

    [Fact]
    public void RenderSource_HardwareMode_IgnoresBrightness()
    {
        var positions = EffectPreview.BuildLinearLayout(2);
        var mode = new HardwareModeSource("Static", new ModeSettings { Colors = ["#0000ff"] });
        Assert.All(EffectPreview.RenderSource(mode, 0.1f, positions, 0), c => Assert.Equal(Blue, c));
    }

    [Fact]
    public void RenderSource_Gradient_RunsFromTheFirstToTheLastColour()
    {
        var positions = EffectPreview.BuildLinearLayout(16);
        var frame = EffectPreview.RenderSource(Effect(EffectPreview.GradientId, ("colors", RedToBlue)), 1f, positions, 0);
        Assert.True(frame[0].R > 200 && frame[0].B < 60, $"first light {frame[0]}");
        Assert.True(frame[^1].B > 200 && frame[^1].R < 60, $"last light {frame[^1]}");
    }

    [Fact]
    public void RenderEffect_SpanOverload_MatchesTheAllocatingOne()
    {
        var positions = EffectPreview.BuildLinearLayout(10);
        var p = Params(("period_s", 5.0));
        var expected = EffectPreview.RenderEffect(EffectPreview.RainbowWaveId, p, positions, 1.25);
        var buffer = new SrgbColor[10];
        EffectPreview.RenderEffect(EffectPreview.RainbowWaveId, p, positions, 1.25, buffer);
        Assert.Equal(expected, buffer);
    }

    [Fact]
    public void BreathingFades_AndSpectrumCycleChangesOverTime()
    {
        var positions = EffectPreview.BuildLinearLayout(1);
        var breathing = Effect(EffectPreview.BreathingId, ("color", "#ffffff"), ("period_s", 4.0));
        var frames = Enumerable.Range(0, 8).Select(i => EffectPreview.RenderSource(breathing, 1f, positions, i * 0.5)[0].R).ToList();
        Assert.True(frames.Max() - frames.Min() > 100, string.Join(",", frames));

        var cycle = Effect(EffectPreview.SpectrumCycleId, ("period_s", 10.0));
        Assert.NotEqual(EffectPreview.RenderSource(cycle, 1f, positions, 0)[0], EffectPreview.RenderSource(cycle, 1f, positions, 3.3)[0]);
    }

    [Theory]
    [InlineData(EffectPreview.BreathingId, true)]
    [InlineData(EffectPreview.RainbowWaveId, true)]
    [InlineData(EffectPreview.SpectrumCycleId, true)]
    [InlineData(EffectPreview.StaticId, false)]
    [InlineData("unknown-effect", false)]
    public void IsEffectAnimated_KnowsWhichBuiltInsMove(string id, bool animated) =>
        Assert.Equal(animated, EffectPreview.IsEffectAnimated(id));

    [Fact]
    public void Gradient_AnimatesOnlyWithASpeed()
    {
        Assert.False(EffectPreview.IsSourceAnimated(Effect(EffectPreview.GradientId)));
        Assert.True(EffectPreview.IsSourceAnimated(Effect(EffectPreview.GradientId, ("speed", 0.1))));
        Assert.False(EffectPreview.IsSourceAnimated(new StaticSource(["#ffffff"])));
    }

    [Theory]
    [InlineData(true, true, false, true, true)]
    [InlineData(false, true, false, true, false)]
    [InlineData(true, false, false, true, false)]
    [InlineData(true, true, true, true, false)]
    [InlineData(true, true, false, false, false)]
    public void ShouldAnimate_NeedsAVisibleAnimatedPreviewWithMotionOn(bool window, bool page, bool reduced, bool animated, bool expected) =>
        Assert.Equal(expected, EffectPreview.ShouldAnimate(window, page, reduced, animated));

    [Fact]
    public void BuildDeviceLayout_GivesEachZoneARowAndSingleZonesTheCentre()
    {
        var layout = EffectPreview.BuildDeviceLayout([Zone("strip", 4), Zone("logo", 2, "single")]);
        Assert.Equal(6, layout.Length);
        Assert.All(layout[..4], p => Assert.Equal(0.25f, p.Y, 3));
        Assert.Equal([0.125f, 0.375f, 0.625f, 0.875f], layout[..4].Select(p => p.X));
        Assert.All(layout[4..], p => Assert.Equal((0.5f, 0.75f), (p.X, p.Y)));
    }

    [Fact]
    public void SrgbLinearRoundTrip_IsExactForEveryByte()
    {
        for (var v = 0; v < 256; v++)
        {
            var c = new SrgbColor((byte)v, (byte)(255 - v), (byte)(v / 2));
            Assert.Equal(c, EffectPreview.Quantize(EffectPreview.SrgbToLinear(c)));
        }
    }
}
