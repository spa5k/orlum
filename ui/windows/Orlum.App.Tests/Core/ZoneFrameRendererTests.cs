// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;
using static Orlum.App.Tests.Core.TestData;

namespace Orlum.App.Tests.Core;

public sealed class ZoneFrameRendererTests
{
    private static readonly ZoneSummary[] Zones = [Zone("strip", 5), Zone("logo", 2, "single"), Zone("empty", 0), Zone("ring", 3)];

    [Fact]
    public void MatchesTheAllocatingZoneFrame()
    {
        var renderer = new ZoneFrameRenderer();
        Source[] sources =
        [
            new StaticSource(["#ff0000", "#00ff00", "#0000ff"]),
            Effect(EffectPreview.RainbowWaveId),
            Effect(EffectPreview.BreathingId, ("color", "#ff8800")),
            new HardwareModeSource("wave", new ModeSettings { Colors = ["#ff0000", "#00ffff"] }),
            new OffSource(),
        ];
        foreach (var source in sources)
        {
            foreach (var t in new[] { 0.0, 0.7, 3.2 })
            {
                renderer.Render(Zones, source, 0.8f, t);
                var expected = DevicePreview.ZoneFrame(Zones, source, 0.8f, t);
                Assert.Equal(Zones.Length, renderer.Zones.Count);
                for (var i = 0; i < renderer.Zones.Count; i++)
                {
                    Assert.Equal(expected[renderer.Zones[i].Name], renderer.ZoneColors(i).ToArray());
                }
            }
        }
    }

    [Fact]
    public void BuildsTheLayoutOncePerZoneSignature()
    {
        var renderer = new ZoneFrameRenderer();
        for (var i = 0; i < 10; i++)
        {
            // Equal but not the same objects, as after a device refresh.
            renderer.Render([Zone("strip", 5), Zone("logo", 2, "single")], Effect(EffectPreview.RainbowWaveId), 1f, i / 30.0);
        }
        Assert.Equal(1, renderer.LayoutBuilds);

        renderer.Render([Zone("strip", 6), Zone("logo", 2, "single")], null, 1f, 0);
        Assert.Equal(2, renderer.LayoutBuilds);
        Assert.Equal(8, renderer.Frame.Length);
        Assert.Equal(new ZoneSlice("logo", 6, 2), renderer.Zones[1]);

        renderer.Render([Zone("strip", 6), Zone("logo", 2, "linear")], null, 1f, 0);
        Assert.Equal(3, renderer.LayoutBuilds);
    }

    [Fact]
    public void RenderSource_SpanOverload_WritesOnlyThePositions()
    {
        var positions = EffectPreview.BuildLinearLayout(2);
        var buffer = new SrgbColor[3];
        buffer[2] = new SrgbColor(1, 2, 3);
        EffectPreview.RenderSource(new StaticSource(["#ffffff"]), 1f, positions, 0, buffer);
        Assert.Equal([SrgbColor.White, SrgbColor.White, new SrgbColor(1, 2, 3)], buffer);
        Assert.Throws<ArgumentException>(() => EffectPreview.RenderSource(null, 1f, positions, 0, new SrgbColor[1]));
    }
}

public sealed class PreviewTextCacheTests
{
    [Fact]
    public void ReusesTheTextUntilCountSourceOrEffectNameChange()
    {
        var cache = new PreviewTextCache();
        // Effects the app knows get its own words; others keep the name the service gives them.
        Assert.Equal("Preview: 10 lights, rainbow wave", cache.Get(10, Effect(EffectPreview.RainbowWaveId), null));

        var source = Effect("twinkle");
        var effects = new List<EffectInfo> { new() { Id = "twinkle", Name = "Twinkle" } };
        var first = cache.Get(10, source, effects);
        Assert.Equal("Preview: 10 lights, twinkle", first);
        Assert.Same(first, cache.Get(10, source, effects));

        // The store updates its effects list in place.
        effects[0] = effects[0] with { Name = "Night sky" };
        Assert.Equal("Preview: 10 lights, night sky", cache.Get(10, source, effects));
        Assert.Equal("Preview: 1 light, night sky", cache.Get(1, source, effects));
        Assert.Equal("Preview: 1 light, off", cache.Get(1, new OffSource(), effects));
    }
}
