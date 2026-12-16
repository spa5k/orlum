// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Buffers.Binary;
using Orlum.App.Services;

namespace Orlum.App.Tests.Core;

public sealed class CatalogSvgTests
{
    private const string Ns = "xmlns=\"http://www.w3.org/2000/svg\"";

    private static string Svg(string body, string viewBox = "0 0 200 100") => $"<svg {Ns} viewBox=\"{viewBox}\">{body}</svg>";

    [Fact]
    public void Check_AcceptsThemedArtWithInheritedFill()
    {
        Assert.Null(CatalogSvg.Check(Svg("<g fill=\"#020202\"><rect width=\"10\" height=\"10\" stroke=\"#010101\"/></g>"), themeTint: true, aspect: 2));
        Assert.Null(CatalogSvg.Check(Svg("<path d=\"M0 0h1\" fill=\"#123456\"/>"), themeTint: false, aspect: 0));
    }

    [Theory]
    [InlineData("<html/>", "the root element must be <svg>")]
    [InlineData("<svg xmlns=\"http://www.w3.org/2000/svg\"/>", "the <svg> element needs a viewBox")]
    [InlineData("<!DOCTYPE svg><svg/>", "DOCTYPE and entity declarations are not allowed")]
    [InlineData("<svg", null)]
    public void Check_RejectsBadDocuments(string text, string? expected)
    {
        var problem = CatalogSvg.Check(text, themeTint: false, aspect: 0);
        Assert.NotNull(problem);
        if (expected is not null)
        {
            Assert.Equal(expected, problem);
        }
        else
        {
            Assert.StartsWith("not well-formed XML", problem, StringComparison.Ordinal);
        }
    }

    [Theory]
    [InlineData("<script>alert(1)</script>", "<script> is not allowed")]
    [InlineData("<rect fill=\"#020202\" onclick=\"x()\"/>", "event attribute 'onclick' is not allowed")]
    [InlineData("<use href=\"http://example.com/a.svg#x\" fill=\"#020202\"/>", "only local #id references are allowed")]
    [InlineData("<rect fill=\"#020202\" style=\"fill:red\"/>", "style attributes are not allowed")]
    [InlineData("<rect fill=\"url(http://x/y)\"/>", "external url() references are not allowed")]
    [InlineData("<rect fill=\"#ff0000\"/>", "fill=\"#ff0000\" is not a theme token")]
    [InlineData("<rect width=\"1\"/>", "<rect> has no fill and would paint black")]
    public void Check_RejectsUnsafeOrUnthemedContent(string body, string expected) =>
        Assert.Equal(expected, CatalogSvg.Check(Svg(body), themeTint: true, aspect: 2));

    [Fact]
    public void Check_ComparesTheViewBoxAspect()
    {
        Assert.Null(CatalogSvg.Check(Svg("", "0 0 201 100"), themeTint: false, aspect: 2));
        Assert.StartsWith("viewBox aspect 1 ", CatalogSvg.Check(Svg("", "0 0 100 100"), themeTint: false, aspect: 2), StringComparison.Ordinal);
    }

    [Fact]
    public void ApplyPalette_ReplacesWholeTokensOnly()
    {
        var text = "fill=\"#020202\" stroke=\"#010101\" a=\"#0202020\" b=\"#05050\"";
        Assert.Equal("fill=\"#ffffff\" stroke=\"#a3a3ab\" a=\"#0202020\" b=\"#05050\"", CatalogSvg.ApplyPalette(text, ArtPalette.Light));
    }

    [Fact]
    public void Palettes_HaveDistinctKeys()
    {
        var hc = ArtPalette.HighContrast(new SrgbColor(255, 255, 255), new SrgbColor(0, 0, 0), new SrgbColor(128, 128, 128));
        Assert.Equal(3, new[] { ArtPalette.Light.Key, ArtPalette.Dark.Key, hc.Key }.Distinct().Count());
        Assert.StartsWith("light-", ArtPalette.Light.Key, StringComparison.Ordinal);
    }

    private static byte[] Png(uint w, uint h)
    {
        var bytes = new byte[33];
        new byte[] { 0x89, (byte)'P', (byte)'N', (byte)'G', 0x0D, 0x0A, 0x1A, 0x0A }.CopyTo(bytes, 0);
        BinaryPrimitives.WriteUInt32BigEndian(bytes.AsSpan(8), 13);
        "IHDR"u8.CopyTo(bytes.AsSpan(12));
        BinaryPrimitives.WriteUInt32BigEndian(bytes.AsSpan(16), w);
        BinaryPrimitives.WriteUInt32BigEndian(bytes.AsSpan(20), h);
        return bytes;
    }

    [Fact]
    public void CheckPng_ValidatesSignatureSizeAndAspect()
    {
        Assert.Null(CatalogSvg.CheckPng(Png(400, 200), 2));
        Assert.Equal("not a PNG file", CatalogSvg.CheckPng("GIF89a-not-a-png-at-all-really"u8, 2));
        Assert.Contains("at most 2048 px", CatalogSvg.CheckPng(Png(4096, 2048), 2), StringComparison.Ordinal);
        Assert.StartsWith("aspect 1 ", CatalogSvg.CheckPng(Png(200, 200), 2), StringComparison.Ordinal);
    }
}
