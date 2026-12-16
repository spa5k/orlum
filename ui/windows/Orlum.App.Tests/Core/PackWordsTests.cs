// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Text.Json;
using Orlum.App.Services;
using Orlum.Client;

namespace Orlum.App.Tests.Core;

public sealed class PackWordsTests
{
    private static PackEntry Read(string json) => JsonSerializer.Deserialize<PackEntry>(json, OrlumJson.Options)!;

    private static readonly PackEntry Trial = Read("""
        {"id": "my_keyboard", "name": "My Keyboard", "vendor": "Acme", "state": "trial", "enabled": true,
         "notes": "Capture 20261216", "hash": "00", "seconds_left": 570, "usb_ids": ["1234:5678"],
         "devices": [{"id": "hid:1234:5678:0", "name": "Acme K1", "status": "ok"}]}
        """);

    private static readonly PackEntry Kept = Read("""
        {"id": "my_keyboard", "name": "My Keyboard", "vendor": "Acme", "state": "kept", "enabled": true,
         "notes": "", "hash": "00", "file": "C:\\x\\my_keyboard.toml", "usb_ids": [], "devices": []}
        """);

    [Fact]
    public void Trial_NamesTheDeviceAndTheTimeLeft()
    {
        Assert.True(Trial.IsTrial);
        Assert.Equal("Acme K1", PackWords.Title(Trial));
        Assert.Contains("ends in about 9 minutes", PackWords.Line(Trial), StringComparison.Ordinal);
        Assert.Contains("not tested", PackWords.WhatItSends(Trial), StringComparison.Ordinal);
        Assert.DoesNotContain("not tested", PackWords.WhatItSends(Kept), StringComparison.Ordinal);
        Assert.Contains("Capture 20261216", PackWords.Source(Trial), StringComparison.Ordinal);
    }

    [Fact]
    public void Kept_SaysWhetherItIsConnectedOrOff()
    {
        Assert.False(Kept.IsTrial);
        Assert.Equal("My Keyboard", PackWords.Title(Kept));
        Assert.Equal("Not connected", PackWords.Line(Kept));
        Assert.Equal("Switched off", PackWords.Line(Kept with { Enabled = false }));
        Assert.Contains("didn't say", PackWords.Source(Kept), StringComparison.Ordinal);
    }

    [Theory]
    [InlineData(59L, "ends in less than a minute")]
    [InlineData(60L, "ends in about 1 minute")]
    [InlineData(600L, "ends in about 10 minutes")]
    [InlineData(null, "ends by itself")]
    public void TimeLeft_IsRounded(long? seconds, string words) => Assert.Equal(words, PackWords.TimeLeft(seconds));

    [Theory]
    [InlineData("my_keyboard2", true)]
    [InlineData("", false)]
    [InlineData("2fast", false)]
    [InlineData("a b", false)]
    [InlineData("a\" --yes", false)]
    [InlineData("--help", false)]
    [InlineData("A", false)]
    public void PackId_OnlyPlainNames(string id, bool ok) => Assert.Equal(ok, PackWords.IsPackId(id));
}
