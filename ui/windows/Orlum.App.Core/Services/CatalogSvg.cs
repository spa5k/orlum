// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
using System.Globalization;
using System.Text;
using System.Text.RegularExpressions;
using System.Xml;

namespace Orlum.App.Services;

/// <summary>
/// The catalog's SVG subset (docs/assets.md "SVG subset", mirrored from
/// <c>crates/orlum-cli/src/dev_catalog/art.rs</c>) and the theme-token substitution. A file that breaks a rule is
/// not rendered; the caller falls back down the chain.
/// </summary>
public static partial class CatalogSvg
{
    public const long MaxSvgBytes = 256 * 1024;
    public const long MaxPngBytes = 1024 * 1024;
    public const int MaxPngSide = 2048;
    public const double AspectTolerance = 0.02;

    /// <summary>Theme tokens: outline, surface, raised, detail, lit area.</summary>
    public static readonly string[] Tokens = ["#010101", "#020202", "#030303", "#040404", "#050505"];

    private static readonly HashSet<string> ForbiddenElements = new(StringComparer.Ordinal)
    {
        "script", "foreignObject", "image", "feImage", "style", "text", "tspan", "textPath", "animate",
        "animateMotion", "animateTransform", "animateColor", "set", "discard", "iframe", "video", "audio", "canvas",
        "object", "embed",
    };

    private static readonly HashSet<string> PaintAttributes = new(StringComparer.Ordinal)
    {
        "fill", "stroke", "stop-color", "flood-color", "lighting-color", "color",
    };

    private static readonly HashSet<string> Shapes = new(StringComparer.Ordinal)
    {
        "path", "rect", "circle", "ellipse", "polygon", "polyline", "line",
    };

    /// <summary>
    /// Check <paramref name="text"/> against the subset. Returns null when it may be rendered, else the first
    /// problem. <paramref name="aspect"/> is the declared image-set aspect (width / height).
    /// </summary>
    public static string? Check(string text, bool themeTint, double aspect)
    {
        if (Encoding.UTF8.GetByteCount(text) > MaxSvgBytes)
        {
            return "larger than 256 KiB";
        }
        if (text.Contains("<!DOCTYPE", StringComparison.Ordinal) || text.Contains("<!ENTITY", StringComparison.Ordinal))
        {
            return "DOCTYPE and entity declarations are not allowed";
        }
        var settings = new XmlReaderSettings
        {
            DtdProcessing = DtdProcessing.Prohibit,
            XmlResolver = null,
            IgnoreComments = true,
            IgnoreProcessingInstructions = true,
            MaxCharactersInDocument = MaxSvgBytes * 2,
        };
        try
        {
            using var reader = XmlReader.Create(new StringReader(text), settings);
            var fillStack = new Stack<bool>(); // per open element: it or an ancestor sets fill
            var root = true;
            while (reader.Read())
            {
                if (reader.NodeType == XmlNodeType.EndElement)
                {
                    if (fillStack.Count > 0)
                    {
                        fillStack.Pop();
                    }
                    continue;
                }
                if (reader.NodeType != XmlNodeType.Element)
                {
                    continue;
                }
                var name = reader.LocalName;
                if (root)
                {
                    root = false;
                    if (name != "svg")
                    {
                        return "the root element must be <svg>";
                    }
                    if (SvgAspect(reader) is not { } actual)
                    {
                        return "the <svg> element needs a viewBox";
                    }
                    if (aspect > 0 && Math.Abs(actual - aspect) / aspect > AspectTolerance)
                    {
                        return $"viewBox aspect {actual:0.###} does not match the declared {aspect:0.###}";
                    }
                }
                if (ForbiddenElements.Contains(name))
                {
                    return $"<{name}> is not allowed";
                }
                var hasFill = fillStack.Count > 0 && fillStack.Peek();
                if (reader.MoveToFirstAttribute())
                {
                    do
                    {
                        var an = reader.LocalName;
                        var value = reader.Value.Trim();
                        if (an.StartsWith("on", StringComparison.OrdinalIgnoreCase))
                        {
                            return $"event attribute '{an}' is not allowed";
                        }
                        if (an == "href" && !value.StartsWith('#', StringComparison.Ordinal))
                        {
                            return "only local #id references are allowed";
                        }
                        if (an == "style")
                        {
                            return "style attributes are not allowed";
                        }
                        if (value.Contains("url(", StringComparison.Ordinal) && !value.Contains("url(#", StringComparison.Ordinal))
                        {
                            return "external url() references are not allowed";
                        }
                        if (themeTint && PaintAttributes.Contains(an) && !IsTokenPaint(value))
                        {
                            return $"{an}=\"{value}\" is not a theme token";
                        }
                        if (an == "fill")
                        {
                            hasFill = true;
                        }
                    }
                    while (reader.MoveToNextAttribute());
                    reader.MoveToElement();
                }
                if (themeTint && Shapes.Contains(name) && !hasFill)
                {
                    return $"<{name}> has no fill and would paint black";
                }
                if (!reader.IsEmptyElement)
                {
                    fillStack.Push(hasFill);
                }
            }
            return root ? "empty document" : null;
        }
        catch (XmlException e)
        {
            return $"not well-formed XML: {e.Message}";
        }
    }

    /// <summary>Replace the theme tokens with the palette's colours (text substitution, before parsing).</summary>
    public static string ApplyPalette(string text, ArtPalette palette) =>
        TokenRegex().Replace(text, m => palette.ForToken(m.Value[6] - '0') is var c ? $"#{c.R:x2}{c.G:x2}{c.B:x2}" : m.Value);

    private static bool IsTokenPaint(string value)
    {
        var v = value.ToLowerInvariant();
        return v == "none" || v.StartsWith("url(#", StringComparison.Ordinal) || Tokens.Contains(v);
    }

    private static double? SvgAspect(XmlReader svg)
    {
        if (svg.GetAttribute("viewBox") is { } vb)
        {
            var nums = vb.Split([',', ' ', '\t', '\r', '\n'], StringSplitOptions.RemoveEmptyEntries)
                .Select(s => double.TryParse(s, NumberStyles.Float, CultureInfo.InvariantCulture, out var d) ? d : double.NaN)
                .ToArray();
            if (nums.Length == 4 && nums[2] > 0 && nums[3] > 0)
            {
                return nums[2] / nums[3];
            }
            return null;
        }
        if (double.TryParse(svg.GetAttribute("width"), NumberStyles.Float, CultureInfo.InvariantCulture, out var w)
            && double.TryParse(svg.GetAttribute("height"), NumberStyles.Float, CultureInfo.InvariantCulture, out var h)
            && w > 0 && h > 0)
        {
            return w / h;
        }
        return null;
    }

    /// <summary>
    /// Check a PNG's signature, size and aspect. Returns null when it may be shown, else the problem.
    /// </summary>
    public static string? CheckPng(ReadOnlySpan<byte> bytes, double aspect)
    {
        ReadOnlySpan<byte> sig = [0x89, (byte)'P', (byte)'N', (byte)'G', 0x0D, 0x0A, 0x1A, 0x0A];
        if (bytes.Length > MaxPngBytes)
        {
            return "larger than 1 MiB";
        }
        if (bytes.Length < 24 || !bytes[..8].SequenceEqual(sig) || !bytes.Slice(12, 4).SequenceEqual("IHDR"u8))
        {
            return "not a PNG file";
        }
        var w = (int)System.Buffers.Binary.BinaryPrimitives.ReadUInt32BigEndian(bytes.Slice(16, 4));
        var h = (int)System.Buffers.Binary.BinaryPrimitives.ReadUInt32BigEndian(bytes.Slice(20, 4));
        if (w <= 0 || h <= 0 || w > MaxPngSide || h > MaxPngSide)
        {
            return $"{w}x{h} px; the long side is at most {MaxPngSide} px";
        }
        var actual = (double)w / h;
        if (aspect > 0 && Math.Abs(actual - aspect) / aspect > AspectTolerance)
        {
            return $"aspect {actual:0.###} does not match the declared {aspect:0.###}";
        }
        return null;
    }

    [GeneratedRegex("#0(?<t>[1-5])0\\k<t>0\\k<t>(?![0-9a-fA-F])",RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex TokenRegex();
}

/// <summary>
/// The five colours that replace the theme tokens of <c>tint: theme</c> art. <see cref="Key"/> identifies the
/// palette in cache keys (it changes with the theme and with the high-contrast system colours).
/// </summary>
public sealed record ArtPalette(SrgbColor Outline, SrgbColor Surface, SrgbColor Raised, SrgbColor Detail, SrgbColor Lit, string Name)
{
    /// <summary>Token number 1..5 → colour.</summary>
    public SrgbColor ForToken(int token) => token switch
    {
        1 => Outline,
        2 => Surface,
        3 => Raised,
        4 => Detail,
        _ => Lit,
    };

    public string Key => $"{Name}-{Hex(Outline)}{Hex(Surface)}{Hex(Raised)}{Hex(Detail)}{Hex(Lit)}";

    private static string Hex(SrgbColor c) => $"{c.R:x2}{c.G:x2}{c.B:x2}";

    private static SrgbColor C(uint rgb) => new((byte)(rgb >> 16), (byte)(rgb >> 8), (byte)rgb);

    /// <summary>Light theme: white body, soft grey outline (from the design sample's art palette).</summary>
    public static readonly ArtPalette Light = new(C(0xA3A3AB), C(0xFFFFFF), C(0xF1F1F4), C(0xD3D3D8), C(0xDCDCDC), "light");

    /// <summary>Dark theme: mid-grey body that stands off the dark Mica background.</summary>
    public static readonly ArtPalette Dark = new(C(0x76767C), C(0x48484C), C(0x58585D), C(0x2A2A2D), C(0x3C3C3C), "dark");

    /// <summary>High contrast: system colours only (outline and details in text colour on the window colour).</summary>
    public static ArtPalette HighContrast(SrgbColor windowText, SrgbColor window, SrgbColor grayText) =>
        new(windowText, window, window, grayText, window, "hc");
}
