// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;
using Orlum.Client;

namespace Orlum.App.Tests.Core;

public sealed class DiagnosticsWordingTests
{
    [Theory]
    [InlineData(false, "0.1.0", 0, "Not connected")]
    [InlineData(true, "0.1.0", 0, "Running, version 0.1.0")]
    [InlineData(true, "", 0, "Running")]
    [InlineData(true, "0.1.0", 1, "Running, version 0.1.0 · 1 warning")]
    [InlineData(true, "0.1.0", 3, "Running, version 0.1.0 · 3 warnings")]
    public void Summary(bool connected, string version, int warnings, string expected) =>
        Assert.Equal(expected, DiagnosticsWording.Summary(connected, version, warnings));

    [Fact]
    public void DeviceCounts_InPlainWords()
    {
        Assert.Equal("None", DiagnosticsWording.DeviceCounts(new DeviceCounts()));
        Assert.Equal("6, all working", DiagnosticsWording.DeviceCounts(new DeviceCounts { Total = 6, ByStatus = new Dictionary<string, uint> { ["ok"] = 6 } }));
        Assert.Equal("1, working", DiagnosticsWording.DeviceCounts(new DeviceCounts { Total = 1, ByStatus = new Dictionary<string, uint> { ["ok"] = 1 } }));
        Assert.Equal("4: 2 working, 1 blocked by Windows, 1 offline", DiagnosticsWording.DeviceCounts(new DeviceCounts
        {
            Total = 4,
            ByStatus = new Dictionary<string, uint> { ["offline"] = 1, ["ok"] = 2, ["access_denied"] = 1 },
        }));
    }

    [Fact]
    public void ModeAndClientKind_AreWords()
    {
        Assert.Equal("Windows service", DiagnosticsWording.Mode("service"));
        Assert.Equal("Started by hand", DiagnosticsWording.Mode("run"));
        Assert.Equal("AI tool", DiagnosticsWording.ClientKind(ClientKinds.Mcp));
        Assert.Equal("Other", DiagnosticsWording.ClientKind("robot"));
    }
}
