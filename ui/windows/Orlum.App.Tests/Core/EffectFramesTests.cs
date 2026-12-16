// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text.Json;
using Orlum.App.Services;
using Orlum.Client;

namespace Orlum.App.Tests.Core;

/// <summary>
/// The app draws effects exactly as the service does: both are checked against
/// <c>crates/orlum-effects/testdata/frames.json</c>, which the service's own tests write.
/// </summary>
public sealed class EffectFramesTests
{
    private static readonly Lazy<List<Frame>> Frames = new(() =>
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(PathIn(dir)))
        {
            dir = dir.Parent;
        }
        Assert.NotNull(dir);
        return JsonSerializer.Deserialize<List<Frame>>(File.ReadAllText(PathIn(dir)), JsonSerializerOptions.Web)!;
    });

    private static string PathIn(DirectoryInfo dir) => Path.Combine(dir.FullName, "crates", "orlum-effects", "testdata", "frames.json");

    public static TheoryData<string> Effects => [.. EffectWords.Order];

    [Theory]
    [MemberData(nameof(Effects))]
    public void Draws_the_services_frames(string effect)
    {
        var frames = Frames.Value.Where(f => f.Effect == effect).ToList();
        Assert.NotEmpty(frames);
        foreach (var f in frames)
        {
            var points = new NormalizedPoint[f.Width * f.Height];
            for (var i = 0; i < points.Length; i++)
            {
                points[i] = new((i % f.Width + 0.5f) / f.Width, (i / f.Width + 0.5f) / f.Height);
            }
            var drawn = EffectPreview.RenderEffect(effect, f.Params, points, f.T);
            for (var i = 0; i < drawn.Length; i++)
            {
                Assert.True(ColorUtil.TryParseHex(f.Colors[i], out var r, out var g, out var b));
                var off = Math.Max(Math.Abs(r - drawn[i].R), Math.Max(Math.Abs(g - drawn[i].G), Math.Abs(b - drawn[i].B)));
                Assert.True(off <= 1, $"{effect} {f.Width}x{f.Height} t={f.T} light {i}: service {f.Colors[i]}, app {drawn[i].ToHex()}");
            }
        }
    }

    [Fact]
    public void Every_effect_of_the_service_has_a_name_and_a_group()
    {
        foreach (var id in Frames.Value.Select(f => f.Effect).Distinct())
        {
            Assert.NotNull(EffectWords.For(id));
            Assert.NotNull(EffectWords.Group(id));
        }
    }

    private sealed record Frame(string Effect, Dictionary<string, JsonElement> Params, int Width, int Height, double T, string[] Colors);
}
