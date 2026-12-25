// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;

namespace Orlum.App.Tests.Core;

public sealed class LedSelectorsTests
{
    [Theory]
    [InlineData("Logo", "Key: A", "led:hid:1/Logo/Key: A")]
    [InlineData("Top/Bottom", "a/b", "led:hid:1/\"Top/Bottom\"/a/b")]
    [InlineData("", " spaced", "led:hid:1/\"\"/\" spaced\"")]
    [InlineData("a,b", "say \"hi\"", "led:hid:1/\"a,b\"/\"say \\\"hi\\\"\"")]
    [InlineData("back\\slash", "x", "led:hid:1/\"back\\\\slash\"/x")]
    public void Led_QuotesOnlyWhenNeeded(string zone, string led, string expected) =>
        Assert.Equal(expected, LedSelectors.Led("hid:1", zone, led));
}

public sealed class GenerationTests
{
    [Fact]
    public void OnlyTheLatestTicketIsCurrent()
    {
        var g = new Generation();
        var first = g.Next();
        Assert.True(g.IsCurrent(first));
        var second = g.Next();
        Assert.False(g.IsCurrent(first));
        Assert.True(g.IsCurrent(second));
    }
}

public sealed class QuickColoursTests
{
    [Fact]
    public void ListsAreUniqueValidHexColours()
    {
        foreach (var list in new[] { QuickColours.Standard, QuickColours.Wide })
        {
            Assert.All(list, c => Assert.True(Orlum.Client.ColorUtil.TryParseHex(c.Hex, out _, out _, out _), c.Hex));
            Assert.Equal(list.Count, list.Select(c => c.Name).Distinct().Count());
        }
        Assert.Equal(6, QuickColours.Standard.Count);
        Assert.Equal(8, QuickColours.Wide.Count);
    }
}

public sealed class DeviceWordingTests
{
    [Theory]
    [InlineData("Aula SC900 Pro (2.4G receiver)", "SC900 Pro", "Aula SC900 Pro")]
    [InlineData("MSI Mystic Light (MAG X870E TOMAHAWK WIFI (MS-7E59))", "MSI MAG X870E Tomahawk WiFi", "MSI MAG X870E Tomahawk WiFi")]
    [InlineData("HyperX Cloud Alpha Wireless", null, "HyperX Cloud Alpha Wireless")]
    [InlineData("MSI Mystic Light (MS-7E59)", null, "MSI Mystic Light")]
    [InlineData("(no name)", null, "(no name)")]
    public void FriendlyNamePrefersTheProductAndDropsRemarks(string own, string? product, string expected) =>
        Assert.Equal(expected, DeviceWording.FriendlyName(own, product));

    [Theory]
    [InlineData(30, "just now")]
    [InlineData(5 * 60, "5 min ago")]
    [InlineData(3 * 3600, "3 h ago")]
    [InlineData(2 * 86400, "2 d ago")]
    public void Age_InWords(int seconds, string expected)
    {
        var now = new DateTimeOffset(2026, 1, 1, 12, 0, 0, TimeSpan.Zero);
        Assert.Equal(expected, DeviceWording.Age(now.AddSeconds(-seconds), now));
    }

    [Fact]
    public void DisplayName_HidesBusLocations()
    {
        Assert.Equal("Mouse", DeviceWording.DisplayName(@"\\?\hid#vid_1234", "mouse"));
        Assert.Equal("Unknown device", DeviceWording.DisplayName("hid:abcd", "other"));
        Assert.Equal("My strip", DeviceWording.DisplayName("My strip", "led_strip"));
    }
}

public sealed class LatestWinsThrottleTests
{
    [Fact]
    public async Task SendsTheFirstValueAndThenOnlyTheLatest()
    {
        var sent = new List<int>();
        var gate = new TaskCompletionSource();
        var done = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var throttle = new LatestWinsThrottle<int>(TimeSpan.Zero, async (v, _) =>
        {
            lock (sent)
            {
                sent.Add(v);
            }
            if (v == 1)
            {
                await gate.Task;
            }
            if (v == 4)
            {
                done.TrySetResult();
            }
        });

        throttle.Post(1);
        throttle.Post(2);
        throttle.Post(3);
        throttle.Post(4);
        Assert.True(throttle.IsActive);
        gate.SetResult();
        await done.Task.WaitAsync(TimeSpan.FromSeconds(5), TestContext.Current.CancellationToken);

        Assert.Equal([1, 4], sent);
    }

    [Fact]
    public async Task ReportsSendFailuresAndKeepsGoing()
    {
        var errors = new List<Exception>();
        var done = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var throttle = new LatestWinsThrottle<int>(TimeSpan.Zero, (v, _) =>
        {
            if (v == 2)
            {
                done.TrySetResult();
                return Task.CompletedTask;
            }
            throw new InvalidOperationException("boom");
        }, errors.Add);

        throttle.Post(1);
        await Task.Yield();
        throttle.Post(2);
        await done.Task.WaitAsync(TimeSpan.FromSeconds(5), TestContext.Current.CancellationToken);

        Assert.IsType<InvalidOperationException>(Assert.Single(errors));
    }

    [Fact]
    public async Task CancelPending_DropsTheQueuedValue()
    {
        var sent = new List<int>();
        var gate = new TaskCompletionSource();
        using var throttle = new LatestWinsThrottle<int>(TimeSpan.Zero, async (v, ct) =>
        {
            sent.Add(v);
            await gate.Task.WaitAsync(ct);
        });

        throttle.Post(1);
        throttle.Post(2);
        throttle.CancelPending();
        gate.SetResult();
        for (var i = 0; i < 50 && throttle.IsActive; i++)
        {
            await Task.Delay(10, TestContext.Current.CancellationToken);
        }

        Assert.False(throttle.IsActive);
        Assert.Equal([1], sent);
    }
}
