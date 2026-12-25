// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using Orlum.App.Services;

namespace Orlum.App.Tests.Core;

public sealed class UpdateWordsTests
{
    private static readonly NewVersion Newer = new("0.2.0", new Uri("https://github.com/spa5k/orlum/releases/tag/v0.2.0"));

    [Fact]
    public void Parse_ReadsTheCommandsOutput()
    {
        Assert.Equal(Newer, UpdateWords.Parse(
            """{"schema":"orlum.v1","ok":true,"data":{"current":"0.1.0","latest":"0.2.0","url":"https://github.com/spa5k/orlum/releases/tag/v0.2.0","installer_started":false}}"""));
        Assert.Null(UpdateWords.Parse(
            """{"schema":"orlum.v1","ok":true,"data":{"current":"0.1.0","latest":null,"url":null,"installer_started":false}}"""));
    }

    [Theory]
    [InlineData("")]
    [InlineData("{}")]
    [InlineData("""{"data":{"latest":7,"url":null}}""")]
    [InlineData("""{"data":{"latest":"0.2.0","url":"https://example.test/"}}""")]
    [InlineData("""{"data":{"latest":"0.2.0","url":"file:///C:/x.exe"}}""")]
    public void Parse_RefusesAnythingElse(string output) =>
        Assert.Throws<FormatException>(() => UpdateWords.Parse(output));

    [Fact]
    public void Words_SayWhatThePersonHasAndCanGet()
    {
        Assert.Equal(("Version 0.1.0", "Check for updates"), UpdateWords.For(UpdateState.Unknown, null, "0.1.0"));
        Assert.Equal(("Version 0.2.0 is available. You have 0.1.0", "Update now"), UpdateWords.For(UpdateState.Available, Newer, "0.1.0"));
        Assert.Equal("Try again", UpdateWords.For(UpdateState.CheckFailed, null, "0.1.0").Action);
        Assert.Null(UpdateWords.Attention(null));
        Assert.Equal("Orlum 0.2.0 is available", UpdateWords.Attention(Newer)?.Title);
    }
}
